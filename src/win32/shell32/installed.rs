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
    /// Whether it is a program (.EXE, .COM, .BAT, .PIF) rather than a
    /// document or something else to open.
    pub program: bool,
    /// The drives it was installed with, when they aren't the ones
    /// mounted now (an install remembered from an earlier run); empty for
    /// the drives as they are.
    pub drives: Vec<crate::mount::MountSpec>,
}

impl InstalledItem {
    /// The `[launch]` that starts it as its shortcut does: its program,
    /// in upper case, its folder where that isn't the program's own, and
    /// its arguments.
    pub fn launch(&self) -> crate::launch::Launch {
        let game = self.path.to_uppercase();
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
        let folder = folder_of(&self.directory.to_uppercase());
        crate::launch::Launch {
            folder: (!folder.is_empty() && folder != own).then_some(folder),
            args: (!self.arguments.is_empty()).then(|| self.arguments.clone()),
            game,
            ..Default::default()
        }
    }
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
    let ext = data
        .path
        .rsplit_once('.')
        .map_or("", |(_, e)| e)
        .to_ascii_uppercase();
    let program = matches!(ext.as_str(), "EXE" | "COM" | "BAT" | "PIF");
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
    let icon = kept_icon(cpu, &format!("{}|{}", c_host.display(), path), found);
    Some(InstalledItem {
        title: title.to_string(),
        path: data.path,
        arguments: data.arguments,
        directory: data.directory,
        icon,
        program,
        drives: Vec::new(),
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
fn kept_icon(cpu: &Cpu, key: &str, found: Option<Vec<u8>>) -> Option<Vec<u8>> {
    let Some(dir) = cpu.bus.installed.cache.as_ref() else {
        return found;
    };
    // FNV-1a of the key, case and the kind of slash ignored, for a
    // short file name.
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for b in key.to_ascii_uppercase().replace('/', "\\").bytes() {
        hash = (hash ^ b as u64).wrapping_mul(0x100_0000_01b3);
    }
    let name = format!("{:016x}", hash);
    let file = dir.join(format!("{}.rgba", name));
    match found {
        Some(icon) => {
            if !file.exists() {
                let _ = std::fs::create_dir_all(dir).and_then(|()| std::fs::write(&file, &icon));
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
    /// `win32_setup_list` off, so the list has it in later runs too.
    Remember(Vec<String>),
}

/// What the Games page's list asks for now: WIN's list, or the groups
/// setups added once the setup has ended at the prompt and no batch file
/// runs, shown or, with `setup_list` off (`win32_setup_list`), only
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
/// the prompt) has none left, and counts as the setup typed.
pub fn link_written(cpu: &mut Cpu, file: &str) {
    if cpu.batch.is_active() {
        return;
    }
    let programs = format!(
        "{}\\",
        super::folders::programs_folder(cpu).trim_end_matches('\\')
    );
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
    let roots: Vec<&Path> = c
        .opts
        .overlay
        .iter()
        .map(|o| o.as_path())
        .chain([c.path.as_path()])
        .collect();
    let mut groups = Vec::new();
    let registry = crate::win32::registry::FILE.trim_start_matches("C:\\");
    let registry = host_path(&roots, registry).and_then(|(file, _)| std::fs::read(file).ok());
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
        roots: &roots,
        drives,
    };
    host.folder(cpu, rest, "", &mut groups, 0);
    for group in &mut groups {
        group.place = place.to_string();
    }
    groups
}

/// The host path of `rest` (a DOS path in C:, backslashes between its
/// names) in the first of the folders `roots` that has it, each name
/// matched without regard to case; and that folder's number.
fn host_path(roots: &[&Path], rest: &str) -> Option<(PathBuf, usize)> {
    roots.iter().enumerate().find_map(|(n, root)| {
        let mut path = root.to_path_buf();
        for name in rest.split('\\').filter(|n| !n.is_empty()) {
            let found = std::fs::read_dir(&path)
                .ok()?
                .flatten()
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .find(|n| n.eq_ignore_ascii_case(name))?;
            path.push(found);
        }
        Some((path, n))
    })
}

/// A remembered install's files on the host: its C: folder `c_dir`, the
/// folders DOS sees as its C: (`roots`, its overlay first) and its drives.
struct Host<'a> {
    c_dir: &'a Path,
    roots: &'a [&'a Path],
    drives: &'a [crate::mount::MountSpec],
}

impl Host<'_> {
    /// The groups of C:'s folder `dir` (a DOS path without `C:\\`), named
    /// under `prefix`: its names in every root, the first root's where
    /// two have one.
    fn folder(
        &self,
        cpu: &mut Cpu,
        dir: &str,
        prefix: &str,
        groups: &mut Vec<InstalledGroup>,
        depth: usize,
    ) {
        let mut names: Vec<(String, bool)> = Vec::new();
        for root in self.roots {
            let Some((path, _)) = host_path(&[root], dir) else {
                continue;
            };
            let Ok(entries) = std::fs::read_dir(path) else {
                continue;
            };
            for entry in entries.flatten() {
                let name = entry.file_name().to_string_lossy().into_owned();
                if !names.iter().any(|(n, _)| n.eq_ignore_ascii_case(&name)) {
                    names.push((name, entry.path().is_dir()));
                }
            }
        }
        names.sort();
        let mut items = Vec::new();
        let mut folders = Vec::new();
        for (name, is_dir) in names {
            let rest = format!("{}\\{}", dir.trim_end_matches('\\'), name);
            if is_dir {
                folders.push((rest, name));
            } else if let Some(stem) = strip_lnk(&name)
                && let Some((path, _)) = host_path(self.roots, &rest)
                && let Some(item) = self.item(cpu, &path, &rest, stem)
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

    /// The link at the host path `path`, `C:\\` and `rest` to DOS, named
    /// `title`.
    fn item(&self, cpu: &mut Cpu, path: &Path, rest: &str, title: &str) -> Option<InstalledItem> {
        let bytes = std::fs::read(path).ok()?;
        let data = link::parse(&bytes, crate::win32::nls::ansi(cpu))?;
        if data.path.is_empty() {
            return None;
        }
        let ext = data
            .path
            .rsplit_once('.')
            .map_or("", |(_, e)| e)
            .to_ascii_uppercase();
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
            self.c_dir.display(),
            rest.trim_start_matches('\\')
        );
        let icon = kept_icon(cpu, &key, found);
        Some(InstalledItem {
            title: title.to_string(),
            path: data.path,
            arguments: data.arguments,
            directory: data.directory,
            icon,
            program: matches!(ext.as_str(), "EXE" | "COM" | "BAT" | "PIF"),
            drives: self.drives.to_vec(),
        })
    }

    /// The file at the DOS path `name`: on its C:, in another drive of it
    /// that is a folder, or through the drive mounted now when that is
    /// the same image (its CD in the drive).
    fn file(&self, cpu: &mut Cpu, name: &str) -> Option<Vec<u8>> {
        let bytes = name.as_bytes();
        if bytes.len() < 3 || bytes[1] != b':' {
            return None;
        }
        let drive = bytes[0].to_ascii_uppercase().wrapping_sub(b'A');
        let rest = &name[3..];
        if drive == 2 {
            return std::fs::read(host_path(self.roots, rest)?.0).ok();
        }
        let spec = self.drives.iter().find(|d| d.drive == drive)?;
        if spec.path.is_dir() {
            let roots: Vec<&Path> = spec
                .opts
                .overlay
                .iter()
                .map(|o| o.as_path())
                .chain([spec.path.as_path()])
                .collect();
            return std::fs::read(host_path(&roots, rest)?.0).ok();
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

    /// An icon read is kept, under its key, for when its file is gone.
    #[test]
    fn an_icon_read_is_kept_for_later() {
        let dir = std::path::PathBuf::from("target/installed_kept_icon");
        let _ = std::fs::remove_dir_all(&dir);
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        let icon = vec![7u8; 16 * 16 * 4];
        assert_eq!(kept_icon(&cpu, "a", Some(icon.clone())), Some(icon.clone()));
        assert_eq!(
            kept_icon(&cpu, "a", None),
            None,
            "none is kept without a folder"
        );
        cpu.bus.installed.cache = Some(dir.clone());
        kept_icon(&cpu, "a", Some(icon.clone()));
        assert_eq!(
            kept_icon(&cpu, "A", None),
            Some(icon),
            "the case of the key aside"
        );
        assert_eq!(kept_icon(&cpu, "b", None), None);
    }
}
