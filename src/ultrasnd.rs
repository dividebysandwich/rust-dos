//! The Ultrasound software on the emulated drives, on a read-only drive of
//! its own: the user's, in the folder `ultrasnd` of rust-dos's directory,
//! else the software built into the `gus` crate, in builds that have it.
//! Also the General MIDI patch bank of the Ultrasound software in ULTRADIR
//! on the mounted drives.

use std::borrow::Cow;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use crate::disk::{DiskController, FileData};
use crate::gus::GusConfig;
use crate::gus::builtin::{DIR, FILES};
use crate::gus::patch::{PatchBank, PatchFile};
use crate::memfs::{Bytes, Fetched, MemFs, Node};

/// The folder of rust-dos's directory with the user's own software, as the
/// Gravis installer leaves it: `ULTRASND.INI`, and the patches in `MIDI`.
const FOLDER: &str = "ultrasnd";

/// How deep the folders in it are followed.
const DEEPEST: usize = 4;

/// Where the user's own software goes, there or not.
pub fn user_folder() -> Option<PathBuf> {
    #[cfg(not(test))]
    let dir = crate::config::user_dir();
    // Not the developer's own, whose files would change the tests.
    #[cfg(test)]
    let dir = Some(tests::user_dir());
    dir.map(|dir| dir.join(FOLDER))
}

/// The entry `name` of the host folder `dir`, in any case.
fn entry(dir: &Path, name: &str) -> Option<PathBuf> {
    std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .find(|e| e.file_name().eq_ignore_ascii_case(name))
        .map(|e| e.path())
}

/// The user's own software: its folder and its `ULTRASND.INI`, without
/// which nothing says what the patches are.
fn users() -> Option<(PathBuf, PathBuf)> {
    let dir = user_folder()?;
    let ini = entry(&dir, "ULTRASND.INI").filter(|ini| ini.is_file())?;
    Some((dir, ini))
}

/// `gus` as it can be installed: without its drive where there is no
/// software to put on it, so that ULTRADIR is where the Gravis installer
/// puts it on C:.
pub fn installed(mut gus: GusConfig) -> GusConfig {
    if FILES.is_empty() && users().is_none() {
        gus.drive = None;
    }
    gus
}

/// A program looked for `path` and didn't find it: if that is in ULTRADIR
/// and there is no such directory, tell the user where the patches go,
/// once for the program. It goes on, as it may do without them.
pub fn looked_for(cpu: &mut crate::cpu::Cpu, path: &str) {
    let Some(dir) = cpu.get_env("ULTRADIR").filter(|dir| !dir.is_empty()) else {
        return;
    };
    let dir = dir.trim_end_matches('\\').to_ascii_uppercase();
    let wanted = cpu
        .bus
        .disk
        .qualify_path(path)
        .unwrap_or_else(|| path.replace('/', "\\"));
    let inside = wanted
        .to_ascii_uppercase()
        .strip_prefix(&dir)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with('\\'));
    if !inside || cpu.bus.disk.is_directory(&dir) {
        return;
    }
    let psp = cpu.current_psp;
    if cpu.bus.ultrasnd_lacked.replace(psp) == Some(psp) {
        return;
    }
    let title = "This game needs the Gravis Ultrasound's patches".to_string();
    let detail = match user_folder().filter(|_| FILES.is_empty()) {
        Some(folder) => format!(
            "Put your copy (ULTRASND.INI and the MIDI folder) in {} and start rust-dos again, \
             or pick another sound card in the game's setup",
            folder.display()
        ),
        None => format!(
            "There is no {dir}: check ULTRADIR and the Ultrasound's software drive in the settings"
        ),
    };
    cpu.bus.log_string(&format!("[GUS] {title}: {detail}"));
    cpu.bus.notices.push((title, detail));
}

/// The program `psp` has ended: the next at its place is told again.
pub fn program_ended(bus: &mut crate::bus::Bus, psp: u16) {
    bus.ultrasnd_lacked = bus.ultrasnd_lacked.filter(|&program| program != psp);
}

