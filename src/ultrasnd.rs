//! The Ultrasound software on the emulated drives, on a read-only drive of
//! its own: the user's, in the folder `ultrasnd` of rust-dos's directory,
//! else the software built into the `gus` crate, in builds that have it.
//! Also the General MIDI patch bank of the Ultrasound software in ULTRADIR
//! on the mounted drives.

use std::borrow::Cow;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Mutex;

use crate::disk::{DiskController, FileData};
use crate::gus::GusConfig;
use crate::gus::builtin::{DIR, FILES, INSTALLED};
use crate::gus::patch::{PatchBank, PatchFile};
use crate::memfs::{Bytes, Fetched, MemFs, Node};

/// The folder of rust-dos's directory with the user's own software, as the
/// Gravis installer leaves it: `ULTRASND.INI`, and the patches in `MIDI`.
const FOLDER: &str = "ultrasnd";

/// How deep the folders in it are followed.
const DEEPEST: usize = 4;

/// Directories a frontend adds to the search, such as a libretro
/// frontend's system directory.
static SEARCH_DIRS: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

/// Look for the user's own software in `dir` too, before rust-dos's
/// directory.
pub fn add_search_dir(dir: PathBuf) {
    let mut dirs = SEARCH_DIRS.lock().unwrap_or_else(|e| e.into_inner());
    if !dirs.contains(&dir) {
        dirs.push(dir);
    }
}

/// Where the user's own software may be, there or not: in the frontend's
/// directories, then in rust-dos's.
fn user_folders() -> Vec<PathBuf> {
    let mut dirs = SEARCH_DIRS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone();
    #[cfg(not(test))]
    dirs.extend(crate::config::user_dir());
    // Not the developer's own, whose files would change the tests.
    #[cfg(test)]
    dirs.push(tests::user_dir());
    dirs.into_iter().map(|dir| dir.join(FOLDER)).collect()
}

/// Where to put the user's own software.
pub fn user_folder() -> Option<PathBuf> {
    user_folders().into_iter().next()
}

/// The entry `name` of the host folder `dir`, in any case.
fn entry(dir: &Path, name: &str) -> Option<PathBuf> {
    std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .find(|e| e.file_name().eq_ignore_ascii_case(name))
        .map(|e| e.path())
}

/// The user's own software.
struct Own {
    folder: PathBuf,
    /// The text of its `ULTRASND.INI`.
    ini: String,
    /// The folder with the patches of the General MIDI bank.
    patches: PathBuf,
}

/// The user's own software: the first that is all there.
fn own() -> Option<Own> {
    user_folders().into_iter().find_map(own_in)
}

/// The software in the host folder `folder`, if it is all there:
/// `ULTRASND.INI`, without which nothing says what the patches are, and
/// patches.
fn own_in(folder: PathBuf) -> Option<Own> {
    let ini = std::fs::read(entry(&folder, "ULTRASND.INI")?).ok()?;
    let ini = String::from_utf8_lossy(&ini).into_owned();
    let named = PatchBank::patch_dir(&ini).unwrap_or_default();
    let (patches, _) = patch_folder(&folder, &named);
    let is_patch = |path: PathBuf| {
        path.extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("pat"))
    };
    let mut files = std::fs::read_dir(&patches).ok()?.flatten();
    files.any(|e| is_patch(e.path())).then_some(Own {
        folder,
        ini,
        patches,
    })
}

/// The folder in the user's software `folder` that `patch_dir`, a
/// `PatchDir` of its `ULTRASND.INI`, names: on the host, and as DOS has it
/// below the software's directory. The file has the path from where the
/// software was installed (`C:\ULTRASND\MIDI\`), so this is the longest end
/// of it that is there, else `MIDI`, else `folder` itself.
fn patch_folder(folder: &Path, patch_dir: &str) -> (PathBuf, String) {
    let names: Vec<&str> = patch_dir
        .split('\\')
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .collect();
    let there = |end: &[&str]| {
        let found = end
            .iter()
            .try_fold(folder.to_path_buf(), |dir, name| entry(&dir, name))?;
        found
            .is_dir()
            .then(|| (found, end.join("\\").to_ascii_uppercase()))
    };
    (0..names.len())
        .find_map(|at| there(&names[at..]))
        .or_else(|| there(&["MIDI"]))
        .unwrap_or_else(|| (folder.to_path_buf(), String::new()))
}

