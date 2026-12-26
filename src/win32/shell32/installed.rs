//! The programs Windows setups installed, as the settings window's Games
//! page shows them: the shell links in the folders of the Start Menu's
//! Programs, where both a Windows 3.1 setup's Program Manager groups
//! (progman.rs) and a Windows 95 setup's shortcuts are kept. Each link
//! gives its program, folder, arguments and a 16 by 16 picture of its
//! icon, read from the files as they are, without the built-in Windows
//! running.

use super::{extract, link};
use crate::cpu::Cpu;
use crate::win32::kernel32::files;
use std::path::{Path, PathBuf};

/// A program a setup installed: one shell link.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct InstalledItem {
    /// The link's name, without `.lnk`.
    pub title: String,
    /// The program, a full DOS path (long names).
    pub path: String,
    pub arguments: String,
    /// The folder it runs in; empty for the program's own.
    pub directory: String,
    /// Its icon, 16 by 16 RGBA; None for none.
    pub icon: Option<Vec<u8>>,
    /// Whether it is a program the prompt can start (a .EXE, .COM or
    /// .BAT file at a full DOS path that a `[launch]` takes, a PIF's
    /// program in place of the PIF) rather than a document or something
    /// else (`not_startable` says what).
    pub program: bool,
    /// The drives it was installed with, when they aren't the ones
    /// mounted now (an install remembered from an earlier run); empty for
    /// the drives as they are.
    pub drives: Vec<crate::mount::MountSpec>,
    /// The launcher's machine settings, for a shared portable library.
    pub launcher: Option<PathBuf>,
}

impl InstalledItem {
    /// The `[launch]` that starts it as its shortcut does: its program,
    /// in upper case, its folder where that isn't the program's own, and
    /// its arguments.
    pub fn launch(&self) -> crate::launch::Launch {
        // As a `[launch]` reads it (`launch::dos_path`): ASCII letters
        // upper-cased, the others as they are.
        let game =
            crate::launch::dos_path(&self.path).unwrap_or_else(|_| self.path.to_ascii_uppercase());
        // A folder without its last backslash, but a root as `D:\`.
        let folder_of = |path: &str| {
            let path = path.trim_end_matches('\\');
            if path.len() == 2 {
                format!("{}\\", path)
            } else {
                path.to_string()
            }
        };
        let own = folder_of(game.rsplit_once('\\').map_or("", |(d, _)| d));
        // A folder a `[launch]` can't take (not a full DOS path) is left
        // out: the program runs in its own.
        let folder = crate::launch::dos_folder(&folder_of(&self.directory)).unwrap_or_default();
        crate::launch::Launch {
            folder: (!folder.is_empty() && folder != own).then_some(folder),
            args: (!self.arguments.is_empty()).then(|| self.arguments.clone()),
            game,
            ..Default::default()
        }
    }

    /// The drive (0 for A:) of its program, where its path names one.
    pub fn drive(&self) -> Option<u8> {
        match self.path.as_bytes() {
            [d, b':', ..] if d.is_ascii_alphabetic() => Some(d.to_ascii_uppercase() - b'A'),
            _ => None,
        }
    }

    /// Why the prompt can't start it (`program` is false): its path isn't
    /// one a `[launch]` takes, its PIF's program wasn't found, or it is a
    /// document.
    pub fn not_startable(&self) -> String {
        match extension(&self.path).as_str() {
            "EXE" | "COM" | "BAT" => match crate::launch::dos_path(&self.path) {
                Err(e) => format!("{} can't be started from here: {}", self.title, e),
                Ok(_) => format!("{} can't be started from here", self.title),
            },
            "PIF" => format!(
                "{} starts the PIF {}, whose program isn't there",
                self.title, self.path
            ),
            _ => format!("{} is a document, not a program", self.title),
        }
    }
}

/// What the Games page says when `item` is started at the prompt with
/// the built-in Windows off, which a setup's programs need: its profile
/// (A) turns it on.
pub fn windows_off(item: &InstalledItem) -> String {
    format!(
        "{} needs the built-in Windows, which is off: A adds it to the games with it on",
        item.title
    )
}

/// The extension of the file `path`, in upper case; empty for none.
fn extension(path: &str) -> String {
    let name = path.rsplit(['\\', ':']).next().unwrap_or(path);
    name.rsplit_once('.')
        .map_or("", |(_, e)| e)
        .to_ascii_uppercase()
}