/// The patch bank of the software that goes on the drive, whether or not
/// the drive is there, and where it is from.
pub fn bank() -> Result<(PatchBank, String), String> {
    if let Some((dir, ini)) = users() {
        let text = std::fs::read(&ini).map_err(|e| format!("{}: {}", ini.display(), e))?;
        let patches = entry(&dir, "MIDI").unwrap_or(dir);
        let bank = PatchBank::from_ini(&String::from_utf8_lossy(&text), &patches);
        if bank.file_count() == 0 {
            return Err(format!("no patches in {}", patches.display()));
        }
        return Ok((bank, format!("in {}", patches.display())));
    }
    if FILES.is_empty() {
        return Err(match user_folder() {
            Some(dir) => format!("no Ultrasound software in {}", dir.display()),
            None => "no Ultrasound software".to_string(),
        });
    }
    Ok((PatchBank::builtin(), "built into rust-dos".to_string()))
}

/// A patch file on an emulated drive.
impl PatchFile for FileData {
    fn read(&self) -> std::io::Result<Cow<'static, [u8]>> {
        FileData::read(self)
    }
}

/// The drive with the software for drive letter `letter`, where the patch
/// directories `ULTRASND.INI` names are `\ULTRASND\MIDI` on that drive.
pub fn drive(letter: char) -> MemFs {
    let dir = format!("{}:\\{}", letter, DIR);
    let mut fs = MemFs::new();
    if let Some((folder, ini)) = users() {
        add_folder(&mut fs, &folder, DIR, DEEPEST);
        let text = std::fs::read(&ini).unwrap_or_default();
        let text = with_patch_dir(&text, &format!("{}\\MIDI\\", dir));
        fs.insert(&format!("{}\\ULTRASND.INI", DIR), Bytes::Owned(text));
        return fs;
    }
    for &(path, data) in FILES {
        let data = if path.eq_ignore_ascii_case("ULTRASND.INI") {
            Bytes::Owned(with_patch_dir(data, &format!("{}\\MIDI\\", dir)))
        } else {
            Bytes::Borrowed(data)
        };
        fs.insert(&format!("{}\\{}", DIR, path), data);
    }
    fs
}

/// Put the files of the host folder `folder`, and of those in it down to
/// `deepest` more, at `dos` in `fs`. Each is read when a program first
/// opens it. Names that DOS can't have are left out.
fn add_folder(fs: &mut MemFs, folder: &Path, dos: &str, deepest: usize) {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name();
        let Some(name) = name.to_str().filter(|name| is_dos_name(name)) else {
            continue;
        };
        let dos = format!("{}\\{}", dos, name.to_ascii_uppercase());
        // The file a link leads to.
        let Ok(meta) = std::fs::metadata(&path) else {
            continue;
        };
        if meta.is_dir() && deepest > 0 {
            add_folder(fs, &path, &dos, deepest - 1);
        } else if meta.is_file() {
            let fetch = Rc::new(move |_: &str| std::fs::read(&path).ok());
            // 1 January 1994, as the last of the Gravis patches are from.
            let date = (14 << 9) | (1 << 5) | 1;
            fs.insert_node(
                &dos,
                Node::Fetched(Rc::new(Fetched::new(&dos, meta.len(), 0, date, fetch))),
            );
        }
    }
}

/// Whether `name` is up to eight characters with up to three more after a
/// point, of those that the files of DOS programs use.
fn is_dos_name(name: &str) -> bool {
    let (stem, extension) = name.split_once('.').unwrap_or((name, ""));
    (1..=8).contains(&stem.len())
        && extension.len() <= 3
        && !name.ends_with('.')
        && (stem.bytes().chain(extension.bytes()))
            .all(|c| c.is_ascii_alphanumeric() || b"!#$%&'()-@^_`{}~".contains(&c))
}

/// `ini` with every `PatchDir` set to `patch_dir`.
fn with_patch_dir(ini: &[u8], patch_dir: &str) -> Vec<u8> {
    String::from_utf8_lossy(ini)
        .split_inclusive('\n')
        .map(|line| match line.split_once('=') {
            Some((key, value)) if key.trim().eq_ignore_ascii_case("PatchDir") => {
                let ending = &value[value.trim_end_matches(['\r', '\n']).len()..];
                format!("{}={}{}", key, patch_dir, ending)
            }
            _ => line.to_string(),
        })
        .collect::<String>()
        .into_bytes()
}

