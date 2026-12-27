//! Finished shader programs kept between starts, as the graphics driver
//! gives them out (glGetProgramBinary). Loading one takes a driver far
//! less time than compiling it, which matters most where the compiling
//! can't be done beside the drawing (the libretro core).
//!
//! The programs are files in the folder `FOLDER` of rust-dos's own, or of
//! the libretro core's save folder. A file's name is a hash of the
//! driver, rust-dos's version, the shaders' text and the mode it was made
//! for, so anything else than the same program on the same driver has
//! another name. A file cut short, or one that the driver refuses, goes,
//! and the program is compiled again.
//!
//! A driver may crash on a program, which takes the frontend with it. So
//! while programs are made or loaded, and until a frame drew with them,
//! that is marked (`setup_guard`). The run after such an end throws the
//! files away and starts over, and if that ends in the same way, there
//! are no such programs until the driver or rust-dos changes.

use crate::setup_guard::{self, Begin, SetupGuard};
use glow::{HasContext, ProgramBinary};
use sha2::{Digest, Sha256};
use std::fs;
use std::path::{Path, PathBuf};

const FOLDER: &str = "shaders";

/// The mark that programs are being made or loaded, and the note that a
/// run ended there before.
const MARK: &str = "shaders-setup";
const ENDED: &str = "shaders-ended";

/// The first bytes of a file.
const MAGIC: &[u8; 8] = b"RDprog 1";

/// The files kept. Past that, the oldest go.
const FILES: usize = 512;

/// The modes kept for a game (`modes`).
const MODES: usize = 192;

pub struct Saved {
    /// The frontend's folder and `FOLDER` in it.
    base: PathBuf,
    dir: PathBuf,
    /// rust-dos's version and the driver.
    driver: String,
    /// What the names are made from beside the mode.
    shaders: Sha256,
    /// Whether the driver gives out finished programs.
    binaries: bool,
    /// The file with the modes of the game that runs.
    modes: Option<PathBuf>,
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
        let dir = base.join(FOLDER);
        match setup_guard::begin(Some(base), MARK, driver, false) {
            Begin::Go(guard) => drop(guard),
            Begin::Crashed => {
                let ended = base.join(ENDED);
                if fs::read_to_string(&ended).is_ok_and(|e| e == driver) {
                    return None;
                }
                let _ = fs::write(&ended, driver);
                let _ = fs::remove_file(base.join(MARK));
                remove_files(&dir, 0);
            }
        }
        let _ = fs::create_dir_all(&dir);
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
            base: base.to_path_buf(),
            dir,
            driver: driver.to_string(),
            shaders: hash,
            binaries,
            modes,
        })
    }

    /// Whether the driver gives out finished programs.
    pub fn binaries(&self) -> bool {
        self.binaries
    }

    /// Mark that programs are made or loaded, until the guard is dropped.
    pub fn mark(&self) -> Option<SetupGuard> {
        match setup_guard::begin(Some(&self.base), MARK, &self.driver, true) {
            Begin::Go(guard) => guard,
            Begin::Crashed => None,
        }
    }

    /// A run came to its end with the programs: what ended one before
    /// isn't held against them.
    pub fn went_well(&self) {
        let _ = fs::remove_file(self.base.join(ENDED));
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
        let binary = unsafe { gl.get_program_binary(program) };
        if let Some(binary) = binary.filter(|b| !b.buffer.is_empty()) {
            self.write(mode, &binary);
        }
    }

    fn write(&self, mode: &[u32], binary: &ProgramBinary) {
        let mut bytes = MAGIC.to_vec();
        bytes.extend(binary.format.to_le_bytes());
        bytes.extend(Sha256::digest(&binary.buffer).as_slice());
        bytes.extend(&binary.buffer);
        let _ = write_whole(&self.file(mode), &bytes);
    }

    /// The modes the game drew with, as `add_modes` got them.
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

/// Remove all files in `dir` but the `keep` newest.
fn remove_files(dir: &Path, keep: usize) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut files: Vec<_> = entries
        .flatten()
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
        // What a run leaves that ended while programs were loaded.
        let ended = || fs::write(base.join(MARK), "driver").unwrap();
        open(&base, "driver", &[]).unwrap().write(&[1], &binary);
        ended();
        let saved = open(&base, "driver", &[]).expect("another try");
        assert!(!saved.has(&[1]), "without the files");
        saved.went_well();
        ended();
        assert!(
            open(&base, "driver", &[]).is_some(),
            "the last run went well"
        );
        ended();
        assert!(open(&base, "driver", &[]).is_none());
        assert!(open(&base, "new driver", &[]).is_some());
        fs::remove_dir_all(&base).unwrap();
    }
}