/// What the shortcut `data` starts, as an `InstalledItem` keeps it: its
/// program, arguments and folder, and whether the prompt can start it
/// (`InstalledItem::program`). A link to a PIF (pif.rs), as Windows 3.1
/// setups make for DOS programs, starts the DOS program the PIF names,
/// as Windows starts it (dosvm.rs): in the PIF's folder or else the
/// link's, with the link's arguments or else the PIF's parameters.
/// `read` gives a file's bytes by its DOS path.
fn target(
    data: link::LinkData,
    read: impl FnOnce(&str) -> Option<Vec<u8>>,
) -> (String, String, String, bool) {
    let (mut path, mut arguments, mut directory) = (data.path, data.arguments, data.directory);
    if extension(&path) == "PIF"
        && let Some(pif) = read(&path).and_then(|bytes| crate::win32::pif::parse(&bytes))
    {
        // The program by its full path: as the PIF names it, from the
        // root of the PIF's drive, or in the PIF's folder.
        let pif_folder = path.rsplit_once('\\').map_or("", |(d, _)| d);
        let program = match pif.program.as_bytes() {
            [_, b':', b'\\', ..] => Some(pif.program.clone()),
            [b'\\', ..] => path
                .get(..2)
                .map(|drive| format!("{}{}", drive, pif.program)),
            [_, b':', ..] => None,
            _ => {
                let folder = if pif.directory.is_empty() {
                    pif_folder
                } else {
                    pif.directory.trim_end_matches('\\')
                };
                Some(format!("{}\\{}", folder, pif.program))
            }
        };
        if let Some(program) = program {
            path = program;
            if arguments.is_empty() && pif.parameters != "?" {
                arguments = pif.parameters;
            }
            if !pif.directory.is_empty() {
                directory = pif.directory;
            }
        }
    }
    let program = matches!(extension(&path).as_str(), "EXE" | "COM" | "BAT")
        && crate::launch::dos_path(&path).is_ok();
    (path, arguments, directory, program)
}

/// A group: a folder of the Start Menu's Programs.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct InstalledGroup {
    /// The folder's name, a folder in it as `Group\Folder`.
    pub name: String,
    pub items: Vec<InstalledItem>,
    /// Where its C: is, for a group of an install remembered from an
    /// earlier run whose C: isn't mounted now; empty for the C: as it is.
    pub place: String,
}

/// The groups with links in them, the folders' order kept.
pub fn list(cpu: &mut Cpu) -> Vec<InstalledGroup> {
    let was = cpu.bus.disk.set_long_name_call(true);
    let mut groups = Vec::new();
    let programs = super::folders::programs_folder(cpu);
    folder(cpu, &programs, "", &mut groups, 0);
    cpu.bus.disk.set_long_name_call(was);
    groups
}

/// The groups of the folder `dir`, named under `prefix`.
fn folder(cpu: &mut Cpu, dir: &str, prefix: &str, groups: &mut Vec<InstalledGroup>, depth: usize) {
    let Ok(entries) = files::find(cpu, dir, "*") else {
        return;
    };
    let mut items = Vec::new();
    let mut folders = Vec::new();
    for entry in entries {
        if entry.name == "." || entry.name == ".." {
            continue;
        }
        let path = format!("{}\\{}", dir, entry.name);
        if entry.attributes & 0x10 != 0 {
            folders.push((path, entry.name));
        } else if let Some(stem) = strip_lnk(&entry.name)
            && let Some(item) = item(cpu, &path, stem)
        {
            items.push(item);
        }
    }
    // Programs first, then the documents, each in the folder's order.
    items.sort_by_key(|i: &InstalledItem| !i.program);
    if !items.is_empty() {
        groups.push(InstalledGroup {
            name: group_name(prefix),
            items,
            place: String::new(),
        });
    }
    if depth < 4 {
        for (path, name) in folders {
            let name = if prefix.is_empty() {
                name
            } else {
                format!("{}\\{}", prefix, name)
            };
            folder(cpu, &path, &name, groups, depth + 1);
        }
    }
}

fn strip_lnk(name: &str) -> Option<&str> {
    let (stem, ext) = name.rsplit_once('.')?;
    ext.eq_ignore_ascii_case("lnk").then_some(stem)
}

/// The link at `path`, named `title`.
fn item(cpu: &mut Cpu, path: &str, title: &str) -> Option<InstalledItem> {
    let bytes = files::read_whole(cpu, path).ok()?;
    let data = link::parse(&bytes, crate::win32::nls::ansi(cpu))?;
    if data.path.is_empty() {
        return None;
    }
    let (icon_file, index) = if data.icon.is_empty() {
        (data.path.clone(), 0)
    } else {
        (data.icon.clone(), data.icon_index as i32)
    };
    let found = icon_names(&icon_file)
        .iter()
        .find_map(|name| icon(cpu, name, index));
    // Kept for this shortcut: C:'s host folder and the link's path.
    let c_host = cpu
        .bus
        .disk
        .all_drives()
        .into_iter()
        .find(|info| info.drive == 2)
        .and_then(|info| info.mount)
        .map(|m| std::path::absolute(&m.path).unwrap_or(m.path))
        .unwrap_or_default();
    let folder = crate::config::install_key(&c_host);
    let icon = kept_icon(cpu, &format!("{}|{}", folder.display(), path), found);
    let (path, arguments, directory, program) =
        target(data, |pif| files::read_whole(cpu, pif).ok());
    Some(InstalledItem {
        title: title.to_string(),
        path,
        arguments,
        directory,
        icon,
        program,
        drives: Vec::new(),
        launcher: None,
    })
}

/// The icon `index` of the file `name`, 16 by 16; the cache keeps it,
/// under the image or folder its drive has now, as another CD in the
/// drive has other files of the same names.
fn icon(cpu: &mut Cpu, name: &str, index: i32) -> Option<Vec<u8>> {
    let place = match name.as_bytes() {
        [letter, b':', ..] => cpu
            .bus
            .disk
            .drive_info(letter.to_ascii_uppercase().wrapping_sub(b'A'))
            .and_then(|info| info.image.or(info.root))
            .unwrap_or_default(),
        _ => PathBuf::new(),
    };
    let key = format!(
        "{}|{}|{}",
        place.display(),
        name.to_ascii_uppercase(),
        index
    );
    if let Some(found) = cpu.bus.installed.icons.get(&key) {
        return found.clone();
    }
    let found = files::read_whole(cpu, name)
        .ok()
        .and_then(|file| extract::rgba16(&file, index));
    cpu.bus.installed.icons.insert(key, found.clone());
    found
}

