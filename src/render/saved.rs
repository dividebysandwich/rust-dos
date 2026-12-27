//! Finished shader programs kept between starts, as the graphics driver
//! gives them out (glGetProgramBinary). Loading one takes a driver far
//! less time than compiling it, which matters most where the compiling
//! can't be done beside the drawing (the libretro core).
//!
//! The programs are files in the folder `SHADERS_FOLDER` of rust-dos's
//! own, or of the libretro core's save folder. A file's name is a hash of
//! the driver, rust-dos's version, the shaders' text and the mode it was
//! made for, so anything else than the same program on the same driver
//! has another name. A file cut short, or one that the driver refuses,
//! goes, and the program is compiled again.
//!
//! A driver may crash on a program, which takes the frontend with it. So
//! that is marked (`setup_guard`) while programs are made or loaded, as
//! one draws for the first time, and for a few frames after each. The
//! run after such an end throws the files away and starts over. If
//! another ends in the same way before kept programs drew again, there
//! are none until the driver or rust-dos changes, or the folder goes.

use super::{SHADERS_FOLDER, readback};
use crate::setup_guard::{self, Begin, SetupGuard};
use glow::{HasContext, ProgramBinary};
use sha2::{Digest, Sha256};
use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, SystemTime};

/// The mark that programs are being made or loaded, and the note that a
/// run ended there before, in the folder.
const MARK: &str = "setup";
const ENDED: &str = "ended";

/// The first bytes of a file.
const MAGIC: &[u8; 8] = b"RDprog 1";

/// The files kept. Past that, those not used for longest go.
const FILES: usize = 512;

/// How old a file's date gets before a use of it renews it.
const DAY: Duration = Duration::from_secs(24 * 60 * 60);

/// The modes kept for a game (`modes`).
const MODES: usize = 192;

pub struct Saved {
    /// `SHADERS_FOLDER` in the frontend's folder.
    dir: PathBuf,
    /// rust-dos's version and the driver.
    driver: String,
    /// What the names are made from beside the mode.
    shaders: Sha256,
    /// Whether the driver gives out finished programs.
    binaries: bool,
    /// One couldn't be kept: the folder can't be written, the disk is full
    /// or the driver gave none out.
    lost: AtomicBool,
    /// The file with the modes of the game that runs.
    modes: Option<PathBuf>,
    /// The mark, while there is one (`mark`).
    guard: Mutex<Option<SetupGuard>>,
}

/// Whether the driver gives out finished programs and takes them back.
fn gives_programs(gl: &glow::Context) -> bool {
    let version = gl.version();
    let has = if version.is_embedded {
        version.major >= 3
    } else {
        (version.major, version.minor) >= (4, 1)
            || gl
                .supported_extensions()
                .contains("GL_ARB_get_program_binary")
    };
    // SAFETY: the context is current, as in all of the cards' renderers.
    has && unsafe { gl.get_parameter_i32(glow::NUM_PROGRAM_BINARY_FORMATS) } > 0
}

fn hex(hash: Sha256) -> String {
    let digest = hash.finalize();
    digest[..16].iter().map(|b| format!("{b:02x}")).collect()
}

impl Saved {
    /// The programs kept in the frontend's folder `base` for the driver
    /// `driver` names (with rust-dos's version) and shaders of the text
    /// `shaders`. With `game` the modes that game drew with are kept too.
    /// None where programs crashed the driver twice.
    pub fn open(
        gl: &glow::Context,
        base: &Path,
        driver: &str,
        shaders: &[&str],
        game: Option<&str>,
    ) -> Option<Self> {
        Self::open_with(gives_programs(gl), base, driver, shaders, game)
    }

    fn open_with(
        binaries: bool,
        base: &Path,
        driver: &str,
        shaders: &[&str],
        game: Option<&str>,
    ) -> Option<Self> {
        let dir = base.join(SHADERS_FOLDER);
        let _ = fs::create_dir_all(&dir);
        match setup_guard::begin(Some(&dir), MARK, driver, false) {
            Begin::Go(guard) => drop(guard),
            Begin::Crashed => {
                let ended = dir.join(ENDED);
                let before = fs::read_to_string(&ended).unwrap_or_default();
                if before.rsplit_once('\n').is_some_and(|(d, _)| d == driver) {
                    return None;
                }
                let _ = fs::write(&ended, note(driver, std::process::id()));
                let _ = fs::remove_file(dir.join(MARK));
                remove_files(&dir, 0);
            }
        }
        remove_files(&dir, FILES);
        let mut hash = Sha256::new();
        for text in [driver].iter().chain(shaders) {
            hash.update((text.len() as u64).to_le_bytes());
            hash.update(text);
        }
        let modes = game.map(|game| {
            let mut name = hash.clone();
            name.update("modes");
            name.update(game);
            dir.join(format!("{}.modes", hex(name)))
        });
        Some(Self {
            dir,
            driver: driver.to_string(),
            shaders: hash,
            binaries,
            lost: AtomicBool::new(false),
            modes,
            guard: Mutex::new(None),
        })
    }