/// The bank of the Ultrasound software in DOS directory `ultradir`
/// (ULTRADIR) on the mounted drives: `ULTRASND.INI` there, and the
/// patches in the directory it names or else in its MIDI directory.
/// Also returns the DOS directory of the patches.
pub fn patch_bank(disk: &DiskController, ultradir: &str) -> Result<(PatchBank, String), String> {
    let dir = ultradir.trim_end_matches('\\');
    let ini_path = format!("{}\\ULTRASND.INI", dir);
    let ini = disk
        .file_data(&ini_path)
        .ok_or_else(|| format!("no {}", ini_path))?
        .read()
        .map_err(|e| format!("{}: {}", ini_path, e))?;
    let ini = String::from_utf8_lossy(&ini);
    let patches = PatchBank::patch_dir(&ini)
        .map(|d| d.trim_end_matches('\\').to_string())
        .filter(|d| disk.is_directory(d))
        .or_else(|| Some(format!("{}\\MIDI", dir)).filter(|d| disk.is_directory(d)))
        .ok_or_else(|| format!("no patch directory for {}", ini_path))?;
    // The patches as programs see them, by their DOS names.
    let files = disk
        .list_directory(&format!("{}\\*.PAT", patches), 0)
        .unwrap_or_default()
        .into_iter()
        .filter_map(|entry| {
            let data = disk.file_data(&format!("{}\\{}", patches, entry.filename))?;
            let stem = entry.filename.split('.').next()?.to_ascii_lowercase();
            Some((stem, Box::new(data) as Box<dyn PatchFile>))
        })
        .collect();
    let bank = PatchBank::with_files(&ini, files);
    if bank.file_count() == 0 {
        return Err(format!("no patches in {}", patches));
    }
    Ok((bank, patches))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gus::builtin::LABEL;
    #[cfg(feature = "gravis-patches")]
    use crate::gus::builtin::file;

    /// rust-dos's directory for this thread's test, in which nothing is
    /// but what the test puts there.
    pub(super) fn user_dir() -> PathBuf {
        let thread = std::thread::current().id();
        crate::test_dir::path(&format!("ultrasnd-user-{thread:?}"))
    }

    /// A patch file with one short sample.
    fn patch() -> Vec<u8> {
        let mut f = vec![0u8; 239 + 96];
        f[..12].copy_from_slice(b"GF1PATCH110\0");
        f[198] = 1;
        f[239 + 8..239 + 12].copy_from_slice(&4u32.to_le_bytes());
        f.extend_from_slice(&[0, 64, 0, 192]);
        f
    }

    /// The user's own software comes before what is built in, on the drive
    /// and as the General MIDI bank, with its names in any case.
    #[test]
    fn the_user_s_own_software_is_on_the_drive() {
        let folder = user_folder().unwrap();
        std::fs::create_dir_all(folder.join("midi")).unwrap();
        let ini = "[Ultrasound]\r\nPatchDir=C:\\GRAVIS\\MIDI\\\r\n[Melodic Bank 0]\r\n0=mine\r\n";
        std::fs::write(folder.join("ultrasnd.ini"), ini).unwrap();
        std::fs::write(folder.join("midi/Mine.pat"), patch()).unwrap();
        std::fs::write(folder.join("midi/not a dos name.pat"), patch()).unwrap();

        let gus = installed(GusConfig::default());
        assert_eq!(gus.ultradir(), "X:\\ULTRASND");
        let mut disk = DiskController::new(std::path::PathBuf::from("."));
        disk.mount_memory(b'X' - b'A', drive('X'), LABEL).unwrap();
        let (mut on_drive, dir) = patch_bank(&disk, "X:\\ULTRASND").unwrap();
        let (mut own, place) = bank().unwrap();
        // Read before the folder goes.
        let first = [on_drive.melodic(0), own.melodic(0)];
        std::fs::remove_dir_all(user_dir()).unwrap();
        assert_eq!(dir, "X:\\ULTRASND\\MIDI");
        assert_eq!(on_drive.file_count(), 1);
        assert!(place.ends_with("midi"), "{place}");
        for bank in first {
            assert_eq!(bank.expect("the patch").samples[0].data.len(), 4);
        }
    }

    /// With no software at all there is no drive for it, and ULTRADIR is
    /// where an installation on C: goes.
    #[test]
    #[cfg(not(feature = "gravis-patches"))]
    fn without_software_there_is_no_drive() {
        let gus = installed(GusConfig::default());
        assert_eq!((gus.drive, gus.ultradir().as_str()), (None, "C:\\ULTRASND"));
        let error = bank().err().expect("no bank");
        assert!(error.contains(FOLDER), "{error}");
        let cpu = crate::cpu::Cpu::new(std::path::PathBuf::from("."));
        assert_eq!(cpu.get_env("ULTRADIR"), Some("C:\\ULTRASND"));
        assert!(!cpu.bus.disk.is_directory("X:\\"));
    }

    /// A program that looks for the patches in an ULTRADIR that isn't
    /// there is told of them once, and one that looks elsewhere isn't.
    #[test]
    fn a_program_without_its_patches_is_told_once() {
        let root = crate::test_dir::path("ultrasnd-lacked");
        std::fs::create_dir_all(&root).unwrap();
        let mut cpu = crate::cpu::Cpu::new(root.clone());
        cpu.set_env("ULTRADIR", "C:\\ULTRASND");
        cpu.current_psp = 0x1000;
        looked_for(&mut cpu, "C:\\GAME\\ACPIANO.PAT");
        looked_for(&mut cpu, "C:\\ULTRASND2\\ACPIANO.PAT");
        assert!(cpu.bus.notices.is_empty(), "{:?}", cpu.bus.notices);
        looked_for(&mut cpu, "c:/ultrasnd/midi/acpiano.pat");
        looked_for(&mut cpu, "C:\\ULTRASND\\ULTRASND.INI");
        assert_eq!(cpu.bus.notices.len(), 1, "{:?}", cpu.bus.notices);
        program_ended(&mut cpu.bus, 0x1000);
        looked_for(&mut cpu, "\\ULTRASND\\ULTRASND.INI");
        assert_eq!(cpu.bus.notices.len(), 2);
        // With the software there, a patch it lacks is the game's affair.
        program_ended(&mut cpu.bus, 0x1000);
        std::fs::create_dir_all(root.join("ULTRASND")).unwrap();
        looked_for(&mut cpu, "C:\\ULTRASND\\MIDI\\MINE.PAT");
        assert_eq!(cpu.bus.notices.len(), 2);
    }

    #[test]
    fn dos_names() {
        for name in ["ULTRASND.INI", "acpiano.pat", "MIDI", "A.B", "X-1_~2.C"] {
            assert!(is_dos_name(name), "{name}");
        }
        for name in [
            "",
            ".",
            "..",
            ".pat",
            "a.",
            "ninechars.pat",
            "a.long",
            "a b.pat",
            "a.b.c",
            "\u{e9}.pat",
        ] {
            assert!(!is_dos_name(name), "{name}");
        }
    }

    #[test]
    #[cfg(feature = "gravis-patches")]
    fn the_ini_points_at_the_drive() {
        let fs = drive('X');
        let Some(Node::Bytes(ini)) = fs.file("ULTRASND\\ULTRASND.INI") else {
            panic!("no ULTRASND.INI");
        };
        let ini = String::from_utf8(ini.to_vec()).unwrap();
        assert_eq!(PatchBank::patch_dir(&ini).as_deref(), Some("X:\\ULTRASND\\MIDI\\"));
        assert!(!ini.to_ascii_uppercase().contains("C:\\ULTRASND"));
        assert!(ini.contains("PatchDir=X:\\ULTRASND\\MIDI\\\r\n0=acpiano\r\n"));
        assert!(fs.is_dir("ULTRASND\\MIDI"));
        assert_eq!(
            fs.file("ULTRASND\\MIDI\\ACPIANO.PAT").map(Node::len),
            file("MIDI\\ACPIANO.PAT").map(|d| d.len() as u64)
        );
    }

    #[test]
    #[cfg(feature = "gravis-patches")]
    fn the_bank_on_the_drive_is_the_builtin_one() {
        let mut disk = DiskController::new(std::path::PathBuf::from("."));
        disk.mount_memory(b'X' - b'A', drive('X'), LABEL).unwrap();
        let (mut bank, dir) = patch_bank(&disk, "X:\\ULTRASND\\").unwrap();
        assert_eq!(dir, "X:\\ULTRASND\\MIDI");
        assert_eq!(bank.file_count(), PatchBank::builtin().file_count());
        assert_eq!(bank.melodic(0).unwrap().samples.len(), PatchBank::builtin().melodic(0).unwrap().samples.len());
    }
}