/// Keep an icon read on the host's disk, so the list shows a shortcut's
/// icon also while its file's disc is out of the drive: `found` is
/// written to the icon folder, and an icon not found now (its CD taken
/// out) comes from there.
fn kept_icon(cpu: &mut Cpu, key: &str, found: Option<Vec<u8>>) -> Option<Vec<u8>> {
    let Some(dir) = cpu.bus.installed.cache.clone() else {
        return found;
    };
    // FNV-1a of the key, case and the kind of slash ignored, for a
    // short file name.
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for b in key.to_ascii_uppercase().replace('/', "\\").bytes() {
        hash = (hash ^ b as u64).wrapping_mul(0x100_0000_01b3);
    }
    let name = format!("{:016x}.rgba", hash);
    let file = dir.join(&name);
    cpu.bus.installed.kept.push(name);
    match found {
        Some(icon) => {
            // Written again when it changed: a setup run again can give
            // the shortcut another icon.
            if cpu.bus.installed.keep
                && std::fs::read(&file).ok().as_deref() != Some(icon.as_slice())
            {
                let _ = std::fs::create_dir_all(&dir).and_then(|()| std::fs::write(&file, &icon));
            }
            Some(icon)
        }
        None => std::fs::read(&file).ok().filter(|b| b.len() == 16 * 16 * 4),
    }
}

/// What the machine keeps for the Games page: the groups as last read,
/// the icons read, and the groups setups added since the window last
/// showed them.
#[derive(Clone, Debug, Default)]
pub struct Installed {
    pub groups: Vec<InstalledGroup>,
    pub icons: std::collections::HashMap<String, Option<Vec<u8>>>,
    /// Groups setups added links to, a setup started at the prompt.
    pub added: Vec<String>,
    /// The WIN command asked for the list.
    pub requested: bool,
    /// The folder icons are kept in for when their files are gone (the
    /// CD out); None keeps none.
    pub cache: Option<std::path::PathBuf>,
    /// Whether icons read are written there: only where installs are
    /// remembered (a host folder as C:, not a deterministic run).
    pub keep: bool,
    /// The frontend remembers installs and keeps their icons: the
    /// desktop program's, in a run that isn't deterministic.
    pub remember: bool,
    /// The files there of the icons the last listing looked up
    /// (`prune_kept`).
    pub kept: Vec<String>,
}