    /// Whether the driver gives out finished programs.
    pub fn binaries(&self) -> bool {
        self.binaries
    }

    /// Whether the programs made now are there at the next start.
    pub fn keeps(&self) -> bool {
        self.binaries && !self.lost.load(Ordering::Relaxed)
    }

    fn guard(&self) -> MutexGuard<'_, Option<SetupGuard>> {
        self.guard.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Mark that programs are made or loaded, until `unmark`. It waits for
    /// the disk, so where another thread makes them, that one marks it.
    pub fn mark(&self) {
        let mut guard = self.guard();
        if guard.is_none()
            && let Begin::Go(new) = setup_guard::begin(Some(&self.dir), MARK, &self.driver, true)
        {
            *guard = new;
        }
    }

    /// Mark that a program draws for the first time, as `mark` does, but
    /// without a wait for the disk, or for a thread that marks it now: the
    /// thread that draws does this.
    pub fn mark_quickly(&self) {
        if let Ok(mut guard) = self.guard.try_lock()
            && guard.is_none()
        {
            *guard = setup_guard::begin_quick(&self.dir, MARK, &self.driver);
        }
    }

    /// The driver didn't crash on the programs marked. With `proved`, a
    /// kept one was among those that drew (or a new one, where the driver
    /// gives none out), and what ended a run before isn't held against
    /// them any more.
    pub fn unmark(&self, proved: bool) {
        let marked = self.guard().take().is_some();
        if marked && proved {
            self.went_well();
        }
    }

    /// Take the note of a run's end back, unless this run made it: what it
    /// loads it has made itself, after it threw the others away.
    fn went_well(&self) {
        let ended = self.dir.join(ENDED);
        let own = note(&self.driver, std::process::id());
        if fs::read_to_string(&ended).is_ok_and(|before| before != own) {
            let _ = fs::remove_file(&ended);
        }
    }

    fn file(&self, mode: &[u32]) -> PathBuf {
        let mut hash = self.shaders.clone();
        for word in mode {
            hash.update(word.to_le_bytes());
        }
        self.dir.join(format!("{}.prog", hex(hash)))
    }

    /// Whether there is a program for `mode`.
    pub fn has(&self, mode: &[u32]) -> bool {
        self.binaries && self.file(mode).is_file()
    }

    fn read(&self, mode: &[u32]) -> Option<ProgramBinary> {
        let file = self.file(mode);
        let bytes = fs::read(&file).ok()?;
        let program = || {
            let (head, buffer) = bytes.split_at_checked(MAGIC.len() + 4 + 32)?;
            let (magic, rest) = head.split_at(MAGIC.len());
            let (format, sum) = rest.split_at(4);
            let whole = magic == MAGIC && Sha256::digest(buffer).as_slice() == sum;
            whole.then(|| ProgramBinary {
                buffer: buffer.to_vec(),
                format: u32::from_le_bytes(format.try_into().unwrap_or_default()),
            })
        };
        let program = program();
        if program.is_none() {
            let _ = fs::remove_file(&file);
        } else {
            used(&file);
        }
        program
    }

    /// The program kept for `mode`, linked, or None where there is none
    /// that the driver takes.
    pub fn load(&self, gl: &glow::Context, mode: &[u32]) -> Option<glow::Program> {
        if !self.binaries {
            return None;
        }
        let binary = self.read(mode)?;
        // SAFETY: the context is current, and the program this call's.
        unsafe {
            let program = gl.create_program().ok()?;
            gl.program_binary(program, &binary);
            if gl.get_program_link_status(program) {
                return Some(program);
            }
            // A format it doesn't know is an error as well.
            gl.get_error();
            gl.delete_program(program);
        }
        let _ = fs::remove_file(self.file(mode));
        None
    }

    /// Keep `program`, linked for `mode`.
    pub fn save(&self, gl: &glow::Context, mode: &[u32], program: glow::Program) {
        if !self.binaries {
            return;
        }
        // SAFETY: as in `load`.
        let binary = unsafe {
            // An error left by a command before (the frontend's, too) would
            // be taken for this one's.
            readback::drop_errors(gl);
            gl.get_program_binary(program)
        };
        self.keep(mode, binary);
    }