/// `gus` as it can be installed: without its drive where there is no
/// software to put on it, so that ULTRADIR is where the Gravis installer
/// puts it on C:.
pub fn installed(mut gus: GusConfig) -> GusConfig {
    if FILES.is_empty() && own().is_none() {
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
    let title = "This game looks for the Gravis Ultrasound's patches".to_string();
    // The user's folder is the answer where ULTRADIR follows what is in it,
    // which one set in the configuration or at the prompt doesn't.
    let follows = cpu.bus.ultrasnd_missing && dir == INSTALLED;
    let detail = match user_folder().filter(|_| follows) {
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
    if let Some(own) = own() {
        let bank = PatchBank::from_ini(&own.ini, &own.patches);
        return Ok((bank, format!("in {}", own.patches.display())));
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
/// directories `ULTRASND.INI` names are on that drive: `\ULTRASND\MIDI`, or
/// where the user's own software has them.
pub fn drive(letter: char) -> MemFs {
    let dir = format!("{}:\\{}", letter, DIR);
    let mut fs = MemFs::new();
    if let Some(own) = own() {
        add_folder(&mut fs, &own.folder, DIR, DEEPEST);
        let ini = with_patch_dir(&own.ini, |patch_dir| {
            let (_, below) = patch_folder(&own.folder, patch_dir);
            if below.is_empty() {
                format!("{dir}\\")
            } else {
                format!("{dir}\\{below}\\")
            }
        });
        fs.insert(&format!("{}\\ULTRASND.INI", DIR), Bytes::Owned(ini));
        return fs;
    }
    for &(path, data) in FILES {
        let data = if path.eq_ignore_ascii_case("ULTRASND.INI") {
            let ini = String::from_utf8_lossy(data);
            Bytes::Owned(with_patch_dir(&ini, |_| format!("{}\\MIDI\\", dir)))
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

/// `ini` with every `PatchDir` set to what `patch_dir` gives for it.
fn with_patch_dir(ini: &str, patch_dir: impl Fn(&str) -> String) -> Vec<u8> {
    ini.split_inclusive('\n')
        .map(|line| match line.split_once('=') {
            Some((key, value)) if key.trim().eq_ignore_ascii_case("PatchDir") => {
                let ending = &value[value.trim_end_matches(['\r', '\n']).len()..];
                format!("{}={}{}", key, patch_dir(value.trim()), ending)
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

    /// Each `PatchDir` of the user's `ULTRASND.INI` is the folder it means
    /// in the user's software: that of a second bank as well, and the
    /// software's own folder where the patches are beside the file.
    #[test]
    fn patch_dirs_are_where_the_user_has_the_patches() {
        let folder = user_folder().unwrap();
        std::fs::create_dir_all(folder.join("midi/Extra")).unwrap();
        let below = |dir: &str| patch_folder(&folder, dir).1;
        let nested = [
            below("C:\\ULTRASND\\MIDI\\"),
            below("D:\\SOUND\\MIDI\\EXTRA"),
            below("C:\\ELSEWHERE\\"),
        ];
        std::fs::remove_dir_all(folder.join("midi")).unwrap();
        let ini = "[Melodic Bank 0]\r\nPatchDir=C:\\ULTRASND\\MIDI\\\r\n0=mine\r\n";
        std::fs::write(folder.join("ultrasnd.ini"), ini).unwrap();
        // The file alone isn't the software.
        let alone = own().is_some();
        std::fs::write(folder.join("mine.pat"), patch()).unwrap();
        let mut disk = DiskController::new(std::path::PathBuf::from("."));
        disk.mount_memory(b'X' - b'A', drive('X'), LABEL).unwrap();
        let on_drive = patch_bank(&disk, "X:\\ULTRASND").map(|(_, dir)| dir);
        let place = bank().map(|(_, place)| place);
        std::fs::remove_dir_all(user_dir()).unwrap();
        assert_eq!(nested, ["MIDI", "MIDI\\EXTRA", "MIDI"]);
        assert!(!alone);
        assert_eq!(on_drive.as_deref(), Ok("X:\\ULTRASND"));
        assert!(
            place.as_ref().is_ok_and(|p| p.ends_with(FOLDER)),
            "{place:?}"
        );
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

    /// The message names the user's folder only where software put there
    /// would be found: not after `gusdrive=none`, or with an ULTRADIR set
    /// to somewhere else.
    #[test]
    fn the_folder_is_named_only_where_it_helps() {
        let root = crate::test_dir::path("ultrasnd-advice");
        std::fs::create_dir_all(&root).unwrap();
        let mut cpu = crate::cpu::Cpu::new(root);
        let folder = user_folder().unwrap().display().to_string();
        let mut names_it = |missing: bool, dir: &str| {
            cpu.bus.ultrasnd_missing = missing;
            cpu.bus.ultrasnd_lacked = None;
            cpu.set_env("ULTRADIR", dir);
            looked_for(&mut cpu, &format!("{dir}\\ULTRASND.INI"));
            let (_, detail) = cpu.bus.notices.pop().expect("a notice");
            detail.contains(&folder)
        };
        assert!(names_it(true, INSTALLED));
        assert!(!names_it(false, INSTALLED));
        assert!(!names_it(true, "D:\\GUS"));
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