/// Delete the kept icons the last listing didn't look up: their
/// shortcuts are gone.
pub fn prune_kept(cpu: &Cpu) {
    let installed = &cpu.bus.installed;
    let Some(dir) = installed.cache.as_ref().filter(|_| installed.keep) else {
        return;
    };
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.ends_with(".rgba") && !installed.kept.contains(&name) {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

/// The name the list gives the group in the folder `folder` of
/// Programs: its path there, and "Programs" for links in Programs itself,
/// which some setups put there.
fn group_name(folder: &str) -> String {
    if folder.is_empty() {
        "Programs".to_string()
    } else {
        folder.to_string()
    }
}

/// The files an icon named `name` in a link is looked for as: the name
/// itself, or one without a folder (as Windows 3.1 setups give
/// MORICONS.DLL) in the Windows folder and its SYSTEM folder.
fn icon_names(name: &str) -> Vec<String> {
    if name.contains(['\\', ':']) {
        vec![name.to_string()]
    } else {
        vec![
            format!("C:\\WINDOWS\\{}", name),
            format!("C:\\WINDOWS\\SYSTEM\\{}", name),
        ]
    }
}

/// What the frontend does for the Games page's list (`take_request`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Request {
    /// Open the settings window at the list: for WIN (no groups), or at
    /// the groups a setup added, which the frontend also remembers.
    Show(Vec<String>),
    /// Only remember the install that added the groups, with
    /// `open_games_after_setup` off, so the list has it in later runs too.
    Remember(Vec<String>),
}

/// What the Games page's list asks for now: WIN's list, or the groups
/// setups added once the setup has ended at the prompt and no batch file
/// runs, shown or, with `setup_list` off (`open_games_after_setup`), only
/// remembered. None while the window is open (`window_open`), keeping
/// the groups for when it closes.
pub fn take_request(cpu: &mut Cpu, setup_list: bool, window_open: bool) -> Option<Request> {
    if window_open {
        cpu.bus.installed.requested = false;
        return None;
    }
    let win = std::mem::take(&mut cpu.bus.installed.requested);
    let ended = !cpu.bus.installed.added.is_empty() && cpu.shell_idle() && !cpu.batch.is_active();
    if ended {
        let added = std::mem::take(&mut cpu.bus.installed.added);
        Some(if setup_list {
            Request::Show(added)
        } else {
            Request::Remember(added)
        })
    } else {
        win.then(|| Request::Show(Vec::new()))
    }
}

/// Read the groups again into the machine's list.
pub fn refresh(cpu: &mut Cpu) {
    cpu.bus.installed.groups = list(cpu);
}

/// A setup wrote the link `file`: when it is in the Start Menu's
/// Programs and no batch lines wait after the setup (as they do after a
/// `[launch]` installer and its game's start), its group is one to show.
/// A batch file whose last line is the setup (an INSTALL.BAT typed at
/// the prompt) has none left, and counts as the setup typed. A link
/// written by its short names (`STARTM~1`) is matched by its long ones.
pub fn link_written(cpu: &mut Cpu, file: &str) {
    if cpu.batch.is_active() {
        return;
    }
    let file = &long_path(cpu, file);
    // The registry's Programs folder can name it by short names too.
    let programs = long_path(cpu, &super::folders::programs_folder(cpu));
    let programs = format!("{}\\", programs.trim_end_matches('\\'));
    let Some(rest) = file
        .get(..programs.len())
        .filter(|p| p.eq_ignore_ascii_case(&programs))
        .map(|_| &file[programs.len()..])
    else {
        return;
    };
    let group = group_name(rest.rsplit_once('\\').map_or("", |(g, _)| g));
    if !cpu
        .bus
        .installed
        .added
        .iter()
        .any(|g| g.eq_ignore_ascii_case(&group))
    {
        cpu.bus.installed.added.push(group);
    }
}

/// The full DOS path `full` (`C:\\...`) with each of its names the long
/// one, where the drive has long names.
fn long_path(cpu: &Cpu, full: &str) -> String {
    let Some(root) = full.get(..3).filter(|r| r.ends_with(":\\")) else {
        return full.to_string();
    };
    // `dir`: the folder of the next name, as the path gives it.
    let (mut dir, mut out) = (root.to_string(), root.to_string());
    for name in full[3..].split('\\') {
        if !out.ends_with('\\') {
            out.push('\\');
        }
        out.push_str(&crate::win32::kernel32::long_name(cpu, &dir, name));
        if !dir.ends_with('\\') {
            dir.push('\\');
        }
        dir.push_str(name);
    }
    out
}

/// The groups of an install remembered from an earlier run: its C: `c`
/// (a host folder, with the folder its changes went to, `-overlay`, over
/// it), its drives `drives` (C: among them), read from the host's files,
/// shown as at `place`.
pub fn list_host(
    cpu: &mut Cpu,
    c: &crate::mount::MountSpec,
    drives: &[crate::mount::MountSpec],
    place: &str,
) -> Vec<InstalledGroup> {
    let mut groups = Vec::new();
    let Some(tree) = Tree::new(c, drives) else {
        return groups;
    };
    let registry = tree.read(crate::win32::registry::FILE.trim_start_matches("C:\\"));
    let folder = super::folders::programs_folder_in(cpu, registry.as_deref());
    // Only a Programs on its C: is in its folder.
    let Some(rest) = folder
        .get(..3)
        .filter(|p| p.eq_ignore_ascii_case("C:\\"))
        .map(|_| &folder[3..])
    else {
        return groups;
    };
    let host = Host {
        c_dir: &c.path,
        c: &tree,
        drives,
    };
    host.folder(cpu, rest, "", &mut groups, 0);
    for group in &mut groups {
        group.place = place.to_string();
    }
    groups
}

/// Windows' own programs that show a document: a setup's shortcut to one
/// with a file to open is a Read Me or a help, not the game.
const VIEWERS: [&str; 8] = [
    "NOTEPAD.EXE",
    "WRITE.EXE",
    "WORDPAD.EXE",
    "WINHELP.EXE",
    "WINHLP32.EXE",
    "MPLAYER.EXE",
    "PBRUSH.EXE",
    "MSPAINT.EXE",
];

/// The programs among `items` that may be a game a setup installed: no
/// document, nor one in Windows' own viewer, and the setup's own
/// shortcuts (to set it up again or take it away) after the rest.
pub fn game_programs(items: impl Iterator<Item = InstalledItem>) -> Vec<InstalledItem> {
    let viewer = |i: &InstalledItem| {
        let program = i.path.rsplit('\\').next().unwrap_or("");
        !i.arguments.trim().is_empty() && VIEWERS.iter().any(|v| program.eq_ignore_ascii_case(v))
    };
    let mut items: Vec<InstalledItem> = items.filter(|i| i.program && !viewer(i)).collect();
    items.sort_by_key(|i| is_setup(&i.title));
    items
}

/// Whether a program's title or file name says it sets a game up or takes
/// it away.
fn is_setup(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    ["setup", "install", "uninst", "remove"].iter().any(|w| name.contains(w))
}

/// The programs on the drive C: `c`, a host folder that isn't mounted,
/// one of which may be the game an installer put there: those the Start
/// Menu's shortcuts start, else, as after a DOS installer, the program
/// files outside the Windows folder, the largest first and those that
/// set up or take away last.
pub fn programs_on(cpu: &mut Cpu, c: &crate::mount::MountSpec) -> Vec<InstalledItem> {
    let groups = list_host(cpu, c, &[], "");
    let items = game_programs(groups.into_iter().flat_map(|g| g.items));
    if items.iter().any(|i| !is_setup(&i.title)) {
        return items;
    }
    let mut found = Vec::new();
    if let Some(tree) = Tree::new(c, &[]) {
        tree.programs("", 0, &mut found);
    }
    found.sort_by_key(|(size, item)| (is_setup(&item.title), std::cmp::Reverse(*size)));
    let more = found.into_iter().map(|(_, item)| item);
    more.chain(items).collect()
}

/// A drive's files on the host, as DOS sees them when it is mounted: its
/// folder with the changes in its `-overlay` folder over it, a file or
/// folder deleted there hidden (overlay.rs), read without writing.
struct Tree(crate::overlay::Overlay);

impl Tree {
    /// The files of `spec`, a folder; None for an image.
    fn new(spec: &crate::mount::MountSpec, drives: &[crate::mount::MountSpec]) -> Option<Tree> {
        if !spec.path.is_dir() {
            return None;
        }
        // An overlay folder that isn't there has no changes, and isn't
        // made by reading.
        let upper = spec.opts.overlay.clone().filter(|o| o.is_dir());
        let guard = crate::host_guard::HostGuard::of(drives.iter().chain([spec]));
        let lower = crate::overlay::Folder::new(spec.path.clone(), guard.clone());
        crate::overlay::Overlay::guarded(Box::new(lower), upper, guard)
            .ok()
            .map(Tree)
    }

    /// The path of `rest` (a DOS path in the drive, backslashes between
    /// its names) as the tree spells it, each name matched without regard
    /// to case; None where it isn't there.
    fn find(&self, rest: &str) -> Option<String> {
        use crate::hostfs::Backend;
        let mut path = String::new();
        for name in rest.split('\\').filter(|n| !n.is_empty()) {
            let found = self
                .0
                .read_dir(Path::new(&path))
                .ok()?
                .into_iter()
                .map(|e| e.name.to_string_lossy().into_owned())
                .find(|n| n.eq_ignore_ascii_case(name))?;
            if !path.is_empty() {
                path.push('/');
            }
            path.push_str(&found);
        }
        Some(path)
    }

    /// The names in the folder `rest`, each with whether it is a folder.
    fn names(&self, rest: &str) -> Vec<(String, bool)> {
        use crate::hostfs::Backend;
        self.find(rest)
            .and_then(|path| self.0.read_dir(Path::new(&path)).ok())
            .unwrap_or_default()
            .into_iter()
            .map(|e| (e.name.to_string_lossy().into_owned(), e.is_dir))
            .collect()
    }

    /// The program files in the folder `path`, as the tree spells it, and
    /// the folders in it, each with its size.
    fn programs(&self, path: &str, depth: usize, found: &mut Vec<(u64, InstalledItem)>) {
        use crate::hostfs::Backend;
        // Windows' folder, and what the built-in Windows makes in Program
        // Files. A game's own folders can have these names.
        let system: &[&str] = match path.to_ascii_lowercase().as_str() {
            "" => &["windows"],
            "program files" => &["accessories", "common files", "internet explorer"],
            _ => &[],
        };
        let mut entries = self.0.read_dir(Path::new(path)).unwrap_or_default();
        entries.sort_by(|a, b| a.name.cmp(&b.name));
        for entry in entries {
            let name = entry.name.to_string_lossy().into_owned();
            let full = match path {
                "" => name.clone(),
                _ => format!("{}/{}", path, name),
            };
            if entry.is_dir {
                if depth < 4 && !system.iter().any(|s| s.eq_ignore_ascii_case(&name)) {
                    self.programs(&full, depth + 1, found);
                }
                continue;
            }
            let dos = format!("C:\\{}", full.replace('/', "\\"));
            let runs = matches!(extension(&name).as_str(), "EXE" | "COM" | "BAT")
                // The prompt finds a file by its name in code page 437.
                && dos.is_ascii()
                && crate::launch::dos_path(&dos).is_ok();
            if !runs {
                continue;
            }
            let size = entry.len.or_else(|| {
                let file = self.0.metadata(Path::new(&full)).ok()?;
                Some(file.len)
            });
            let item = InstalledItem {
                title: name,
                path: dos,
                program: true,
                ..Default::default()
            };
            found.push((size.unwrap_or(0), item));
        }
    }

    /// The bytes of the file `rest`.
    fn read(&self, rest: &str) -> Option<Vec<u8>> {
        use crate::hostfs::Backend;
        use std::io::Read;
        let path = self.find(rest)?;
        let mode = crate::hostfs::Mode {
            read: true,
            ..Default::default()
        };
        let mut file = self.0.open(Path::new(&path), mode).ok()?;
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes).ok()?;
        Some(bytes)
    }
}