    fn keep(&self, mode: &[u32], binary: Option<ProgramBinary>) {
        let binary = binary.filter(|b| !b.buffer.is_empty());
        if !binary.is_some_and(|binary| self.write(mode, &binary)) {
            self.lost.store(true, Ordering::Relaxed);
        }
    }

    /// Whether `binary` is in its file now.
    fn write(&self, mode: &[u32], binary: &ProgramBinary) -> bool {
        let mut bytes = MAGIC.to_vec();
        bytes.extend(binary.format.to_le_bytes());
        bytes.extend(Sha256::digest(&binary.buffer).as_slice());
        bytes.extend(&binary.buffer);
        write_whole(&self.file(mode), &bytes).is_ok()
    }

    /// The modes the game drew with, as `set_modes` got them.
    pub fn modes<const N: usize>(&self) -> Vec<[u32; N]> {
        let text = self.modes.as_ref().and_then(|m| fs::read_to_string(m).ok());
        let line = |line: &str| {
            let words = line.split(' ').map(|w| u32::from_str_radix(w, 16));
            let words: Vec<u32> = words.collect::<Result<_, _>>().ok()?;
            words.try_into().ok()
        };
        text.iter()
            .flat_map(|t| t.lines())
            .filter_map(line)
            .collect()
    }

    /// Keep `modes`, the newest last, for the game's next start.
    pub fn set_modes<const N: usize>(&self, modes: &[[u32; N]]) {
        let Some(file) = &self.modes else { return };
        let line = |mode: &[u32; N]| mode.map(|w| format!("{w:x}")).join(" ") + "\n";
        let first = modes.len().saturating_sub(MODES);
        let text: String = modes[first..].iter().map(line).collect();
        let _ = write_whole(file, text.as_bytes());
    }
}

/// The text of `ENDED`: the driver, and the process that found the mark.
fn note(driver: &str, process: u32) -> String {
    format!("{driver}\n{process}")
}

/// Give `file` today's date, so that others go before it.
fn used(file: &Path) {
    let modified = fs::metadata(file).and_then(|m| m.modified());
    if modified.is_ok_and(|m| m.elapsed().is_ok_and(|age| age > DAY)) {
        let file = fs::File::options().write(true).open(file);
        let _ = file.and_then(|f| f.set_modified(SystemTime::now()));
    }
}

/// Write `file` in one step, so that a run that ends in it leaves the old
/// one or none.
fn write_whole(file: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let part = file.with_extension(format!("part{}", std::process::id()));
    let done = fs::write(&part, bytes).and_then(|()| fs::rename(&part, file));
    if done.is_err() {
        let _ = fs::remove_file(&part);
    }
    done
}

/// Whether `file` has a name that this module gives: a hash (`hex`), and
/// what is in it.
fn is_ours(file: &Path) -> bool {
    let text = |part: Option<&OsStr>| part.and_then(OsStr::to_str).unwrap_or("").to_string();
    let (stem, extension) = (text(file.file_stem()), text(file.extension()));
    stem.len() == 32
        && stem.bytes().all(|b| b.is_ascii_hexdigit())
        && (extension == "prog" || extension == "modes" || extension.starts_with("part"))
}

/// Remove all of our files in `dir` but the `keep` newest. Beside a
/// program with its settings, the folder can be someone else's too.
fn remove_files(dir: &Path, keep: usize) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut files: Vec<_> = entries
        .flatten()
        .filter(|e| is_ours(&e.path()))
        .filter_map(|e| {
            let meta = e.metadata().ok().filter(|m| m.is_file())?;
            Some((meta.modified().ok(), e.path()))
        })
        .collect();
    if files.len() > keep {
        files.sort();
        files.truncate(files.len() - keep);
        for (_, file) in files {
            let _ = fs::remove_file(file);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "rust-dos-saved-programs-{name}-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn open(base: &Path, driver: &str, shaders: &[&str]) -> Option<Saved> {
        Saved::open_with(true, base, driver, shaders, Some("GAME"))
    }

    #[test]
    fn a_program_is_for_one_driver_text_and_mode() {
        let base = folder("names");
        let saved = open(&base, "driver A", &["ab", "c"]).unwrap();
        let binary = ProgramBinary {
            buffer: vec![1, 2, 3],
            format: 0x1234,
        };
        saved.write(&[1, 2], &binary);
        let read = open(&base, "driver A", &["ab", "c"]).unwrap().read(&[1, 2]);
        assert!(read.is_some_and(|r| r.buffer == [1, 2, 3] && r.format == 0x1234));
        assert!(!saved.has(&[1, 3]));
        assert!(!open(&base, "driver B", &["ab", "c"]).unwrap().has(&[1, 2]));
        assert!(!open(&base, "driver A", &["a", "bc"]).unwrap().has(&[1, 2]));
        fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn a_program_cut_short_goes() {
        // A driver is never given bytes that it didn't give out.
        let base = folder("cut");
        let saved = open(&base, "driver", &[]).unwrap();
        let binary = ProgramBinary {
            buffer: vec![7; 100],
            format: 1,
        };
        saved.write(&[1], &binary);
        let file = saved.file(&[1]);
        let bytes = fs::read(&file).unwrap();
        for len in [0, 20, bytes.len() - 1] {
            fs::write(&file, &bytes[..len]).unwrap();
            assert!(saved.has(&[1]) && saved.read(&[1]).is_none(), "{len}");
            assert!(!saved.has(&[1]), "{len}");
        }
        fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn a_game_gets_the_modes_of_its_last_run() {
        let base = folder("modes");
        let saved = open(&base, "driver", &[]).unwrap();
        assert!(saved.modes::<2>().is_empty());
        let modes: Vec<[u32; 2]> = (0..200).map(|n| [n, 0xFFFF_FFFF]).collect();
        saved.set_modes(&modes);
        assert_eq!(saved.modes::<2>(), modes[200 - MODES..]);
        // Of another length, as another version has them: none.
        assert!(saved.modes::<3>().is_empty());
        fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn programs_a_run_ended_in_twice_are_left_out() {
        let base = folder("ended");
        let binary = ProgramBinary {
            buffer: vec![1],
            format: 1,
        };
        let dir = base.join(SHADERS_FOLDER);
        // What a run leaves that ended while programs were loaded.
        let ended = || fs::write(dir.join(MARK), "driver").unwrap();
        open(&base, "driver", &[]).unwrap().write(&[1], &binary);
        let other = dir.join("mine.glsl");
        fs::write(&other, "text").unwrap();
        ended();
        let saved = open(&base, "driver", &[]).expect("another try");
        assert!(!saved.has(&[1]), "without the files");
        assert!(other.is_file(), "not one of ours");
        // This run threw the files away. That those it made itself load
        // doesn't say that they do in the next one.
        saved.mark();
        saved.unmark(true);
        assert!(!dir.join(MARK).exists());
        ended();
        assert!(open(&base, "driver", &[]).is_none(), "twice in a row");
        assert!(open(&base, "new driver", &[]).is_some());
        fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn a_later_run_whose_programs_drew_takes_the_note_back() {
        let base = folder("proved");
        let dir = base.join(SHADERS_FOLDER);
        let saved = open(&base, "driver", &[]).unwrap();
        // The note of another process, as the run before leaves it.
        let before = || fs::write(dir.join(ENDED), note("driver", 0)).unwrap();
        before();
        for quick in [false, true] {
            let mark = || match quick {
                true => saved.mark_quickly(),
                false => saved.mark(),
            };
            mark();
            assert!(dir.join(MARK).is_file(), "{quick}");
            saved.unmark(false);
            assert!(!dir.join(MARK).exists(), "{quick}");
            assert!(dir.join(ENDED).is_file(), "nothing kept drew");
            mark();
            saved.unmark(true);
            assert!(!dir.join(ENDED).exists(), "{quick}");
            before();
        }
        fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn a_folder_that_cant_be_written_keeps_nothing() {
        // The programs made in such a run are made again in each: the time
        // for them has a limit then (`Variants::out_of_time`).
        let base = folder("unwritable");
        let binary = || {
            Some(ProgramBinary {
                buffer: vec![1],
                format: 1,
            })
        };
        let saved = open(&base, "driver", &[]).unwrap();
        saved.keep(&[1], binary());
        assert!(saved.keeps() && saved.has(&[1]));
        let file = base.join("file");
        fs::write(&file, "text").unwrap();
        let saved = open(&file, "driver", &[]).unwrap();
        assert!(saved.keeps());
        saved.keep(&[1], binary());
        assert!(!saved.keeps() && !saved.has(&[1]));
        fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn the_programs_in_use_outlast_the_others() {
        let base = folder("used");
        let saved = open(&base, "driver", &[]).unwrap();
        let binary = ProgramBinary {
            buffer: vec![1],
            format: 1,
        };
        for (mode, days) in [(1, 9), (2, 5)] {
            saved.write(&[mode], &binary);
            let file = fs::File::options().write(true).open(saved.file(&[mode]));
            file.unwrap()
                .set_modified(SystemTime::now() - DAY * days)
                .unwrap();
        }
        assert!(saved.read(&[1]).is_some());
        remove_files(&saved.dir, 1);
        assert!(saved.has(&[1]) && !saved.has(&[2]));
        fs::remove_dir_all(&base).unwrap();
    }
}