/// A remembered install's files on the host: its C: folder `c_dir`, its
/// C: as DOS sees it (`c`) and its drives.
struct Host<'a> {
    c_dir: &'a Path,
    c: &'a Tree,
    drives: &'a [crate::mount::MountSpec],
}

impl Host<'_> {
    /// The groups of C:'s folder `dir` (a DOS path without `C:\\`), named
    /// under `prefix`.
    fn folder(
        &self,
        cpu: &mut Cpu,
        dir: &str,
        prefix: &str,
        groups: &mut Vec<InstalledGroup>,
        depth: usize,
    ) {
        let mut names = self.c.names(dir);
        names.sort();
        let mut items = Vec::new();
        let mut folders = Vec::new();
        for (name, is_dir) in names {
            let rest = format!("{}\\{}", dir.trim_end_matches('\\'), name);
            if is_dir {
                folders.push((rest, name));
            } else if let Some(stem) = strip_lnk(&name)
                && let Some(item) = self.item(cpu, &rest, stem)
            {
                items.push(item);
            }
        }
        items.sort_by_key(|i: &InstalledItem| !i.program);
        if !items.is_empty() {
            groups.push(InstalledGroup {
                name: group_name(prefix),
                items,
                place: String::new(),
            });
        }
        if depth < 4 {
            for (rest, name) in folders {
                let name = if prefix.is_empty() {
                    name
                } else {
                    format!("{}\\{}", prefix, name)
                };
                self.folder(cpu, &rest, &name, groups, depth + 1);
            }
        }
    }

    /// The link at `C:\\` and `rest`, named `title`.
    fn item(&self, cpu: &mut Cpu, rest: &str, title: &str) -> Option<InstalledItem> {
        let bytes = self.c.read(rest)?;
        let data = link::parse(&bytes, crate::win32::nls::ansi(cpu))?;
        if data.path.is_empty() {
            return None;
        }
        let (icon_file, index) = if data.icon.is_empty() {
            (data.path.clone(), 0)
        } else {
            (data.icon.clone(), data.icon_index as i32)
        };
        // Read once a run, as the mounted C:'s are (`icon`).
        let read = format!(
            "{}|{}|{}",
            self.c_dir.display(),
            icon_file.to_ascii_uppercase(),
            index
        );
        let found = match cpu.bus.installed.icons.get(&read) {
            Some(found) => found.clone(),
            None => {
                let found = icon_names(&icon_file).iter().find_map(|name| {
                    self.file(cpu, name)
                        .and_then(|file| extract::rgba16(&file, index))
                });
                cpu.bus.installed.icons.insert(read, found.clone());
                found
            }
        };
        // Kept for this shortcut, under the same name as when its C: was
        // mounted: C:'s folder and the link's DOS path.
        let key = format!(
            "{}|C:\\{}",
            crate::config::install_key(self.c_dir).display(),
            rest.trim_start_matches('\\')
        );
        let icon = kept_icon(cpu, &key, found);
        let (path, arguments, directory, program) = target(data, |pif| self.file(cpu, pif));
        Some(InstalledItem {
            title: title.to_string(),
            path,
            arguments,
            directory,
            icon,
            program,
            drives: self.drives.to_vec(),
            launcher: None,
        })
    }

    /// The file at the DOS path `name`: on its C:, in another drive of it
    /// that is a folder, or through the drive mounted now when that is
    /// the same image (its CD in the drive).
    fn file(&self, cpu: &mut Cpu, name: &str) -> Option<Vec<u8>> {
        // A full path (`C:\\...`); a drive's own folder (`C:GAME.ICO`)
        // has no meaning here.
        let bytes = name.as_bytes();
        if bytes.len() < 3 || bytes[1] != b':' || bytes[2] != b'\\' {
            return None;
        }
        let drive = bytes[0].to_ascii_uppercase().wrapping_sub(b'A');
        let rest = &name[3..];
        if drive == 2 {
            return self.c.read(rest);
        }
        let spec = self.drives.iter().find(|d| d.drive == drive)?;
        if let Some(tree) = Tree::new(spec, self.drives) {
            return tree.read(rest);
        }
        let same = cpu
            .bus
            .disk
            .all_drives()
            .into_iter()
            .any(|info| info.drive == drive && info.mount.is_some_and(|m| m.path == spec.path));
        if !same {
            return None;
        }
        let was = cpu.bus.disk.set_long_name_call(true);
        let file = files::read_whole(cpu, name).ok();
        cpu.bus.disk.set_long_name_call(was);
        file
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// After a DOS installer, C: has no shortcuts: its program files are
    /// offered, the largest first, the setup last, Windows' own not at
    /// all, those in the folder its changes went to included.
    #[test]
    fn a_dos_install_offers_its_programs() {
        let dir = std::path::absolute(crate::test_dir::path("installed-programs-on")).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        let file = |name: &str, size: usize| {
            let path = dir.join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, vec![0; size]).unwrap();
        };
        file("c/WINDOWS/NOTEPAD.EXE", 90);
        file("c/GAME/SETUP.EXE", 80);
        file("c/GAME/README.TXT", 70);
        file("c/GAME/WINDOWS/WINGAME.EXE", 30);
        file("c/GAME/F\u{dc}R.EXE", 60);
        file("c/GAME/DOS4GW.EXE", 20);
        file("saves/GAME/GAME.EXE", 50);
        let mut c = crate::mount::MountSpec {
            drive: 2,
            path: dir.join("c"),
            opts: Default::default(),
        };
        c.opts.overlay = Some(dir.join("saves"));
        let mut cpu = Cpu::new(dir.clone());
        let paths: Vec<String> =
            programs_on(&mut cpu, &c).into_iter().map(|i| i.launch().game).collect();
        assert_eq!(
            paths,
            [
                "C:\\GAME\\GAME.EXE",
                "C:\\GAME\\WINDOWS\\WINGAME.EXE",
                "C:\\GAME\\DOS4GW.EXE",
                "C:\\GAME\\SETUP.EXE"
            ]
        );
    }

    fn item(path: &str, directory: &str, arguments: &str) -> InstalledItem {
        InstalledItem {
            path: path.to_string(),
            directory: directory.to_string(),
            arguments: arguments.to_string(),
            ..Default::default()
        }
    }

    /// A shortcut's `[launch]`: its program in upper case, its folder
    /// only where that isn't the program's own (a root as `D:\`), its
    /// arguments as they are.
    #[test]
    fn a_shortcut_is_a_launch() {
        let launch = item("D:\\vampire\\vampire.exe", "D:\\", "").launch();
        assert_eq!(launch.game, "D:\\VAMPIRE\\VAMPIRE.EXE");
        assert_eq!(launch.folder.as_deref(), Some("D:\\"));
        assert_eq!(launch.args, None);
        let launch = item("C:\\GAME\\GAME.EXE", "C:\\game\\", "-Window").launch();
        assert_eq!(launch.folder, None, "the program's own folder");
        assert_eq!(launch.args.as_deref(), Some("-Window"));
        let launch = item("D:\\SETUP.EXE", "D:", "").launch();
        assert_eq!(launch.folder, None, "D: is the root, the program's own");
        assert_eq!(item("C:\\G.EXE", "", "").launch().folder, None);
        // ASCII letters upper-cased, as a `[launch]` has them: the others
        // stay, so the path still names the file.
        let launch = item("C:\\Spiele\\Große Schlacht\\game.exe", "", "").launch();
        assert_eq!(launch.game, "C:\\SPIELE\\GROßE SCHLACHT\\GAME.EXE");
    }

    /// A PIF of `program`, `directory` and `parameters` (pif.rs's basic
    /// section only).
    fn pif(program: &str, directory: &str, parameters: &str) -> Vec<u8> {
        let mut b = vec![0u8; 0x171];
        b[0x24..0x24 + program.len()].copy_from_slice(program.as_bytes());
        b[0x65..0x65 + directory.len()].copy_from_slice(directory.as_bytes());
        b[0xA5..0xA5 + parameters.len()].copy_from_slice(parameters.as_bytes());
        b
    }

    fn link(path: &str, arguments: &str, directory: &str) -> link::LinkData {
        link::LinkData {
            path: path.to_string(),
            arguments: arguments.to_string(),
            directory: directory.to_string(),
            ..Default::default()
        }
    }

    fn strs(t: &(String, String, String, bool)) -> (&str, &str, &str, bool) {
        (&t.0, &t.1, &t.2, t.3)
    }

    /// A shortcut to a PIF starts the DOS program the PIF names, in its
    /// folder, with its parameters unless the link has arguments; one
    /// whose PIF can't be read isn't a program the prompt starts.
    #[test]
    fn a_shortcut_to_a_pif_starts_its_program() {
        let bytes = pif("GAME.EXE", "D:\\GAME", "/S");
        let read = |path: &str| {
            assert_eq!(path, "C:\\WINDOWS\\GAME.PIF");
            Some(bytes.clone())
        };
        let found = target(link("C:\\WINDOWS\\GAME.PIF", "", ""), read);
        let want = ("D:\\GAME\\GAME.EXE", "/S", "D:\\GAME", true);
        assert_eq!(strs(&found), want);
        let bytes = pif("\\GAME\\GAME.BAT", "", "");
        let found = target(link("D:\\GAME.PIF", "-x", "D:\\"), |_| Some(bytes.clone()));
        let want = ("D:\\GAME\\GAME.BAT", "-x", "D:\\", true);
        assert_eq!(strs(&found), want);
        let found = target(link("C:\\WINDOWS\\GAME.PIF", "", ""), |_| None);
        assert!(!found.3);
    }

    /// The list shows what a link on C: leads to when the game mounts that
    /// folder too, as the machine will, and nothing of another folder.
    #[test]
    fn a_link_shows_what_the_games_drives_have() {
        let dir = crate::test_dir::path("installed-links");
        let _ = std::fs::remove_dir_all(&dir);
        for folder in ["c", "data"] {
            std::fs::create_dir_all(dir.join(folder)).unwrap();
        }
        std::fs::write(dir.join("data/A.TXT"), "a").unwrap();
        if !crate::hostfs::tests::link_folder(&dir.join("data"), &dir.join("c/DATA")) {
            return;
        }
        let spec = |drive, folder| crate::mount::MountSpec {
            drive,
            path: dir.join(folder),
            opts: Default::default(),
        };
        let c = spec(2, "c");
        let shown = |drives: &[_]| Tree::new(&c, drives).unwrap().find("DATA\\A.TXT").is_some();
        assert!(!shown(&[]));
        assert!(shown(&[spec(3, "data")]));
        // Nor are its programs offered to start a game that was installed.
        for file in ["c/GAME.EXE", "data/OTHER.EXE"] {
            std::fs::write(dir.join(file), "MZ").unwrap();
        }
        let mut cpu = Cpu::new(dir.join("c"));
        let found = programs_on(&mut cpu, &c).into_iter().map(|i| i.path);
        assert_eq!(found.collect::<Vec<_>>(), ["C:\\GAME.EXE"]);
    }

    /// A program at a path a `[launch]` can't take (no drive, or a name
    /// DOS can't hold) isn't one the prompt starts, and says why.
    #[test]
    fn a_program_at_a_path_a_launch_can_t_take_isn_t_started() {
        assert!(target(link("C:\\GAME\\GAME.EXE", "", ""), |_| None).3);
        for path in ["GAME.EXE", "C:\\GAME [CD]\\GAME.EXE"] {
            let (path, _, _, program) = target(link(path, "", ""), |_| None);
            assert!(!program, "{path}");
            let item = InstalledItem {
                title: "G".to_string(),
                path,
                ..Default::default()
            };
            assert!(
                item.not_startable()
                    .starts_with("G can't be started from here: ")
            );
            assert_eq!(item.drive(), item.path.starts_with('C').then_some(2));
        }
        let readme = InstalledItem {
            title: "Read Me".to_string(),
            path: "C:\\GAME\\README.TXT".to_string(),
            ..Default::default()
        };
        assert_eq!(
            readme.not_startable(),
            "Read Me is a document, not a program"
        );
    }

    /// A link written in the Start Menu's Programs adds its group, once;
    /// one in a folder inside a group adds "Group\\Folder", one in
    /// Programs itself "Programs"; one elsewhere adds nothing.
    #[test]
    fn a_link_in_programs_adds_its_group() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("target/installed_link_written"));
        let programs = "C:\\WINDOWS\\Start Menu\\Programs";
        link_written(&mut cpu, &format!("{}\\Vendor\\Game.lnk", programs));
        link_written(
            &mut cpu,
            &format!("{}\\VENDOR\\Read Me.lnk", programs.to_uppercase()),
        );
        link_written(&mut cpu, &format!("{}\\Vendor\\Extras\\Tool.lnk", programs));
        link_written(&mut cpu, "C:\\WINDOWS\\Desktop\\Game.lnk");
        link_written(&mut cpu, &format!("{}\\Loose.lnk", programs));
        assert_eq!(
            cpu.bus.installed.added,
            ["Vendor", "Vendor\\Extras", "Programs"]
        );
    }

    /// A remembered install's C: is read as DOS sees it: a shortcut its
    /// overlay deleted (an uninstaller's), or a group folder deleted
    /// there, isn't listed, and names match whatever their case.
    #[test]
    fn a_shortcut_deleted_in_the_overlay_isn_t_listed() {
        let dir = std::path::PathBuf::from("target/installed_overlay_deleted");
        let _ = std::fs::remove_dir_all(&dir);
        let (lower, upper) = (dir.join("c"), dir.join("upper"));
        let programs = lower.join("Windows/START MENU/programs");
        for group in ["Kept", "Gone"] {
            std::fs::create_dir_all(programs.join(group)).unwrap();
        }
        let lnk = |path: &str| {
            link::write(&link::LinkData {
                path: path.to_string(),
                ..Default::default()
            })
        };
        std::fs::write(programs.join("Kept/Game.lnk"), lnk("C:\\G\\G.EXE")).unwrap();
        std::fs::write(programs.join("Kept/Uninstall.lnk"), lnk("C:\\G\\U.EXE")).unwrap();
        std::fs::write(programs.join("Gone/Other.lnk"), lnk("C:\\O\\O.EXE")).unwrap();
        std::fs::create_dir_all(&upper).unwrap();
        let deleted = "Windows/START MENU/programs/Kept/Uninstall.lnk\n\
                       Windows/START MENU/programs/Gone\n";
        std::fs::write(upper.join(crate::overlay::DELETED), deleted).unwrap();
        let mut c = crate::mount::MountSpec {
            drive: 2,
            path: lower,
            opts: Default::default(),
        };
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        let titles = |cpu: &mut Cpu, c: &crate::mount::MountSpec| {
            list_host(cpu, c, std::slice::from_ref(c), "there")
                .iter()
                .map(|g| {
                    let items: Vec<&str> = g.items.iter().map(|i| i.title.as_str()).collect();
                    format!("{}: {}", g.name, items.join(", "))
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(
            titles(&mut cpu, &c),
            ["Gone: Other", "Kept: Game, Uninstall"],
            "without its overlay"
        );
        c.opts.overlay = Some(upper);
        assert_eq!(titles(&mut cpu, &c), ["Kept: Game"]);
    }

    /// An icon read is kept, under its key, for when its file is gone.
    #[test]
    fn an_icon_read_is_kept_for_later() {
        let dir = std::path::PathBuf::from("target/installed_kept_icon");
        let _ = std::fs::remove_dir_all(&dir);
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        let icon = vec![7u8; 16 * 16 * 4];
        assert_eq!(
            kept_icon(&mut cpu, "a", Some(icon.clone())),
            Some(icon.clone())
        );
        assert_eq!(
            kept_icon(&mut cpu, "a", None),
            None,
            "none is kept without a folder"
        );
        cpu.bus.installed.cache = Some(dir.clone());
        kept_icon(&mut cpu, "a", Some(icon.clone()));
        assert_eq!(
            kept_icon(&mut cpu, "a", None),
            None,
            "none written without keep"
        );
        cpu.bus.installed.keep = true;
        kept_icon(&mut cpu, "a", Some(icon.clone()));
        assert_eq!(
            kept_icon(&mut cpu, "A", None),
            Some(icon.clone()),
            "the case of the key aside"
        );
        assert_eq!(kept_icon(&mut cpu, "b", None), None);
        // A listing that looks up only b's icon drops a's.
        cpu.bus.installed.kept.clear();
        kept_icon(&mut cpu, "b", Some(icon));
        prune_kept(&cpu);
        assert_eq!(kept_icon(&mut cpu, "a", None), None, "a's shortcut is gone");
        // A shortcut given another icon (its setup run again) keeps the
        // new one.
        let other = vec![9u8; 16 * 16 * 4];
        kept_icon(&mut cpu, "a", Some(other.clone()));
        assert_eq!(kept_icon(&mut cpu, "a", None), Some(other));
    }
}
