//! DOSBox configuration files as a profile's settings, drives and commands.
//! Several files are read as DOSBox reads `-conf a -conf b`: the later
//! ones' settings over the earlier ones', and their `[autoexec]` sections
//! one after the other.

use super::{Imported, host_path};
use crate::keylayout::LayoutSetting;
use crate::mount::{MountCmd, PathContext, parse_drive_letter, parse_mount_tokens, tokenize};
use std::cell::RefCell;
use std::path::{Path, PathBuf};

/// A configuration file: its settings (section and key in lower case) and
/// its `[autoexec]` lines.
#[derive(Debug, Default)]
struct Conf {
    values: Vec<(String, String, String)>,
    autoexec: Vec<String>,
}

fn parse(text: &str) -> Conf {
    let mut conf = Conf::default();
    let mut section = String::new();
    for line in text.lines() {
        let trimmed = line.trim().trim_start_matches('\u{feff}');
        if let Some(name) = trimmed.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
            section = name.trim().to_ascii_lowercase();
            continue;
        }
        if section == "autoexec" {
            if !trimmed.is_empty() && !trimmed.starts_with('#') {
                conf.autoexec.push(trimmed.to_string());
            }
            continue;
        }
        if trimmed.is_empty() || trimmed.starts_with(['#', ';']) {
            continue;
        }
        if let Some((key, value)) = trimmed.split_once('=') {
            conf.values.push((section.clone(), key.trim().to_ascii_lowercase(), value.trim().to_string()));
        }
    }
    conf
}

/// Whether `text` is a DOSBox configuration rather than rust-dos's: it has
/// one of DOSBox's own sections.
pub fn is_dosbox_conf(text: &str) -> bool {
    text.lines().map(str::trim).any(|line| {
        let line = line.to_ascii_lowercase();
        ["[dosbox]", "[cpu]", "[sdl]", "[render]", "[sblaster]", "[dos]", "[speaker]", "[midi]"].contains(&line.as_str())
    })
}

/// A game whose DOSBox configuration is `texts` (in the order DOSBox reads
/// them), called `name`. Paths in them are relative to the directory DOSBox
/// runs in, the first of `bases` where they are (the files may have moved
/// since they were set up).
pub fn import(texts: &[&str], bases: &[PathBuf], name: &str, home: Option<&Path>) -> Imported {
    import_in(texts, bases, name, home, None)
}

/// The operating system the DOSBox configuration `text` asks for, in
/// rust-dos's own section (`[rust-dos] os=`).
pub fn conf_os(text: &str) -> Option<String> {
    parse(text).values.into_iter().rfind(|(s, k, _)| s == "rust-dos" && k == "os").map(|(_, _, v)| v)
}

/// `import`, with `c_root` as C: if the configuration mounts no C: of its
/// own or moves it with REMOUNT, as a game's .dosz, zip or folder has it
/// as C: before its commands: they start on it rather than on Z:, and may
/// move it (REMOUNT C D) and mount another C: in its place. The drives of
/// its `automount` folder come with it (`arrange`).
pub fn import_in(texts: &[&str], bases: &[PathBuf], name: &str, home: Option<&Path>, c_root: Option<&Path>) -> Imported {
    // rust-dos's own section, which DOSBox leaves alone: the operating
    // system to start the game in, once the drives are known.
    let os = texts.iter().flat_map(|t| parse(t).values).rfind(|(s, k, _)| s == "rust-dos" && k == "os").map(|(_, _, v)| v);
    let scan = c_root.map(crate::automount::scan).unwrap_or_default();
    let mut imported = import_from(texts, bases, name, home, None);
    let remounts = || {
        texts.iter().flat_map(|t| parse(t).autoexec).any(|line| {
            let verb = line.trim_start_matches('@').split_whitespace().next().unwrap_or("").to_ascii_lowercase();
            verb == "remount"
        })
    };
    let mut imported = match c_root {
        Some(root) if !imported.drives.iter().any(|d| d.drive == crate::disk::DRIVE_C) || remounts() => {
            let mut imported = import_from(texts, bases, name, home, Some(root));
            arrange(&mut imported, Some(root), &scan, os.as_deref());
            // The package's C:, or its folder's.
            let package_c = |d: &crate::mount::MountSpec| d.path == root || scan.mount(crate::disk::DRIVE_C).is_some_and(|m| m.paths[0] == d.path);
            if imported.drives.iter().any(|d| d.drive == crate::disk::DRIVE_C && package_c(d)) {
                imported.autoexec.insert(0, "C:".to_string());
            }
            imported
        }
        _ => {
            arrange(&mut imported, c_root, &scan, os.as_deref());
            imported
        }
    };
    // A Windows of files (3.1, say) set up in DOSBox on its S3 card has
    // the S3's driver, as one installed on a hard disk has: the system
    // the game asks for, or a Windows on one of its drives (a folder or a
    // package's archive) whose display driver is the S3's, as eXo's
    // Windows 3.x games each have one. Without the card the driver asks
    // the BIOS for S3 modes it hasn't got, and Windows ends at once. A
    // disk the package boots (`boot_os`) runs in place of the
    // configuration's commands: the Windows on its drives doesn't start
    // then, and the booted system keeps the card it has.
    let machine = imported
        .settings
        .iter()
        .find(|(_, k, _)| *k == "machine")
        .map(|(_, _, v)| v.as_str());
    let booted = os
        .as_deref()
        .and_then(|os| os_system(&scan, os))
        .is_some_and(|system| !scan.holds_files(&system));
    if wants_s3(texts)
        && matches!(machine, None | Some("svga"))
        && (os
            .as_deref()
            .is_some_and(|os| on_system_of_files(&imported, &scan, os))
            || (!booted && imported.drives.iter().any(|d| has_s3_windows(&d.path))))
    {
        imported.set("emulator", "machine", "svga_s3");
    }
    own_settings(&mut imported, texts);
    imported
}

/// The sections of a profile's settings (`Imported::settings_text`), where
/// a key in `[rust-dos]` is looked for.
const PROFILE_SECTIONS: [&str; 7] = [
    "emulator", "sound", "mixer", "joystick", "network", "serial", "printer",
];

/// rust-dos's own settings in `texts`, over everything the import made of
/// DOSBox's: those in its own sections, which DOSBox has none of
/// (`[emulator]`, `[sound]`, `[network]`), and any of a profile's in
/// `[rust-dos]`. They are taken as rust-dos reads them, so a game set up in
/// DOSBox can have a card or a setting DOSBox has no word for.
fn own_settings(imported: &mut Imported, texts: &[&str]) {
    for (section, key, value) in texts.iter().flat_map(|t| parse(t).values) {
        let sections: &[&str] = match section.as_str() {
            "rust-dos" if key == "os" => continue,
            "rust-dos" => &PROFILE_SECTIONS,
            "emulator" => &["emulator"],
            "sound" => &["sound"],
            "network" => &["network"],
            _ => continue,
        };
        let mut errors = None;
        let found = sections.iter().find(|s| {
            let text = format!("[{}]\n{}={}\n", s, key, value);
            // The line's own errors, not those between it and the defaults.
            let config = crate::config::parse(&text, Path::new("/"), None);
            let mut line = config
                .warnings
                .iter()
                .filter_map(|w| w.strip_prefix("line 2: "));
            match line.next() {
                Some(e) if e.starts_with("unknown setting") => false,
                // The folder can be there when the profile is used.
                Some(_) if crate::frontend_dirs::holds(&value) => true,
                Some(e) => {
                    errors = Some(e.to_string());
                    false
                }
                None => true,
            }
        });
        match (found, errors) {
            (Some(found), _) => imported.set(found, &key, value),
            (None, Some(error)) => imported.warnings.push(format!(
                "[{}] {}={} isn't used: {}",
                section, key, value, error
            )),
            (None, None) => imported
                .warnings
                .push(format!("[{}] {} isn't a setting of a game's", section, key)),
        }
    }
}

/// Whether DOSBox's machine in `texts` is its S3, as it is when they
/// name none.
fn wants_s3(texts: &[&str]) -> bool {
    let machine = texts
        .iter()
        .flat_map(|t| parse(t).values)
        .rfind(|(s, k, _)| s == "dosbox" && k == "machine")
        .map(|(_, _, v)| v);
    machine
        .and_then(|v| v.split_whitespace().next().map(str::to_ascii_lowercase))
        .as_deref()
        .is_none_or(dosbox_s3)
}

/// Whether the drive `root`, a folder or a package's archive, holds a
/// Windows whose display driver (`display.drv` in the `[boot]` section of
/// `WINDOWS\SYSTEM.INI`, read as Windows reads it) is one of the S3's,
/// named `S3*.DRV`: Windows 3.1's `S3.DRV`, and S3's own `S3TRIO.DRV` and
/// `S3VSND.DRV`.
fn has_s3_windows(root: &Path) -> bool {
    let ini = if crate::hostfs::is_dir(root) {
        crate::hostfs::read(host_path(root, "WINDOWS\\SYSTEM.INI")).ok()
    } else if crate::archive::is_archive_name(root) {
        crate::archive::read_member(&root.join("WINDOWS").join("SYSTEM.INI"))
            .and_then(Result::ok)
    } else {
        None
    };
    let Some(ini) = ini else {
        return false;
    };
    crate::win32::kernel32::profile_text_value(&ini, b"boot", b"display.drv")
        .is_some_and(|driver| driver.to_ascii_uppercase().starts_with(b"S3"))
}

/// The system `os` names: the package's own, or one of the OS images
/// folder's, as `boot_os` takes it.
pub(crate) fn os_system(scan: &crate::automount::Scan, os: &str) -> Option<PathBuf> {
    scan.system(os).or_else(|| crate::os_images::find(os))
}

/// Whether the system `os` is files on C: (`boot_os`) rather than a
/// disk booted.
fn on_system_of_files(imported: &Imported, scan: &crate::automount::Scan, os: &str) -> bool {
    let Some(system) = os_system(scan, os) else {
        return false;
    };
    scan.holds_files(&system)
        && imported
            .drives
            .iter()
            .any(|d| d.drive == crate::disk::DRIVE_C && d.path == system)
}

/// A game package's `automount` folder (`scan`, of the package at `root`)
/// and the system `os` it runs in (`boot_os`), around the drives and
/// commands of its configuration (`imported`). The folder's drives go
/// first, but not where the configuration mounts its own; with a C:
/// there, the package itself isn't one.
pub fn arrange(imported: &mut Imported, root: Option<&Path>, scan: &crate::automount::Scan, os: Option<&str>) {
    use crate::disk::{DRIVE_C, drive_letter};
    imported.warnings.extend(scan.warnings.iter().cloned());
    if scan.mount(DRIVE_C).is_some()
        && let Some(i) = root.and_then(|root| imported.drives.iter().position(|d| d.drive == DRIVE_C && d.path == root))
    {
        imported.drives.remove(i);
    }
    let mut ahead = Vec::new();
    for mount in &scan.mounts {
        match imported.drives.iter().any(|d| d.drive == mount.drive) {
            true => imported.warnings.push(format!(
                "{} is left out: the configuration mounts {}: itself",
                shown(&mount.paths[0]),
                drive_letter(mount.drive)
            )),
            false => ahead.push(mount.spec()),
        }
    }
    imported.drives.splice(0..0, ahead);
    if let Some(os) = os {
        boot_os(imported, os, root, scan);
    }
}

/// A path in a package's `automount` folder as the warnings show it.
fn shown(path: &Path) -> String {
    let name = path.file_name().map_or_else(String::new, |n| n.to_string_lossy().into_owned());
    format!("{}/{}", crate::automount::FOLDER, name)
}

/// Whether the image at `child` is a differencing VHD image of the
/// changes to the image at `system`: a game's install in the system, as
/// its package's `automount/c.vhd`.
fn changes_to(child: &Path, system: &Path) -> Result<(), String> {
    let _opening = crate::beside::Opening::as_around();
    let (file, _, _layer) = crate::diskimage::open_file_read_only(child)?;
    let Some((_, Some(parent))) = crate::vhd::ids(&file) else {
        return Err("it isn't a differencing VHD image, the changes to the system's".to_string());
    };
    let (file, _, _layer) = crate::diskimage::open_file_read_only(system)?;
    match crate::vhd::ids(&file) {
        Some((id, _)) if id == parent => Ok(()),
        _ => Err(format!("it holds the changes to another disk than {}", system.display())),
    }
}

fn import_from(texts: &[&str], bases: &[PathBuf], name: &str, home: Option<&Path>, c_root: Option<&Path>) -> Imported {
    let mut imported = Imported { name: name.to_string(), ..Default::default() };
    let mut on_z = c_root.is_none();
    let mut roots: Vec<(u8, PathBuf)> = Vec::new();
    if let Some(root) = c_root {
        imported.drives.push(crate::mount::MountSpec { drive: crate::disk::DRIVE_C, path: root.to_path_buf(), opts: Default::default() });
        roots.push((crate::disk::DRIVE_C, root.to_path_buf()));
    }
    let confs: Vec<Conf> = texts.iter().map(|t| parse(t)).collect();
    let mut gus_set = false;
    // Whether a file has DOSBox Staging's `[voodoo] voodoo`, which no
    // other DOSBox has.
    let mut staging_voodoo = false;
    // DOSBox Staging's cycles, which the old `cycles` overrides, and the
    // palette of a monochrome machine.
    let (mut legacy_cycles, mut cpu_cycles, mut cpu_cycles_protected, mut palette) = (false, None, None, None);
    // The MT-32's ROM directory, as the file names it: (section, key,
    // value).
    let mut romdir: Option<(&str, &str, &str)> = None;
    for conf in &confs {
        for (section, key, value) in &conf.values {
            gus_set |= section == "gus" && key == "gus";
            staging_voodoo |= section == "voodoo" && key == "voodoo";
            if is_mt32_romdir(section, key) {
                romdir = Some((section, key, value));
            }
            match (section.as_str(), key.as_str()) {
                ("cpu", "cycles") => legacy_cycles |= !value.is_empty(),
                ("cpu", "cpu_cycles") => cpu_cycles = Some(value.to_ascii_lowercase()),
                ("cpu", "cpu_cycles_protected") => cpu_cycles_protected = Some(value.to_ascii_lowercase()),
                ("render", "monochrome_palette") => palette = Some(value.to_ascii_lowercase()),
                _ => {}
            }
            setting(&mut imported, section, key, value);
        }
    }
    // DOSBox has no Ultrasound unless asked for one.
    if !gus_set {
        imported.set("sound", "gus", "false");
    }
    if !legacy_cycles && let Some(real) = cpu_cycles {
        let protected = cpu_cycles_protected.unwrap_or_else(|| "60000".to_string());
        let fixed = |n: &str| n.parse::<u32>().ok().map(|n| n.clamp(100, 2_000_000));
        // A real-mode speed and a faster one for protected mode is what
        // rust-dos's `auto N` does, and DOSBox Staging's `max` is our
        // `auto`, as DOSBox's `cycles=max` is (`setting`).
        let speed = match (real.as_str(), protected.as_str()) {
            ("max", _) => Some("auto".to_string()),
            (n, "auto") => fixed(n).map(|n| n.to_string()),
            (n, _) => fixed(n).map(|n| format!("auto {}", n)),
        };
        match speed {
            Some(speed) => imported.set("emulator", "cycles", speed),
            None => imported.warnings.push(format!("[cpu] cpu_cycles={} isn't imported", real)),
        }
    }
    let machine = imported.settings.iter().find(|(_, k, _)| *k == "machine").map(|(_, _, v)| v.clone());
    // DOSBox Staging puts its 3dfx card in only on an SVGA machine, its
    // default one, and gives it 4 MB unless `voodoo_memsize` says 12,
    // where rust-dos's card has 12.
    let card_on = imported.settings.iter().any(|(_, k, v)| *k == "voodoo" && v == "true");
    if staging_voodoo && card_on {
        if machine.as_deref().is_some_and(|m| !m.starts_with("svga")) {
            imported.settings.retain(|(_, k, _)| *k != "voodoo");
            imported.warnings.push(
                "[voodoo] voodoo=true isn't imported: DOSBox Staging has its 3dfx card only on an \
                 SVGA machine"
                    .to_string(),
            );
        } else if !imported.settings.iter().any(|(_, k, _)| *k == "voodoo_memory") {
            imported.set("emulator", "voodoo_memory", "4");
        }
    }
    let mono = imported.settings.iter().any(|(_, k, _)| *k == "monochrome");
    if let Some(palette) = palette
        && (mono || machine.as_deref() == Some("hercules"))
    {
        match palette.as_str() {
            "white" | "paperwhite" => imported.set("emulator", "monochrome", "white"),
            "amber" | "green" => imported.set("emulator", "monochrome", palette),
            _ => {}
        }
    }
    // A SoundFont of the game's, found where its other files are.
    if let Some(i) = imported.settings.iter().position(|(_, k, _)| *k == "soundfont") {
        let notes = RefCell::new(Vec::new());
        let font = resolve(bases, &imported.settings[i].2, &notes);
        for note in notes.into_inner() {
            imported.warnings.push(format!("[fluidsynth] soundfont: {}", note));
        }
        if crate::hostfs::is_file(&font) {
            imported.settings[i].2 = font.display().to_string();
        } else {
            let (_, _, name) = imported.settings.remove(i);
            imported.warnings.push(format!("[fluidsynth] soundfont={} isn't there; rust-dos's own is used", name));
        }
    }
    // The MT-32's ROMs, from the directory the file names. DOSBox
    // Staging's empty `romdir` is its own `mt32-roms` folder, which
    // rust-dos looks in without `mt32roms` too. DOSBox-X's and DOSBox
    // ECE's empty `mt32.romdir` is the folder DOSBox runs in, where they
    // load the ROMs by munt's names (`munt_named_roms`). A `[sound]
    // mt32roms` in the same files goes over it (`own_settings`).
    if let Some((section, key, value)) = romdir {
        let raw = value.trim().trim_matches('"');
        if raw.is_empty() {
            if key != "romdir" && let Some(dir) = munt_named_roms(bases) {
                imported.set("sound", "mt32roms", dir.display().to_string());
            }
        } else {
            // `~` is the home folder only on its own or before a slash, as
            // `expand_host_path` takes it; `~roms` is a folder's name.
            let in_home = raw == "~" || raw.starts_with("~/") || raw.starts_with("~\\");
            let dir = match home {
                Some(home) if in_home => {
                    crate::mount::expand_host_path(raw, Path::new(""), Some(home))
                }
                _ => {
                    let notes = RefCell::new(Vec::new());
                    let dir = resolve(bases, raw, &notes);
                    for note in notes.into_inner() {
                        imported.warnings.push(format!("[{}] {}: {}", section, key, note));
                    }
                    dir
                }
            };
            if crate::hostfs::is_dir(&dir) {
                imported.set("sound", "mt32roms", dir.display().to_string());
            } else {
                imported.warnings.push(format!(
                    "[{}] {}={} isn't a folder there; rust-dos looks for the MT-32's ROMs where it \
                     does without mt32roms",
                    section, key, value
                ));
            }
        }
    }
    // DOSBox starts on Z:, where GOG's lines "cd .." (and the like) go
    // nowhere; here they would be C:'s.
    for line in confs.iter().flat_map(|c| &c.autoexec) {
        let command = line.trim_start_matches('@').trim();
        let verb = command.split_whitespace().next().unwrap_or("").to_ascii_lowercase();
        if parse_drive_letter(&verb).is_some() && verb.ends_with(':') {
            on_z = verb == "z:";
        } else if on_z && (verb == "cd" || verb == "chdir" || verb.starts_with("cd.") || verb.starts_with("cd\\")) {
            continue;
        }
        autoexec_line(&mut imported, line, bases, home, &mut roots);
    }
    // A Windows installed in DOSBox on its S3 card (DOSBox's default
    // machine, or one of DOSBox-X's S3 chips) has the S3's driver and
    // falls back to safe mode without the card. A configuration that boots
    // a hard disk keeps the S3, which DOS games get as svga. A machine
    // its commands set (CONFIG -SET) stays.
    let s3 = wants_s3(texts);
    let machine = imported.settings.iter().find(|(_, k, _)| *k == "machine").map(|(_, _, v)| v.as_str());
    if s3 && matches!(machine, None | Some("svga")) && imported.autoexec.iter().any(|line| boots_hard_disk(line)) {
        imported.set("emulator", "machine", "svga_s3");
    }
    imported.drop_invalid();
    imported
}

/// Whether `key` in `section` is the directory of the MT-32's ROMs:
/// DOSBox Staging's `[mt32] romdir`, DOSBox-X's and DOSBox ECE's
/// `[midi] mt32.romdir`, and the same name with `-` or `_` for the dot,
/// in either section.
fn is_mt32_romdir(section: &str, key: &str) -> bool {
    let named = matches!(key, "mt32.romdir" | "mt32-romdir" | "mt32_romdir");
    match section {
        "mt32" => key == "romdir" || named,
        "midi" => named,
        _ => false,
    }
}

/// The folder DOSBox runs in (the first of `bases` that is there), if it
/// holds a control ROM and a PCM ROM of one model under the names that
/// munt's DOSBox patch, in DOSBox-X and DOSBox ECE, loads them by when
/// `mt32.romdir` is empty: `CM32L_CONTROL.ROM` and `CM32L_PCM.ROM`, or
/// `MT32_CONTROL.ROM` and `MT32_PCM.ROM`. Both have to be there, since
/// `mt32roms` keeps rust-dos from looking anywhere else.
fn munt_named_roms(bases: &[PathBuf]) -> Option<PathBuf> {
    let dir = bases.iter().find(|base| crate::hostfs::is_dir(base))?;
    let has = |name: String| crate::hostfs::is_file(host_path(dir, &name));
    ["CM32L", "MT32"]
        .iter()
        .any(|model| has(format!("{model}_CONTROL.ROM")) && has(format!("{model}_PCM.ROM")))
        .then(|| dir.clone())
}

/// Whether DOSBox's `machine` is its S3: `svga_s3`, the VESA variants of
/// it (`vesa_nolfb`, `vesa_oldvbe`), or one of DOSBox-X's other S3 chips
/// that rust-dos has no card of its own for.
fn dosbox_s3(machine: &str) -> bool {
    use crate::video::adapter::Adapter;
    match Adapter::parse(machine) {
        Some(adapter) => adapter == Adapter::S3 || matches!(machine, "vesa_nolfb" | "vesa_oldvbe"),
        None => machine.starts_with("svga_s3"),
    }
}

/// A command's name as DOS runs it: without a path, drive or `.COM`, in
/// lower case.
fn command_verb(token: &str) -> String {
    let verb = token.to_ascii_lowercase();
    verb.rsplit(['\\', ':']).next().unwrap_or(&verb).trim_end_matches(".com").to_string()
}

/// Whether an imported BOOT line starts a system from a hard disk: `-l`
/// with C:, D: or the hard disk units 2 and 3.
fn boots_hard_disk(line: &str) -> bool {
    let mut tokens = line.split_whitespace();
    let is_boot = tokens.next().is_some_and(|verb| command_verb(verb) == "boot");
    let args: Vec<&str> = tokens.collect();
    is_boot
        && args.windows(2).any(|pair| {
            pair[0].eq_ignore_ascii_case("-l") && matches!(pair[1].trim_end_matches(':').to_ascii_lowercase().as_str(), "c" | "d" | "2" | "3")
        })
}

/// The game in the operating system `name`, its package's own
/// (`automount::Scan::system`) or one of the OS images folder's
/// (`os_images`), as the Boot OS core option has it: the system's image
/// as the first hard disk, booted, with the changes to it the package's
/// `automount/c.vhd` holds, if there is one. The package (at `root`) is
/// D: (a disk of the booted system), or the second hard disk when it is
/// an archive of a hard disk image, unless the commands moved it; a hard
/// disk image of its automount folder is the second hard disk first. The
/// commands before the boot would run in no system: the image's drives
/// stay, the rest goes.
///
/// A system of files (an archive or folder) isn't booted: it is C:, the
/// game is on D: (or the first letter free after it), and the commands
/// run there.
fn boot_os(imported: &mut Imported, name: &str, root: Option<&Path>, scan: &crate::automount::Scan) {
    use crate::automount::Kind;
    use crate::disk::{DRIVE_C, DRIVE_Z, drive_letter, numbered_drive};
    let os = match (scan.system(name), crate::os_images::find(name)) {
        (Some(own), Some(other)) => {
            imported.warnings.push(format!("[rust-dos] os={}: the package's own is used, not {}", name, other.display()));
            own
        }
        (Some(os), None) | (None, Some(os)) => os,
        (None, None) => {
            imported.warnings.push(format!("[rust-dos] os={}: there is no OS image called that", name));
            return;
        }
    };
    let taken = |imported: &Imported, drive: u8| imported.drives.iter().any(|d| d.drive == drive);
    let free_letter = |imported: &Imported| (DRIVE_C + 1..DRIVE_Z).find(|&d| !taken(imported, d));
    let game = |imported: &Imported| root.and_then(|root| imported.drives.iter().position(|d| d.drive == DRIVE_C && d.path == root));
    // A drive of the automount folder, where it is still.
    let from_folder = |imported: &Imported, drive: u8| {
        let mount = scan.mount(drive)?;
        imported.drives.iter().position(|d| d.drive == drive && d.path == mount.paths[0])
    };
    if scan.holds_files(&os) {
        if let Some(i) = from_folder(imported, DRIVE_C) {
            let c = imported.drives.remove(i);
            imported.warnings.push(format!("{} is left out: the system {} is C:", shown(&c.path), name));
        }
        if let Some(game) = game(imported)
            && let Some(letter) = free_letter(imported)
        {
            imported.drives[game].drive = letter;
            imported.autoexec.insert(0, format!("{}:", drive_letter(letter)));
        }
        if taken(imported, DRIVE_C) {
            imported.warnings.push(format!("[rust-dos] os={}: C: is taken by the configuration's own drive", name));
            return;
        }
        imported.drives.push(crate::mount::MountSpec { drive: DRIVE_C, path: os, opts: Default::default() });
        return;
    }
    // The disk booted: the system's, or the package's changes to it.
    let mut disk = os.clone();
    if let Some(i) = from_folder(imported, DRIVE_C) {
        let child = imported.drives.remove(i).path;
        match changes_to(&child, &os) {
            Ok(()) => disk = child,
            Err(e) => imported.warnings.push(format!("{} is left out: {}", shown(&child), e)),
        }
    }
    let second = numbered_drive(3);
    imported.drives.retain(|d| d.drive != numbered_drive(2));
    // The folder's hard disk images: the first the second hard disk, the
    // others nothing the booted system has.
    for mount in scan.mounts.iter().filter(|m| m.kind == Kind::HardDisk && m.drive != DRIVE_C) {
        let Some(i) = from_folder(imported, mount.drive) else { continue };
        match taken(imported, second) {
            false => imported.drives[i].drive = second,
            true => {
                let left = imported.drives.remove(i);
                imported.warnings.push(format!("{} is left out: the booted system has two hard disks", shown(&left.path)));
            }
        }
    }
    if let (Some(game), Some(root)) = (game(imported), root) {
        if crate::disk::archive_hard_disk(root).is_some() && !taken(imported, second) {
            imported.drives[game].drive = second;
        } else if let Some(letter) = free_letter(imported) {
            imported.drives[game].drive = letter;
        }
    }
    imported.drives.push(crate::mount::MountSpec { drive: numbered_drive(2), path: disk, opts: Default::default() });
    // The S3 was kept for the configuration's own disk, which isn't booted.
    let kept_s3 = imported.settings.iter().any(|(_, k, v)| *k == "machine" && v == "svga_s3");
    if kept_s3 && imported.autoexec.iter().any(|line| boots_hard_disk(line)) {
        imported.set("emulator", "machine", "svga");
    }
    let dropped: Vec<String> = imported.autoexec.drain(..).filter(|l| !l.trim_start_matches('@').to_ascii_lowercase().starts_with("boot")).collect();
    if !dropped.is_empty() {
        imported.warnings.push(format!("[rust-dos] os={}: these commands don't run in it: {}", name, dropped.join("; ")));
    }
    imported.autoexec.push("BOOT -l C".to_string());
}

/// One of DOSBox's settings, as rust-dos's.
fn setting(imported: &mut Imported, section: &str, key: &str, value: &str) {
    let lower = value.to_ascii_lowercase();
    let first = lower.split_whitespace().next().unwrap_or("");
    let bool_value = || match first {
        "true" | "on" | "1" | "yes" => Some("true"),
        "false" | "off" | "0" | "no" => Some("false"),
        _ => None,
    };
    let unknown = |imported: &mut Imported| {
        imported.warnings.push(format!("[{}] {}={} isn't imported", section, key, value));
    };
    // A port, in hex with or without 0x.
    let port = || first.trim_start_matches("0x").to_ascii_uppercase();
    match (section, key) {
        ("cpu", "cycles") => {
            let words: Vec<&str> = lower.split_whitespace().collect();
            let cycles = |n: &str| n.parse::<u32>().ok().map(|n| n.clamp(100, 2_000_000));
            // `auto` may be followed by the real-mode speed, and like
            // `max`, by a share of the host (90%) and a limit, which
            // aren't imported. eXoDOS sets DOSBox's `max`, as many cycles
            // as the host can run, for many games. Our `auto` finds the
            // speed a game needs from its frames, and our `max` runs code
            // in either mode as fast as the host can, often several times
            // a 486's speed, too fast for games that time their loop by
            // the timer. A batch file's CONFIG -SET takes this path too.
            let speed = match words.as_slice() {
                ["fixed", n, ..] | [n] if cycles(n).is_some() => cycles(n).map(|n| n.to_string()),
                ["auto", n, ..] if cycles(n).is_some() => cycles(n).map(|n| format!("auto {}", n)),
                ["auto", ..] => Some("auto".to_string()),
                ["max", ..] => Some("auto".to_string()),
                // DOSBox Staging leaves it empty for its cpu_cycles.
                [] => return,
                _ => None,
            };
            match speed {
                Some(speed) => imported.set("emulator", "cycles", speed),
                None => unknown(imported),
            }
        }
        // DOSBox Staging's ReelMagic card, which it can have without the
        // driver, and the `enabled` of the DOSBox built for the card.
        ("reelmagic", "reelmagic") if first == "cardonly" => {
            imported.set("emulator", "reelmagic", "true");
        }
        ("reelmagic", "reelmagic" | "enabled") => match bool_value() {
            Some(on) => imported.set("emulator", "reelmagic", on),
            None => unknown(imported),
        },
        ("cpu", "core") => match first {
            "auto" | "dynamic" => imported.set("emulator", "core", first),
            "normal" | "simple" | "full" => imported.set("emulator", "core", "normal"),
            _ => unknown(imported),
        },
        ("cpu", "cputype") => match first {
            f if f.starts_with("386") => imported.set("emulator", "cpu", "386"),
            f if f.starts_with("486") || f == "auto" => imported.set("emulator", "cpu", "486"),
            f if f.starts_with("pentium_mmx") => imported.set("emulator", "cpu", "pentium_mmx"),
            // The Pentium III, and DOSBox-X's experimental type, which
            // reports one.
            f if f.starts_with("pentium_iii") || f == "experimental" => imported.set("emulator", "cpu", "pentium_iii"),
            f if f.starts_with("pentium_ii") => imported.set("emulator", "cpu", "pentium_ii"),
            f if f.starts_with("ppro") => imported.set("emulator", "cpu", "pentium_pro"),
            f if f.starts_with("pentium") => imported.set("emulator", "cpu", "pentium"),
            _ => unknown(imported),
        },
        // DOSBox's default, svga_s3, is what DOS games get from it: the
        // plain Super VGA, not the S3 whose registers Windows' drivers use.
        ("dosbox", "machine") => match crate::video::adapter::Adapter::parse(first) {
            Some(crate::video::adapter::Adapter::S3) => imported.set("emulator", "machine", "svga"),
            Some(adapter) => imported.set("emulator", "machine", adapter.name()),
            // DOSBox-X's other S3 chips and the like, as svga_s3.
            None if first.starts_with("svga_") || first.starts_with("vesa_") => imported.set("emulator", "machine", "svga"),
            None => match first {
                "cga_mono" => {
                    imported.set("emulator", "machine", "cga");
                    imported.set("emulator", "monochrome", "white");
                }
                "cga_composite" | "cga_composite2" | "pcjr_composite" => {
                    imported.set("emulator", "machine", &first[..first.find('_').unwrap_or(first.len())]);
                    imported.set("emulator", "composite", "on");
                }
                "cga_rgb" => imported.set("emulator", "machine", "cga"),
                "mda" => imported.set("emulator", "machine", "hercules"),
                "mcga" => imported.set("emulator", "machine", "vga"),
                "jega" => imported.set("emulator", "machine", "ega"),
                _ => unknown(imported),
            },
        },
        // DOSBox Staging's composite output of a CGA or PCjr.
        ("composite", "composite") => match first {
            "auto" | "on" | "off" => imported.set("emulator", "composite", first),
            _ => unknown(imported),
        },
        ("composite", "era") => match first {
            "old" | "new" => imported.set("emulator", "composite_era", first),
            "auto" => {}
            _ => unknown(imported),
        },
        // The video memory in megabytes, -1 for DOSBox's choice: less than
        // 4 MB is less than any of this Super VGA's.
        ("dosbox" | "video", "vmemsize") => match first.parse::<i32>() {
            Ok(mb @ (8 | 16 | 32 | 64)) => imported.set("emulator", "vesa_memory", mb.to_string()),
            Ok(_) => {}
            Err(_) if first == "auto" => {}
            Err(_) => unknown(imported),
        },
        ("dosbox", "memsize") => match first.parse::<usize>() {
            Ok(mb) => imported.set("emulator", "memsize", mb.clamp(crate::config::MIN_MEMSIZE, crate::config::MAX_MEMSIZE).to_string()),
            Err(_) => unknown(imported),
        },
        ("dos", "ems") => match first {
            "true" | "emsboard" | "emm386" => imported.set("emulator", "ems", "true"),
            "false" => imported.set("emulator", "ems", "false"),
            _ => unknown(imported),
        },
        ("dos", "ver") => match crate::config::DosVersion::parse(first) {
            Some(version) => imported.set("emulator", "dos_version", version.name()),
            None if first.is_empty() => {}
            None => unknown(imported),
        },
        // DOSBox-X's switch for its ANSI.SYS emulation.
        ("dos", "ansi.sys") => match bool_value() {
            Some(b) => imported.set("emulator", "ansi_sys", b),
            None => unknown(imported),
        },
        ("dos", "umb") => match bool_value() {
            Some(b) => imported.set("emulator", "umb", b),
            None => unknown(imported),
        },
        ("dos", "keyboardlayout") => match LayoutSetting::parse(first) {
            Some(layout) => imported.set("emulator", "keyboard_layout", layout.name()),
            None if matches!(first, "auto" | "none" | "") => {}
            None => unknown(imported),
        },
        // DOSBox Staging's: auto, on, square-pixels or stretch.
        ("render", "aspect") => match (bool_value(), first) {
            (Some("true"), _) => imported.set("emulator", "aspect", "4:3"),
            (Some("false"), _) => imported.set("emulator", "aspect", "none"),
            (None, "auto") => imported.set("emulator", "aspect", "4:3"),
            (None, "square-pixels" | "stretch") => imported.set("emulator", "aspect", "none"),
            _ => unknown(imported),
        },
        ("sblaster", "sbtype") => match first {
            // The SB 1.0 has the CMS chips fitted, which DOSBox Staging's
            // `cms=auto` gives it; rust-dos's SB 2.0 has them with `cms`,
            // unless the file turned them off.
            "sb1" => {
                imported.set("sound", "sbtype", "sb2");
                if !imported.settings.iter().any(|(s, k, _)| s == "sound" && k == "cms") {
                    imported.set("sound", "cms", "true");
                }
            }
            "sb2" => imported.set("sound", "sbtype", "sb2"),
            // The Game Blaster (Creative Music System).
            "gb" => imported.set("sound", "sbtype", "gb"),
            "sbpro1" => imported.set("sound", "sbtype", "sbpro1"),
            // DOSBox Staging's ESS AudioDrive, a Sound Blaster Pro to games.
            "sbpro2" | "ess" => imported.set("sound", "sbtype", "sbpro2"),
            "sb16" => imported.set("sound", "sbtype", "sb16"),
            "sb16vibra" => imported.set("sound", "sbtype", "sb16vibra"),
            "none" => imported.set("sound", "sbtype", "none"),
            _ => unknown(imported),
        },
        ("sblaster", "sbbase") => imported.set("sound", "sbbase", port()),
        ("sblaster", "irq") => imported.set("sound", "irq", first),
        ("sblaster", "dma") => imported.set("sound", "dma", first),
        // An SB16's 16-bit sound on its 8-bit channel, as DOSBox has it
        // with an hdma below 4, isn't; the card's own channel serves.
        ("sblaster", "hdma") if first.parse::<u8>().is_ok_and(|d| d < 4) => {}
        ("sblaster", "hdma") => imported.set("sound", "hdma", first),
        // The CMS chips on an SB 1.x or 2.0 (DOSBox Staging's and
        // DOSBox-X's `cms`; `auto` follows the card, as `sbtype` has it).
        ("sblaster", "cms") => match (bool_value(), first) {
            (Some(b), _) => imported.set("sound", "cms", b),
            (None, "auto") => {}
            _ => unknown(imported),
        },
        ("sblaster", "oplmode") => match first {
            "opl2" => imported.set("sound", "opl", "opl2"),
            // DOSBox 0.74's CMS chips without an OPL, which DOSBox Staging
            // reads as `cms=on`. rust-dos always has its FM chip at 388h,
            // so the SB 2.0 keeps its OPL2 and has the chips beside it.
            "cms" => {
                imported.set("sound", "opl", "opl2");
                imported.set("sound", "cms", "true");
            }
            "dualopl2" => imported.set("sound", "opl", "dualopl2"),
            "opl3" | "esfm" => imported.set("sound", "opl", "opl3"),
            // DOSBox's AdLib Gold: its OPL3 and control chip at 388h.
            "opl3gold" => {
                imported.set("sound", "opl", "opl3");
                imported.set("sound", "adlibgold", "true");
            }
            "auto" => {}
            _ => unknown(imported),
        },
        ("gus", "gus") => match bool_value() {
            Some(b) => imported.set("sound", "gus", b),
            None => unknown(imported),
        },
        ("gus", "gusbase") => imported.set("sound", "gusbase", port()),
        ("gus", "gusirq") => imported.set("sound", "gusirq", first),
        ("gus", "gusdma") => imported.set("sound", "gusdma", first),
        // DOSBox's own default is no directory of the game's: rust-dos's
        // built-in patches serve.
        ("gus", "ultradir") if !value.trim().eq_ignore_ascii_case("C:\\ULTRASND") => {
            imported.set("sound", "ultradir", value.to_string())
        }
        ("midi", "mpu401") if first == "none" => imported.set("sound", "midisynth", "none"),
        ("midi", "mididevice") => match first {
            "mt32" => imported.set("sound", "midisynth", "mt32"),
            "soundcanvas" => imported.set("sound", "midisynth", "sc55"),
            "fluidsynth" => imported.set("sound", "midisynth", "soundfont"),
            "none" => imported.set("sound", "midisynth", "none"),
            // The host's synthesizer, which a launcher's General MIDI
            // choice sets back (Witchaven's): rust-dos's own.
            "default" | "auto" => imported.set("sound", "midisynth", "auto"),
            _ => {}
        },
        // DOSBox Staging's FluidSynth and Munt: a game's own SoundFont (DOSBox
        // looks for it in its soundfonts folder too, which rust-dos doesn't).
        ("fluidsynth", "soundfont") if !value.trim().is_empty() && !lower.starts_with("default") => {
            let font = value.split_whitespace().next().unwrap_or(value);
            imported.set("sound", "soundfont", font.to_string())
        }
        ("mt32", "model") => match first {
            "cm32l" | "cm32ln" | "cm32l_100" | "cm32l_101" | "cm32l_102" | "cm32ln_100" => imported.set("sound", "mt32model", "cm32l"),
            f if f.starts_with("mt32") => imported.set("sound", "mt32model", "mt32"),
            "auto" => {}
            _ => unknown(imported),
        },
        // DOSBox Staging's names for the Sound Canvas models.
        ("soundcanvas", "soundcanvas_model") => match first {
            "sc55" => imported.set("sound", "sc55model", "mk1"),
            "sc55mk2" | "sc55mk2_100" => imported.set("sound", "sc55model", "mk2"),
            "sc55mk2_101" => imported.set("sound", "sc55model", "mk2-v1.01"),
            "sc55_100" | "sc55_110" | "sc55_120" | "sc55_121" | "sc55_200" => {
                let version = &first["sc55_".len()..];
                imported.set("sound", "sc55model", format!("mk1-v{}.{}", &version[..1], &version[1..]))
            }
            "auto" => {}
            _ => unknown(imported),
        },
        ("speaker", "tandy") => match first {
            "auto" | "on" | "off" => imported.set("sound", "tandy", first),
            "true" => imported.set("sound", "tandy", "on"),
            "false" => imported.set("sound", "tandy", "off"),
            _ => unknown(imported),
        },
        ("speaker", "disney") if bool_value() == Some("true") => imported.set("sound", "lpt_dac", "disney"),
        // DOSBox-X's option for Bao Xiao San Guo Zhi, off by default.
        ("speaker", "pcspeaker clock gate enable at startup") => match bool_value() {
            Some("true") => imported.set("sound", "pit2_gate_at_start", "true"),
            Some(_) => {}
            None => unknown(imported),
        },
        // The 3dfx card: DOSBox Staging's `[voodoo] voodoo`, on or off,
        // and DOSBox-X's and DOSBox ECE's, named by its renderer
        // (`voodoo_card`, or `[pci] voodoo`). One arm reads all of them,
        // since CONFIG -SET voodoo= finds [voodoo] before [pci]. Staging
        // has the card on unless a file turns it off, and DOSBox-X's
        // `auto` is in every file it writes, so a profile gets the card
        // only when the file asks for it in so many words. A file that
        // turns it off sets voodoo=false, which takes back what an
        // earlier file or CONFIG -SET line turned on. Staging's card
        // needs an SVGA machine and has 4 MB unless the file says 12
        // (`import_from`).
        ("voodoo", "voodoo" | "voodoo_card") | ("pci", "voodoo") => match (bool_value(), first) {
            (Some(on), _) => imported.set("emulator", "voodoo", on),
            (None, "none") => imported.set("emulator", "voodoo", "false"),
            (None, "software" | "opengl") => {
                imported.set("emulator", "voodoo", "true");
                imported.set("emulator", "renderer", first);
            }
            (None, "auto") => {}
            _ => unknown(imported),
        },
        ("voodoo", "voodoo_maxmem") | ("pci", "voodoo_maxmem") => match bool_value() {
            Some("true") => imported.set("emulator", "voodoo_memory", "12"),
            Some(_) => imported.set("emulator", "voodoo_memory", "4"),
            None => unknown(imported),
        },
        // DOSBox Staging's card memory in MB, 4 or 12, as rust-dos's.
        ("voodoo", "voodoo_memsize") => match first {
            "4" | "12" => imported.set("emulator", "voodoo_memory", first),
            _ => unknown(imported),
        },
        // Staging's filtering off takes the nearest texel of every
        // texture, as rust-dos's `unfiltered` does; on, its default,
        // filters as the game asks, as rust-dos's `default` does.
        ("voodoo", "voodoo_bilinear_filtering") => match bool_value() {
            Some("true") => imported.set("emulator", "voodoo_texture_sampling", "default"),
            Some(_) => imported.set("emulator", "voodoo_texture_sampling", "unfiltered"),
            None => unknown(imported),
        },
        // DOSBox ECE's: standard (4 MB) or max (12 MB).
        ("pci", "voodoomem") => match first {
            "standard" => imported.set("emulator", "voodoo_memory", "4"),
            "max" => imported.set("emulator", "voodoo_memory", "12"),
            _ => unknown(imported),
        },
        ("ipx", "ipx") => match bool_value() {
            Some(b) => imported.set("network", "ipx", b),
            None => unknown(imported),
        },
        // DOSBox-X's NE2000, and DOSBox Staging's.
        ("ne2000" | "ethernet", "ne2000") => match bool_value() {
            Some(b) => imported.set("network", "ne2000", b),
            None => unknown(imported),
        },
        ("ne2000" | "ethernet", "nicbase") => imported.set("network", "nicbase", port()),
        ("ne2000" | "ethernet", "nicirq") => imported.set("network", "nicirq", first),
        // DOSBox's default address would be every imported game's.
        ("ne2000" | "ethernet", "macaddr") if !first.eq_ignore_ascii_case("ac:de:48:88:99:aa") => {
            imported.set("network", "macaddr", first)
        }
        // DOSBox-X's printer, where it differs from its defaults (on,
        // PNG pages) and rust-dos's (on, PDF documents) alike.
        ("printer", "printer") if bool_value() == Some("false") => imported.set("printer", "output", "none"),
        ("printer", "printoutput") if first == "printer" => imported.set("printer", "output", "printer"),
        ("parallel", "parallel1") => match first {
            "disabled" | "none" => imported.set("printer", "output", "none"),
            "file" => imported.set("printer", "output", "file"),
            _ => {}
        },
        ("joystick", "joysticktype") => match first {
            "auto" | "2axis" | "4axis" | "none" => imported.set("joystick", "joysticktype", first),
            "4axis_2" | "fcs" | "ch" => imported.set("joystick", "joysticktype", "4axis"),
            "hidden" | "disabled" => imported.set("joystick", "joysticktype", "none"),
            _ => unknown(imported),
        },
        _ => {}
    }
}

/// The sections of DOSBox's settings that are imported, in the order
/// DOSBox keeps them (DOSBox Staging's, with DOSBox-X's own sections
/// where DOSBox-X has them), for CONFIG -SET with a setting's name alone:
/// the first section with a setting of that name has it. Each setting
/// `setting` takes is in one of them only, as in DOSBox, apart from
/// DOSBox-X's [pci] Voodoo settings, which it takes as [voodoo]'s.
const SECTIONS: [&str; 20] = [
    "dosbox",
    "render",
    "composite",
    "cpu",
    "voodoo",
    "pci",
    "midi",
    "fluidsynth",
    "mt32",
    "soundcanvas",
    "sblaster",
    "gus",
    "speaker",
    "joystick",
    "parallel",
    "printer",
    "dos",
    "ipx",
    "ne2000",
    "ethernet",
];

/// What `CONFIG -SET` sets, as rust-dos's settings: `args` are the
/// command's arguments, `-set` first, then the setting in one of the
/// forms DOSBox takes, quoted or not: `section key=value`, `key=value`,
/// `section key value` or `key value`. The settings go into
/// `imported.settings`, and the values rust-dos has no equivalent for
/// into its warnings. False if the arguments aren't a CONFIG -SET of a
/// setting the import knows.
fn config_set_into(imported: &mut Imported, args: &[&str]) -> bool {
    let Some((flag, rest)) = args.split_first() else { return false };
    if !flag.eq_ignore_ascii_case("-set") || rest.is_empty() {
        return false;
    }
    let joined = rest.join(" ");
    let (words, value): (Vec<String>, String) = match joined.split_once('=') {
        Some((head, value)) => (
            head.split_whitespace().map(str::to_ascii_lowercase).collect(),
            value.trim().to_string(),
        ),
        // Without '=', the value is what follows the setting's name, which
        // follows the section's, if the first word is one. [gus] and [ipx]
        // have a setting of their own name (`gus true`).
        None => {
            let words: Vec<&str> = joined.split_whitespace().collect();
            let named = |n: usize| {
                let (head, value) = words.split_at(n.min(words.len()));
                (head.iter().map(|w| w.to_ascii_lowercase()).collect(), value.join(" "))
            };
            let first = words.first().map(|w| w.to_ascii_lowercase()).unwrap_or_default();
            if words.len() > 2 && SECTIONS.contains(&first.as_str()) { named(2) } else { named(1) }
        }
    };
    let taken = |imported: &mut Imported, section: &str, key: &str| {
        let (before, warnings) = (imported.settings.clone(), imported.warnings.len());
        setting(imported, section, key, &value);
        imported.settings != before || imported.warnings.len() != warnings
    };
    match words.as_slice() {
        [section, key] => taken(imported, section, key),
        [key] => SECTIONS.iter().any(|section| taken(imported, section, key)),
        _ => false,
    }
}

/// A setting of rust-dos's configuration: (section, key, value).
pub type Entry = (String, String, String);

/// What a `CONFIG` command line sets, with `args` the line after the
/// command's name: rust-dos's settings as (section, key, value), and the
/// values it has no equivalent for. Err, saying why, if it isn't a
/// CONFIG -SET of a setting the import knows.
pub fn config_set(args: &str) -> Result<(Vec<Entry>, Vec<String>), String> {
    let tokens = tokenize(args)?;
    let args: Vec<&str> = tokens.iter().map(String::as_str).collect();
    let mut imported = Imported::default();
    if config_set_into(&mut imported, &args) {
        return Ok((imported.settings, imported.warnings));
    }
    Err(match args.split_first() {
        Some((flag, rest)) if flag.eq_ignore_ascii_case("-set") && !rest.is_empty() => {
            format!("rust-dos has no setting like {}", rest.join(" "))
        }
        _ => "only CONFIG -SET \"section setting=value\" is supported".to_string(),
    })
}

/// A line of `[autoexec]`: MOUNT and IMGMOUNT become the profile's drives,
/// with their host paths made absolute (a game's drives are mounted as it
/// starts and taken back as it ends); KEYB its keyboard layout; EXIT, which
/// would end rust-dos, and DOSBox's own commands go; the rest runs as it
/// is. `roots` are the directories of the drives mounted so far, for
/// images named by their DOS paths.
fn autoexec_line(imported: &mut Imported, line: &str, bases: &[PathBuf], home: Option<&Path>, roots: &mut Vec<(u8, PathBuf)>) {
    // Where DOSBox ran: the first of `bases` there is (GOG's DOSBOX folder
    // only where the game has one).
    let working_dir = bases
        .iter()
        .find(|base| crate::hostfs::exists(base))
        .or(bases.first())
        .map_or(Path::new("."), PathBuf::as_path);
    let command = line.trim_start_matches('@').trim();
    let tokens = tokenize(command).unwrap_or_default();
    let verb = tokens.first().map_or_else(String::new, |t| command_verb(t));
    // Paths found somewhere else than the line says (`resolve`).
    let notes = RefCell::new(Vec::new());
    match verb.as_str() {
        // DOSBox Staging's MOUNT took in IMGMOUNT; both take images, by
        // their host paths or their DOS paths on drives mounted before.
        "mount" | "imgmount" => {
            let locate = |path: &str| Some(image_path(path, bases, roots, &notes));
            let paths = PathContext {
                base: working_dir,
                config_dir: None,
                home,
                locate: &locate,
                guard: None,
            };
            match parse_mount_tokens(&tokens[1..], &paths) {
                Ok(MountCmd::Mount(spec)) => {
                    if !crate::hostfs::is_file(&spec.path) {
                        roots.push((spec.drive, spec.path.clone()));
                    }
                    imported.drives.retain(|d| d.drive != spec.drive);
                    imported.drives.push(spec);
                }
                // The changes go where DOSBox had them.
                Ok(MountCmd::Overlay(drive, dir)) => match imported.drives.iter_mut().find(|d| d.drive == drive) {
                    Some(spec) => spec.opts.overlay = Some(dir),
                    None => imported.warnings.push(format!("[autoexec] {}: no drive to overlay", line)),
                },
                Ok(_) => {}
                Err(e) => imported.warnings.push(format!("[autoexec] {}: {}", line, e)),
            }
        }
        // The drive, and the files on it, under another letter.
        "remount" => {
            let letters: Vec<Option<u8>> = tokens[1..].iter().map(|t| parse_drive_letter(t)).collect();
            // rust-dos's REMOUNT os-name to.
            let os = tokens.get(1).filter(|_| letters.len() == 2 && letters[0].is_none()).and_then(|t| crate::os_images::find(t));
            match letters.as_slice() {
                [None, Some(to)] if let Some(path) = os => {
                    roots.retain(|(d, _)| d != to);
                    imported.drives.retain(|d| d.drive != *to);
                    imported.drives.push(crate::mount::MountSpec { drive: *to, path, opts: Default::default() });
                }
                [Some(from), Some(to)] if from == to => {}
                [Some(from), Some(to)] if imported.drives.iter().any(|d| d.drive == *from) => {
                    imported.drives.retain(|d| d.drive != *to);
                    roots.retain(|(d, _)| d != to);
                    for spec in imported.drives.iter_mut().filter(|d| d.drive == *from) {
                        spec.drive = *to;
                    }
                    for (drive, _) in roots.iter_mut().filter(|(d, _)| d == from) {
                        *drive = *to;
                    }
                }
                [Some(_), Some(_)] => imported.warnings.push(format!("[autoexec] {}: no drive to move", line)),
                _ => imported.warnings.push(format!("[autoexec] {} isn't imported", line)),
            }
        }
        "keyb" => match tokens.get(1).and_then(|t| LayoutSetting::parse(t.split(',').next().unwrap_or(t))) {
            Some(layout) => imported.set("emulator", "keyboard_layout", layout.name()),
            None => imported.warnings.push(format!("[autoexec] {} isn't imported", line)),
        },
        // BOOT runs as it is, with the images it names by their host paths.
        "boot" => {
            let mut line = vec![tokens[0].clone()];
            let mut args = tokens[1..].iter();
            while let Some(arg) = args.next() {
                if arg.starts_with('-') {
                    line.push(arg.clone());
                    if arg.eq_ignore_ascii_case("-l")
                        && let Some(drive) = args.next()
                    {
                        line.push(drive.clone());
                    }
                } else if let Some(drive) = parse_drive_letter(arg) {
                    // DOSBox's BOOT C: boots the drive mounted there.
                    line.extend(["-l".to_string(), crate::disk::drive_key(drive)]);
                } else {
                    let path = image_path(arg, bases, roots, &notes);
                    let path = match crate::os_images::find(arg) {
                        Some(os) if !crate::hostfs::exists(&path) => os,
                        _ => path,
                    };
                    let path = path.display().to_string();
                    line.push(if path.contains(' ') { format!("\"{}\"", path) } else { path });
                }
            }
            imported.autoexec.push(line.join(" "));
        }
        // DOSBox's IPX network is another protocol than rust-dos's LAN.
        "ipxnet" => imported
            .warnings
            .push(format!("[autoexec] {} isn't imported: rust-dos joins a LAN with LAN HOST and LAN JOIN", line)),
        // Programs load from 64 KB on, where LOADFIX would put them: the
        // program it names runs as it is.
        "loadfix" => {
            let mut args = tokens[1..].iter().skip_while(|t| t.starts_with(['-', '/']));
            if let Some(program) = args.next() {
                let rest: Vec<&str> = std::iter::once(program.as_str()).chain(args.map(String::as_str)).collect();
                let at = command.find(rest[0]).unwrap_or(0);
                imported.autoexec.push(command[at..].to_string());
            }
        }
        // CONFIG -SET "section key=value", as the game's setting.
        "config" => {
            let args: Vec<&str> = tokens[1..].iter().map(String::as_str).collect();
            if !config_set_into(imported, &args) {
                imported.warnings.push(format!("[autoexec] {} isn't imported", line));
            }
        }
        // rust-dos's DOS has no CHCP. Code page 437, which DOS starts
        // in, needs none.
        "chcp" => {
            if tokens.get(1).is_some_and(|page| page != "437") {
                imported
                    .warnings
                    .push(format!("[autoexec] {} isn't imported", line));
            }
        }
        "exit" | "rescan" | "serial" | "intro" => {
            if !matches!(verb.as_str(), "exit" | "rescan") {
                imported.warnings.push(format!("[autoexec] {} isn't imported", line));
            }
        }
        _ => imported.autoexec.push(line.to_string()),
    }
    for note in notes.into_inner() {
        imported.warnings.push(format!("[autoexec] {}: {}", line, note));
    }
}

/// A path MOUNT names: a DOS path on a drive the lines before mounted
/// ("C:\GAME\CD.CUE"), or a host path from the working directory.
fn image_path(
    token: &str,
    bases: &[PathBuf],
    roots: &[(u8, PathBuf)],
    notes: &RefCell<Vec<String>>,
) -> PathBuf {
    if let (Some(drive), Some(rest)) = (token.get(..2).and_then(parse_drive_letter), token.get(2..))
        && let Some((_, root)) = roots.iter().rev().find(|(d, _)| *d == drive)
    {
        return host_path(root, rest.trim_start_matches(['\\', '/']));
    }
    resolve(bases, token, notes)
}

/// A path relative to the first of `bases` it is found from, or else to the
/// first of them that is there (GOG's DOSBOX folder only where the game
/// has one).
///
/// A game moved out of its collection keeps its configuration, whose
/// paths start at the collection's root (eXo's
/// `.\eXoIF\Tommy's Manor (1989)\MS-DOS`, with the game now in
/// `Tommy's Manor (1989)\MS-DOS`): when the whole path is found from none
/// of `bases`, its end is, the longest end first, the folders it starts
/// with left out. That guess goes in `notes`, with every whole path that
/// was tried and the end that was found, so the log shows that the
/// configuration's starting point isn't where the game is.
fn resolve(bases: &[PathBuf], rel: &str, notes: &RefCell<Vec<String>>) -> PathBuf {
    let candidates = bases.iter().map(|base| host_path(base, rel));
    if let Some(found) = candidates.clone().find(|p| crate::hostfs::exists(p)) {
        return found;
    }
    if let Some((found, end)) = moved(bases, rel) {
        let tried: Vec<String> = candidates.clone().map(|p| p.display().to_string()).collect();
        notes.borrow_mut().push(format!(
            "{} isn't there from any folder it was looked for from ({}); {} is used, \
             found by the path's end {}",
            rel.trim(),
            tried.join("; "),
            found.display(),
            end
        ));
        return found;
    }
    bases
        .iter()
        .find(|base| crate::hostfs::exists(base))
        .map(|base| host_path(base, rel))
        .or_else(|| candidates.clone().next())
        .unwrap_or_else(|| PathBuf::from(rel))
}

/// The relative path `rel` found from one of `bases` without the folders
/// it starts with (`resolve`), keeping at least its last name, and the end
/// of `rel` that found it.
fn moved(bases: &[PathBuf], rel: &str) -> Option<(PathBuf, String)> {
    let rel = rel.trim().trim_matches('"');
    let path = rel.replace('\\', "/");
    if Path::new(&path).is_absolute() || crate::hostfs::has_scheme(Path::new(&path)) {
        return None;
    }
    let parts: Vec<&str> = path
        .split('/')
        .filter(|p| !p.is_empty() && *p != ".")
        .collect();
    if parts.contains(&"..") {
        return None;
    }
    (1..parts.len())
        .flat_map(|skip| bases.iter().map(move |base| (skip, base)))
        .map(|(skip, base)| {
            let end = &parts[skip..];
            (host_path(base, &end.join("/")), end.join("\\"))
        })
        .find(|(p, _)| crate::hostfs::exists(p))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::disk::DriveKind;
    use std::fs;

    const GOG_CONF: &str = "[sdl]\nfullscreen=true\n\n[dosbox]\nmachine=svga_s3\nmemsize=16\n\n[cpu]\ncore=auto\ncputype=auto\ncycles=fixed 12000\n\n[sblaster]\nsbtype=sb16\nsbbase=220\nirq=7\ndma=1\nhdma=5\noplmode=auto\n\n[dos]\nems=true\nkeyboardlayout=auto\n\n[autoexec]\n# Lines in this section will be run at startup.\n";
    const GOG_SINGLE: &str = "[autoexec]\n@echo off\ncd ..\ncd ..\nmount C \"..\"\nimgmount d \"..\\game.ins\" -t iso -fs iso\nc:\ncls\ncd game\ngame.exe\nexit\n";

    fn scratch(name: &str) -> PathBuf {
        let dir = PathBuf::from("target/test_import").join(name);
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("DOSBOX")).unwrap();
        fs::write(dir.join("GAME.INS"), "FILE \"GAME.GOG\" BINARY\n").unwrap();
        // As `games::import` gives the folder, and the profile writes it.
        crate::hostfs::canonicalize_plain(&dir).unwrap()
    }

    #[test]
    fn a_gog_configuration_becomes_a_profile() {
        let dir = scratch("gog");
        let imported = import(&[GOG_CONF, GOG_SINGLE], &[dir.join("DOSBOX")], "The Game", None);
        let get = |key: &str| imported.settings.iter().find(|(_, k, _)| *k == key).map(|(_, _, v)| v.as_str());
        assert_eq!(get("cycles"), Some("12000"));
        assert_eq!(get("machine"), Some("svga"));
        assert_eq!(get("sbtype"), Some("sb16"));
        assert_eq!(get("gus"), Some("false"), "DOSBox has no Ultrasound unless asked");
        assert_eq!(get("fullscreen"), None, "a user's preference, not the game's");
        // The mounts are relative to DOSBox's directory; "cd .." on Z: goes.
        assert_eq!(imported.drives.len(), 2);
        assert_eq!(imported.drives[0].path, dir);
        assert_eq!(imported.drives[1].path, dir.join("GAME.INS"), "found in any case");
        assert_eq!(imported.drives[1].opts.kind, DriveKind::CdRom);
        assert_eq!(imported.autoexec, ["@echo off", "c:", "cls", "cd game", "game.exe"]);

        // The profile reads back as one.
        let text = imported.profile_text(None);
        let config = crate::config::parse(&text, Path::new("/"), None);
        assert!(config.warnings.is_empty(), "{:?}\n{}", config.warnings, text);
        assert_eq!(config.game_name.as_deref(), Some("The Game"));
        assert_eq!(config.drives.len(), 2);
        let prepared = crate::games::prepare("the-game", &crate::config::Settings::default(), &text, Path::new("/"), None).unwrap();
        assert_eq!(prepared.settings.cycles, crate::timer::CpuSpeed::Fixed(12000));
    }

    #[test]
    fn dosbox_staging_s_sound_canvas_is_ours() {
        let imported = import(&["[midi]\nmididevice=soundcanvas\n[soundcanvas]\nsoundcanvas_model=sc55_121\n"], &[PathBuf::from("/")], "x", None);
        let get = |key: &str| imported.settings.iter().find(|(_, k, _)| *k == key).map(|(_, _, v)| v.as_str());
        assert_eq!(get("midisynth"), Some("sc55"));
        assert_eq!(get("sc55model"), Some("mk1-v1.21"));
        let config = crate::config::parse(&imported.profile_text(None), Path::new("/"), None);
        assert!(config.warnings.is_empty(), "{:?}", config.warnings);
        assert_eq!(config.sound.sc55model, "mk1-v1.21");
    }

    #[test]
    fn a_dosbox_x_virge_stays_a_virge() {
        let machine = |conf: &str| {
            let imported = import(&[conf], &[PathBuf::from("/")], "x", None);
            imported.settings.iter().find(|(_, k, _)| *k == "machine").map(|(_, _, v)| v.clone())
        };
        assert_eq!(machine("[dosbox]\nmachine=svga_s3virge\n").as_deref(), Some("svga_s3virge"));
        assert_eq!(machine("[dosbox]\nmachine=svga_s3virgevx\n").as_deref(), Some("svga_s3virgevx"));
        assert_eq!(machine("[dosbox]\nmachine=svga_et4000\n").as_deref(), Some("svga_et4000"));
        assert_eq!(
            machine("[dosbox]\nmachine=svga_ati_3drage\n").as_deref(),
            Some("svga_ati_3drage")
        );
    }

    /// A Windows installed on DOSBox's S3 keeps the card when booted; DOS
    /// games, and a booter floppy, get the plain Super VGA.
    #[test]
    fn a_booted_hard_disk_keeps_the_s3() {
        let machine = |conf: &str| get(&import(&[conf], &[PathBuf::from("/")], "x", None), "machine");
        let boot = "[autoexec]\nimgmount 2 win95.img -size 512,63,16,520 -t hdd -fs none\nboot -l c\n";
        assert_eq!(machine(&format!("[dosbox]\nmachine=svga_s3\n{}", boot)).as_deref(), Some("svga_s3"));
        assert_eq!(machine(boot).as_deref(), Some("svga_s3"), "DOSBox's default machine");
        assert_eq!(machine(&format!("[dosbox]\nmachine=svga_s3trio64\n{}", boot)).as_deref(), Some("svga_s3"));
        assert_eq!(machine(&format!("[dosbox]\nmachine=vesa_nolfb\n{}", boot)).as_deref(), Some("svga_s3"));
        assert_eq!(machine("[dosbox]\nmachine=svga_s3\n[autoexec]\nimgmount c win95.img\nboot c:\n").as_deref(), Some("svga_s3"));
        assert_eq!(machine("[autoexec]\nimgmount c win95.img\nZ:\\BOOT.COM -l c\n").as_deref(), Some("svga_s3"));
        // Other cards stay as they are, and so does one the commands set.
        assert_eq!(machine(&format!("[dosbox]\nmachine=svga_s3virge\n{}", boot)).as_deref(), Some("svga_s3virge"));
        assert_eq!(machine(&format!("[dosbox]\nmachine=svga_et4000\n{}", boot)).as_deref(), Some("svga_et4000"));
        assert_eq!(machine(&format!("[dosbox]\nmachine=vgaonly\n{}", boot)).as_deref(), Some("vga"));
        assert_eq!(machine("[autoexec]\nconfig -set \"dosbox machine=svga_et4000\"\nimgmount c win95.img\nboot -l c\n").as_deref(), Some("svga_et4000"));
        // No boot, or a floppy's.
        assert_eq!(machine("[dosbox]\nmachine=svga_s3\n[autoexec]\ngame.exe\n").as_deref(), Some("svga"));
        assert_eq!(machine("[dosbox]\nmachine=svga_s3\n[autoexec]\nboot game.img\n").as_deref(), Some("svga"));
        assert_eq!(machine("[dosbox]\nmachine=svga_s3\n[autoexec]\nimgmount a game.img -t floppy\nboot -l a\n").as_deref(), Some("svga"));
    }

    /// A Windows 3.x in a mounted folder with the S3's display driver, as
    /// each of eXo's Windows 3.x games has, keeps the S3; one with
    /// another driver, another card, or a disk booted in its place stays
    /// as it is.
    #[test]
    fn a_windows_folder_with_the_s3_s_driver_keeps_the_s3() {
        let dir = scratch("windows-s3-driver");
        let windows = dir.join("game").join("WINDOWS");
        fs::create_dir_all(&windows).unwrap();
        let machine = |ini: &str, conf: &str| {
            fs::write(windows.join("SYSTEM.INI"), ini).unwrap();
            get(
                &import(&[conf], std::slice::from_ref(&dir), "x", None),
                "machine",
            )
        };
        let conf = "[dosbox]\nmachine=svga_s3\n[autoexec]\nmount c .\\game\nc:\nwin runexit game\n";
        let s3 = "[boot]\r\nshell=progman.exe\r\ndisplay.drv=S3VSND.DRV\r\n[386Enh]\r\n";
        assert_eq!(machine(s3, conf).as_deref(), Some("svga_s3"));
        assert_eq!(
            machine(&s3.replace("S3VSND", "s3trio"), conf).as_deref(),
            Some("svga_s3")
        );
        assert_eq!(
            machine(s3, "[autoexec]\nmount c .\\game\nc:\nwin\n").as_deref(),
            Some("svga_s3"),
            "DOSBox's default machine"
        );
        let vga = "[boot]\r\ndisplay.drv=vga.drv\r\n[keyboard]\r\ndisplay.drv=S3VSND.DRV\r\n";
        assert_eq!(
            machine(vga, conf).as_deref(),
            Some("svga"),
            "only [boot] counts"
        );
        // Windows takes the key's first line in the first [boot].
        let twice = "[boot]\ndisplay.drv=vga.drv\ndisplay.drv=S3.DRV\n[boot]\ndisplay.drv=S3.DRV\n";
        assert_eq!(
            machine(twice, conf).as_deref(),
            Some("svga"),
            "the first line counts"
        );
        assert_eq!(
            machine(s3, &conf.replace("svga_s3", "svga_et4000")).as_deref(),
            Some("svga_et4000")
        );
        // The folder as a package's C:, which keeps the S3, unless the
        // package boots a disk in its place: that system's driver isn't
        // the folder's.
        let os = dir.join("os");
        fs::create_dir_all(&os).unwrap();
        fs::write(os.join("Win98S3Test.img"), "").unwrap();
        crate::os_images::add_search_dir(os);
        let package = |conf: &str| {
            let game = dir.join("game");
            get(
                &import_in(&[conf], std::slice::from_ref(&dir), "x", None, Some(&game)),
                "machine",
            )
        };
        assert_eq!(package("[autoexec]\nwin\n").as_deref(), Some("svga_s3"));
        let booted = package("[dosbox]\nmachine=svga_s3\n[rust-dos]\nos=win98s3test\n");
        assert_eq!(booted.as_deref(), Some("svga"), "a booted disk");
        // A package's archive, with the Windows in it, is a drive as the
        // folder is.
        let zipped = dir.join("zipped.dosz");
        let files = [
            ("GAME.EXE", b"MZ".as_slice(), false),
            ("Windows/System.ini", s3.as_bytes(), true),
        ];
        fs::write(&zipped, crate::archive::zip::tests::zip(&files)).unwrap();
        let texts = ["[autoexec]\nwin\n"];
        let imported = import_in(&texts, std::slice::from_ref(&dir), "x", None, Some(&zipped));
        assert_eq!(get(&imported, "machine").as_deref(), Some("svga_s3"));
        fs::remove_file(windows.join("SYSTEM.INI")).unwrap();
        let imported = import(&[conf], std::slice::from_ref(&dir), "x", None);
        assert_eq!(
            get(&imported, "machine").as_deref(),
            Some("svga"),
            "no Windows"
        );
    }

    #[test]
    fn network_settings_map_onto_rust_dos_s() {
        let conf = "[ipx]\nipx=true\n[ne2000]\nne2000=true\nnicbase=280\nnicirq=5\nmacaddr=AC:DE:48:88:99:AA\n[autoexec]\nipxnet connect 10.0.0.1\n";
        let imported = import(&[conf], &[PathBuf::from("/")], "x", None);
        let get = |key: &str| {
            imported
                .settings
                .iter()
                .find(|(_, k, _)| *k == key)
                .map(|(s, _, v)| (s.as_str(), v.as_str()))
        };
        assert_eq!(get("ipx"), Some(("network", "true")));
        assert_eq!(get("ne2000"), Some(("network", "true")));
        assert_eq!(get("nicbase"), Some(("network", "280")));
        assert_eq!(get("nicirq"), Some(("network", "5")));
        assert_eq!(get("macaddr"), None, "DOSBox's default address");
        assert!(imported.warnings.iter().any(|w| w.contains("LAN JOIN")), "{:?}", imported.warnings);
        let staging = import(&["[ethernet]\nne2000=true\nmacaddr=02:00:5e:00:00:01\n"], &[PathBuf::from("/")], "x", None);
        let text = staging.profile_text(None);
        let config = crate::config::parse(&text, Path::new("/"), None);
        assert!(config.warnings.is_empty(), "{:?}\n{}", config.warnings, text);
        assert!(config.network.ne2000);
        assert_eq!(config.network.mac.map(|m| m.to_string()).as_deref(), Some("02:00:5E:00:00:01"));
    }

    #[test]
    fn dosbox_x_printers_map_where_they_differ() {
        let output = |conf: &str| {
            let imported = import(&[conf], &[PathBuf::from("/")], "x", None);
            imported.settings.iter().find(|(_, k, _)| *k == "output").map(|(_, _, v)| v.clone())
        };
        assert_eq!(output("[printer]\nprinter=true\nprintoutput=png\n[parallel]\nparallel1=printer\n"), None);
        assert_eq!(output("[printer]\nprinter=false\n").as_deref(), Some("none"));
        assert_eq!(output("[printer]\nprintoutput=printer\n").as_deref(), Some("printer"));
        assert_eq!(output("[parallel]\nparallel1=file dev:lpt1\n").as_deref(), Some("file"));
        assert_eq!(output("[parallel]\nparallel1=disabled\n").as_deref(), Some("none"));
    }

    #[test]
    fn settings_map_onto_rust_dos_s() {
        let conf = "[cpu]\ncycles=max 80%\ncputype=386_prefetch\ncore=simple\n[dos]\nkeyboardlayout=de\numb=false\nansi.sys=false\nver=7.1\n[gus]\ngus=true\ngusbase=240\n[joystick]\njoysticktype=fcs\n[speaker]\ndisney=true\npcspeaker clock gate enable at startup = true\n[sblaster]\nsbtype=gb\n";
        let imported = import(&[conf], &[PathBuf::from("/")], "x", None);
        let get = |key: &str| imported.settings.iter().find(|(_, k, _)| *k == key).map(|(_, _, v)| v.as_str());
        assert_eq!(get("cycles"), Some("auto"));
        for (cycles, imported) in [
            ("auto", "auto"),
            ("auto 5000 max 90% limit 60000", "auto 5000"),
            ("auto max", "auto"),
            ("max", "auto"),
            ("max 80%", "auto"),
            ("max limit 50000", "auto"),
            ("max 90% limit 60000", "auto"),
            ("fixed 12000", "12000"),
            ("8000", "8000"),
        ] {
            let conf = format!("[cpu]\ncycles={}\n", cycles);
            let got = import(&[conf.as_str()], &[PathBuf::from("/")], "x", None);
            let got = got.settings.iter().find(|(_, k, _)| *k == "cycles").map(|(_, _, v)| v.as_str());
            assert_eq!(got, Some(imported), "cycles={}", cycles);
        }
        assert_eq!(get("cpu"), Some("386"));
        assert_eq!(get("core"), Some("normal"));
        let pentium = import(&["[cpu]\ncputype=pentium_slow\n"], &[PathBuf::from("/")], "x", None);
        assert_eq!(pentium.settings.iter().find(|(_, k, _)| *k == "cpu").map(|(_, _, v)| v.as_str()), Some("pentium"));
        let mmx = import(&["[cpu]\ncputype=pentium_mmx\n"], &[PathBuf::from("/")], "x", None);
        assert_eq!(mmx.settings.iter().find(|(_, k, _)| *k == "cpu").map(|(_, _, v)| v.as_str()), Some("pentium_mmx"));
        for (cputype, cpu) in
            [("ppro_slow", "pentium_pro"), ("pentium_ii", "pentium_ii"), ("pentium_iii", "pentium_iii"), ("experimental", "pentium_iii")]
        {
            let conf = format!("[cpu]\ncputype={}\n", cputype);
            let got = import(&[conf.as_str()], &[PathBuf::from("/")], "x", None);
            assert_eq!(got.settings.iter().find(|(_, k, _)| *k == "cpu").map(|(_, _, v)| v.as_str()), Some(cpu), "{}", cputype);
        }
        assert_eq!(get("keyboard_layout"), Some("gr"));
        assert_eq!(get("umb"), Some("false"));
        assert_eq!(get("ansi_sys"), Some("false"));
        assert_eq!(get("dos_version"), Some("7.10"));
        assert_eq!(get("gus"), Some("true"));
        assert_eq!(get("joysticktype"), Some("4axis"));
        assert_eq!(get("lpt_dac"), Some("disney"));
        assert_eq!(get("pit2_gate_at_start"), Some("true"));
        assert_eq!(get("sbtype"), Some("gb"));
        assert!(!imported.warnings.iter().any(|w| w.contains("sbtype")), "{:?}", imported.warnings);
    }

    /// The CMS chips: the Game Blaster, an SB 1.0's (fitted unless `cms`
    /// says otherwise), and those `cms` or DOSBox 0.74's `oplmode=cms` fit
    /// to an SB 2.0.
    #[test]
    fn cms_chips() {
        let sound = |conf: &str| {
            let imported = import(&[conf], &[PathBuf::from("/")], "x", None);
            (get(&imported, "sbtype"), get(&imported, "cms"))
        };
        let some = |s: &str| Some(s.to_string());
        assert_eq!(sound("[sblaster]\nsbtype=gb\n"), (some("gb"), None));
        assert_eq!(sound("[sblaster]\nsbtype=sb1\n"), (some("sb2"), some("true")));
        assert_eq!(sound("[sblaster]\nsbtype=sb1\ncms=off\n"), (some("sb2"), some("false")));
        assert_eq!(sound("[sblaster]\ncms=false\nsbtype=sb1\n"), (some("sb2"), some("false")));
        assert_eq!(sound("[sblaster]\nsbtype=sb2\ncms=auto\n"), (some("sb2"), None));
        assert_eq!(sound("[sblaster]\nsbtype=sb2\ncms=on\n"), (some("sb2"), some("true")));
        assert_eq!(sound("[sblaster]\nsbtype=sb2\noplmode=cms\n"), (some("sb2"), some("true")));
    }

    #[test]
    fn rust_dos_s_own_settings_go_over_dosbox_s() {
        let conf = "[dosbox]\nmachine=svga_s3\nmemsize=16\n[rust-dos]\nmemsize=32\nvoodoo=false\n\
                    sb_filter=off\ndeadzone=20\nturbo=yes\n[emulator]\nmachine=svga_s3virge\n\
                    cpu=pentium\ncycles=max\nscale=99\n[sound]\nsbtype=sb2\ngus=true\n\
                    [mixer]\nsb_filter=auto\n[autoexec]\ngame.exe\n";
        let imported = import(&[conf], &[PathBuf::from("/")], "x", None);
        let get = |key: &str| {
            imported
                .settings
                .iter()
                .find(|(_, k, _)| *k == key)
                .map(|(s, _, v)| (s.as_str(), v.as_str()))
        };
        assert_eq!(get("machine"), Some(("emulator", "svga_s3virge")));
        assert_eq!(get("memsize"), Some(("emulator", "32")));
        assert_eq!(get("voodoo"), Some(("emulator", "false")));
        assert_eq!(get("cpu"), Some(("emulator", "pentium")));
        assert_eq!(get("cycles"), Some(("emulator", "max")));
        assert_eq!(get("sbtype"), Some(("sound", "sb2")));
        // Over the import's own default of no Ultrasound.
        assert_eq!(get("gus"), Some(("sound", "true")));
        // In [rust-dos], a key is found in the section it is in; DOSBox's
        // [mixer] is still DOSBox's.
        assert_eq!(get("sb_filter"), Some(("mixer", "off")));
        assert_eq!(get("deadzone"), Some(("joystick", "20")));
        assert_eq!(get("os"), None);
        assert_eq!(get("scale"), None);
        assert_eq!(get("turbo"), None);
        assert_eq!(imported.warnings.len(), 2, "{:?}", imported.warnings);
        assert!(
            imported
                .warnings
                .iter()
                .any(|w| w.starts_with("[emulator] scale=99 isn't used: invalid scale"))
        );
        assert!(
            imported
                .warnings
                .iter()
                .any(|w| w == "[rust-dos] turbo isn't a setting of a game's")
        );
        // The last file's word goes.
        let over = import(
            &[conf, "[emulator]\nmemsize=8\n"],
            &[PathBuf::from("/")],
            "x",
            None,
        );
        let memsize = over
            .settings
            .iter()
            .find(|(_, k, _)| *k == "memsize")
            .map(|(_, _, v)| v.as_str());
        assert_eq!(memsize, Some("8"));
    }

    #[test]
    fn a_3dfx_card_asked_for_by_name_is_put_in() {
        let get = |conf: &str, key: &str| {
            let imported = import(&[conf], &[PathBuf::from("/")], "x", None);
            imported.settings.iter().find(|(_, k, _)| *k == key).map(|(_, _, v)| v.clone())
        };
        let x = "[voodoo]\nvoodoo_card=software\nvoodoo_maxmem=false\n";
        assert_eq!(get(x, "voodoo").as_deref(), Some("true"));
        assert_eq!(get(x, "renderer").as_deref(), Some("software"));
        assert_eq!(get(x, "voodoo_memory").as_deref(), Some("4"));
        assert_eq!(get("[pci]\nvoodoo=opengl\n", "renderer").as_deref(), Some("opengl"));
        // DOSBox-X's default, auto, doesn't.
        assert_eq!(get("[voodoo]\nvoodoo_card=auto\n", "voodoo"), None);
        let text = import(&[x], &[PathBuf::from("/")], "x", None).profile_text(None);
        let config = crate::config::parse(&text, Path::new("/"), None);
        assert!(config.warnings.is_empty(), "{:?}", config.warnings);
        assert_eq!(config.voodoo_memory, Some(crate::voodoo::Board::Standard));
    }

    #[test]
    fn dosbox_stagings_and_eces_3dfx_cards_are_put_in() {
        let get = |conf: &str, key: &str| {
            let imported = import(&[conf], &[PathBuf::from("/")], "x", None);
            imported.settings.iter().find(|(_, k, _)| *k == key).map(|(_, _, v)| v.clone())
        };
        // eXoDOS's Grand Theft Auto, a DOSBox Staging file (#3417).
        let staging = "[dosbox]\nmachine=svga_s3\nmemsize=32\n[voodoo]\nvoodoo=true\n\
                       voodoo_memsize=12\nvoodoo_threads=auto\nvoodoo_bilinear_filtering=true\n\
                       [cpu]\ncore=auto\ncpu_cycles=150000\n";
        assert_eq!(get(staging, "voodoo").as_deref(), Some("true"));
        assert_eq!(get(staging, "voodoo_memory").as_deref(), Some("12"));
        assert_eq!(get(staging, "renderer"), None);
        let text = import(&[staging], &[PathBuf::from("/")], "x", None).profile_text(None);
        let config = crate::config::parse(&text, Path::new("/"), None);
        assert!(config.warnings.is_empty(), "{:?}", config.warnings);
        assert_eq!(config.voodoo, Some(true));
        assert_eq!(config.voodoo_memory, Some(crate::voodoo::Board::Max));
        assert_eq!(get(staging, "voodoo_texture_sampling").as_deref(), Some("default"));
        // Staging's card turned off is off; left at its default, nothing
        // is put in.
        assert_eq!(get("[voodoo]\nvoodoo=false\n", "voodoo").as_deref(), Some("false"));
        assert_eq!(get("[dosbox]\nmachine=svga_s3\n", "voodoo"), None);
        // A later file's off takes back an earlier one's on.
        let off = "[voodoo]\nvoodoo=false\n";
        let layered = import(&[staging, off], &[PathBuf::from("/")], "x", None);
        let voodoo = layered.settings.iter().find(|(_, k, _)| k == "voodoo");
        assert_eq!(voodoo.map(|(_, _, v)| v.as_str()), Some("false"));
        // Staging's card has 4 MB unless the file says 12, and it has
        // none on a machine that isn't SVGA.
        assert_eq!(get("[voodoo]\nvoodoo=true\n", "voodoo_memory").as_deref(), Some("4"));
        let ega = "[dosbox]\nmachine=ega\n[voodoo]\nvoodoo=true\n";
        let ega = import(&[ega], &[PathBuf::from("/")], "x", None);
        assert!(ega.settings.iter().all(|(_, k, _)| k != "voodoo"), "{:?}", ega.settings);
        assert!(ega.warnings.iter().any(|w| w.contains("SVGA")), "{:?}", ega.warnings);
        // Its filtering turned off takes the nearest texel.
        let unfiltered = "[voodoo]\nvoodoo=true\nvoodoo_bilinear_filtering=false\n";
        assert_eq!(get(unfiltered, "voodoo_texture_sampling").as_deref(), Some("unfiltered"));
        // Staging has no 8 MB card.
        let odd = import(&["[voodoo]\nvoodoo_memsize=8\n"], &[PathBuf::from("/")], "x", None);
        assert!(odd.settings.iter().all(|(_, k, _)| k != "voodoo_memory"));
        assert!(odd.warnings.iter().any(|w| w.contains("voodoo_memsize=8")), "{:?}", odd.warnings);
        // eXoDOS's older files are DOSBox ECE's.
        let ece = "[pci]\nvoodoo=software\nvoodoomem=max\n";
        assert_eq!(get(ece, "voodoo").as_deref(), Some("true"));
        assert_eq!(get(ece, "voodoo_memory").as_deref(), Some("12"));
        let standard = "[pci]\nvoodoo=opengl\nvoodoomem=standard\n";
        assert_eq!(get(standard, "voodoo_memory").as_deref(), Some("4"));
    }

    #[test]
    fn config_set_takes_both_kinds_of_voodoo_value() {
        let set = |args: &[&str], key: &str| {
            let mut imported = Imported::default();
            assert!(config_set_into(&mut imported, args), "{:?}", args);
            imported.settings.iter().find(|(_, k, _)| *k == key).map(|(_, _, v)| v.clone())
        };
        // With the setting's name alone, [voodoo] comes before [pci].
        assert_eq!(set(&["-set", "voodoo=true"], "voodoo").as_deref(), Some("true"));
        assert_eq!(set(&["-set", "voodoo=opengl"], "renderer").as_deref(), Some("opengl"));
        assert_eq!(set(&["-set", "voodoo=false"], "voodoo").as_deref(), Some("false"));
        let memsize = set(&["-set", "voodoo", "voodoo_memsize", "4"], "voodoo_memory");
        assert_eq!(memsize.as_deref(), Some("4"));
    }

    /// A system booted from a disk image, as DOSBox runs Windows 95.
    #[test]
    fn boot_runs_with_its_images_found() {
        let dir = scratch("boot");
        fs::write(dir.join("floppy.img"), "").unwrap();
        let conf = "[autoexec]\nimgmount c win95.img\nboot -l c\nboot floppy.img\n";
        let imported = import(&[conf], std::slice::from_ref(&dir), "x", None);
        assert_eq!(imported.drives[0].path, dir.join("win95.img"));
        assert_eq!(imported.autoexec, ["boot -l c".to_string(), format!("boot {}", dir.join("floppy.img").display())]);
        assert!(imported.warnings.is_empty(), "{:?}", imported.warnings);

        // A disk mounted by number is the profile's too, by its number.
        let conf = "[autoexec]\nimgmount 2 win95.img -size 512,63,64,520 -fs none\nboot -l c\n";
        let imported = import(&[conf], std::slice::from_ref(&dir), "x", None);
        assert_eq!(imported.drives[0].drive, crate::disk::numbered_drive(2));
        let config = crate::config::parse(&imported.profile_text(None), Path::new("/"), None);
        assert!(config.warnings.is_empty(), "{:?}", config.warnings);
        assert_eq!(config.drives, imported.drives);
    }

    #[test]
    fn images_named_by_their_dos_path_are_found_on_the_drives_mounted_before() {
        let dir = scratch("dospath");
        fs::create_dir_all(dir.join("cd")).unwrap();
        fs::write(dir.join("cd/game.cue"), "").unwrap();
        let conf = "[autoexec]\nmount c .\nimgmount d c:\\cd\\GAME.CUE -t cdrom\nmount -t cdrom e c:\\cd\\GAME.CUE\nkeyb fr\n";
        let imported = import(&[conf], std::slice::from_ref(&dir), "x", None);
        assert_eq!(imported.drives[0].path, dir);
        assert_eq!(imported.drives[1].path, dir.join("cd/game.cue"));
        // DOSBox Staging's MOUNT, which took in IMGMOUNT.
        assert_eq!((imported.drives[2].drive, &imported.drives[2].path), (4, &dir.join("cd/game.cue")));
        assert_eq!(imported.drives[2].opts.kind, DriveKind::CdRom);
        assert!(imported.settings.iter().any(|(_, k, v)| *k == "keyboard_layout" && v == "fr"));
        assert!(imported.autoexec.is_empty());
    }

    /// A configuration names a file by the alias DOSBox gives it, which
    /// counts ~N per start of the name: the cue sheet beside the image
    /// is DAYOFT~2.CUE there. The profile names the file itself.
    #[test]
    fn an_image_named_by_dosbox_s_alias_is_found() {
        let dir = scratch("dosbox_alias");
        fs::create_dir_all(dir.join("cd")).unwrap();
        fs::write(dir.join("cd/Day Of The Tentacle.BIN"), "").unwrap();
        fs::write(dir.join("cd/Day Of The Tentacle.cue"), "").unwrap();
        let conf = "[autoexec]\nmount c .\nimgmount d c:\\cd\\DAYOFT~2.CUE -t cdrom\n";
        let imported = import(&[conf], std::slice::from_ref(&dir), "x", None);
        assert_eq!(imported.drives[1].path, dir.join("cd").join("Day Of The Tentacle.cue"));
    }

    fn get(imported: &Imported, key: &str) -> Option<String> {
        imported.settings.iter().find(|(_, k, _)| *k == key).map(|(_, _, v)| v.clone())
    }

    #[test]
    fn dosbox_staging_s_cpu_cycles_are_ours() {
        let cycles = |conf: &str| get(&import(&[conf], &[PathBuf::from("/")], "x", None), "cycles");
        assert_eq!(cycles("[cpu]\ncpu_cycles=3000\ncpu_cycles_protected=60000\n").as_deref(), Some("auto 3000"));
        assert_eq!(cycles("[cpu]\ncpu_cycles=12000\ncpu_cycles_protected=auto\n").as_deref(), Some("12000"));
        assert_eq!(cycles("[cpu]\ncpu_cycles=8000\ncpu_cycles_protected=max\n").as_deref(), Some("auto 8000"));
        assert_eq!(cycles("[cpu]\ncpu_cycles=max\n").as_deref(), Some("auto"));
        assert_eq!(cycles("[cpu]\ncpu_cycles=max\ncpu_cycles_protected=max\n").as_deref(), Some("auto"));
        // The old setting, which DOSBox Staging leaves empty, wins if set.
        assert_eq!(cycles("[cpu]\ncycles=\ncpu_cycles=5000\ncpu_cycles_protected=auto\n").as_deref(), Some("5000"));
        assert_eq!(cycles("[cpu]\ncycles=fixed 20000\ncpu_cycles=5000\n").as_deref(), Some("20000"));
        assert!(import(&["[cpu]\ncycles=\n"], &[PathBuf::from("/")], "x", None).warnings.is_empty());
    }

    /// The sizes of `vmemsize` over the 4 MB there always are come over
    /// as `vesa_memory`.
    #[test]
    fn dosbox_s_video_memory_is_the_vesa_bios_s() {
        let imported = |value: &str| {
            let conf = format!("[dosbox]\nvmemsize={value}\n");
            import(&[&conf], &[PathBuf::from("/")], "x", None)
        };
        assert_eq!(get(&imported("8"), "vesa_memory").as_deref(), Some("8"));
        for other in ["-1", "2", "4", "auto"] {
            let imported = imported(other);
            assert_eq!(get(&imported, "vesa_memory"), None, "{other}");
            assert!(imported.warnings.is_empty(), "{:?}", imported.warnings);
        }
    }

    #[test]
    fn other_machines_are_the_nearest_there_is() {
        let imported = |conf: &str| import(&[conf], &[PathBuf::from("/")], "x", None);
        for (machine, ours) in [("svga_s3trio64", "svga"), ("vesa_nolfb", "svga"), ("mcga", "vga"), ("mda", "hercules"), ("cga_rgb", "cga")] {
            assert_eq!(get(&imported(&format!("[dosbox]\nmachine={}\n", machine)), "machine").as_deref(), Some(ours), "{}", machine);
        }
        let mono = imported("[dosbox]\nmachine=cga_mono\n[render]\nmonochrome_palette=amber\n");
        assert_eq!((get(&mono, "machine").as_deref(), get(&mono, "monochrome").as_deref()), (Some("cga"), Some("amber")));
        let composite = imported("[dosbox]\nmachine=pcjr_composite\n[composite]\nera=old\n");
        assert_eq!(get(&composite, "machine").as_deref(), Some("pcjr"));
        assert_eq!(get(&composite, "composite").as_deref(), Some("on"));
        assert_eq!(get(&composite, "composite_era").as_deref(), Some("old"));
        // A colour machine stays in colour.
        assert_eq!(get(&imported("[render]\nmonochrome_palette=green\n"), "monochrome"), None);
        assert_eq!(get(&imported("[render]\naspect=auto\n"), "aspect").as_deref(), Some("4:3"));
        assert_eq!(get(&imported("[render]\naspect=square-pixels\n"), "aspect").as_deref(), Some("none"));
        let config = crate::config::parse(&composite.profile_text(None), Path::new("/"), None);
        assert!(config.warnings.is_empty(), "{:?}", config.warnings);
    }

    /// `oplmode=opl3gold` is DOSBox's AdLib Gold: the card, with its
    /// OPL3.
    #[test]
    fn a_reelmagic_card_is_imported() {
        for (line, card) in [
            ("reelmagic=on", Some("true")),
            ("reelmagic=cardonly", Some("true")),
            ("enabled=true", Some("true")),
            ("reelmagic=off", Some("false")),
        ] {
            let text = format!("[reelmagic]\n{line}\n");
            let imported = import(&[&text], &[PathBuf::from("/")], "x", None);
            assert_eq!(get(&imported, "reelmagic").as_deref(), card, "{line}");
        }
    }

    #[test]
    fn opl3gold_installs_the_adlib_gold() {
        let imported = import(&["[sblaster]
sbtype=sb16
oplmode=opl3gold
"], &[PathBuf::from("/")], "x", None);
        assert_eq!(get(&imported, "adlibgold").as_deref(), Some("true"));
        assert_eq!(get(&imported, "opl").as_deref(), Some("opl3"));
        assert!(imported.warnings.is_empty(), "{:?}", imported.warnings);
    }

    /// DOSBox's `sbpro1` answers DSP 3.00, which drivers for the first
    /// SB Pro check for, so it stays an SB Pro and not an SB Pro 2.
    #[test]
    fn sbpro1_imports_as_the_first_sb_pro() {
        let imported = import(&["[sblaster]\nsbtype=sbpro1\n"], &[PathBuf::from("/")], "x", None);
        assert_eq!(get(&imported, "sbtype").as_deref(), Some("sbpro1"));
        assert!(imported.warnings.is_empty(), "{:?}", imported.warnings);
    }

    /// DOSBox's two OPL2s, which its `oplmode=auto` gives an `sbpro1`,
    /// are rust-dos's `dualopl2`, which its `auto` gives one too.
    #[test]
    fn dualopl2_imports_as_the_two_opl2s() {
        let opl = |conf: &str| get(&import(&[conf], &[PathBuf::from("/")], "x", None), "opl");
        let dual = opl("[sblaster]\nsbtype=sbpro2\noplmode=dualopl2\n");
        assert_eq!(dual.as_deref(), Some("dualopl2"));
        assert_eq!(opl("[sblaster]\nsbtype=sbpro1\noplmode=auto\n"), None);
    }

    #[test]
    fn sound_settings_rust_dos_can_t_have_are_left_out() {
        let conf = "[sblaster]\nsbtype=ess\nsbbase=0x240\nirq=4\ndma=1\nhdma=1\noplmode=esfm\n[gus]\ngus=true\ngusbase=0x260\n[midi]\nmididevice=fluidsynth\n[fluidsynth]\nsoundfont=missing.sf2\n[mt32]\nmodel=cm32ln_100\n";
        let imported = import(&[conf], &[PathBuf::from("/")], "x", None);
        assert_eq!(get(&imported, "sbtype").as_deref(), Some("sbpro2"));
        assert_eq!(get(&imported, "sbbase").as_deref(), Some("240"), "{:?}", imported.warnings);
        assert_eq!(get(&imported, "gusbase").as_deref(), Some("260"));
        assert_eq!(get(&imported, "opl").as_deref(), Some("opl3"));
        assert_eq!(get(&imported, "adlibgold"), None);
        assert_eq!(get(&imported, "midisynth").as_deref(), Some("soundfont"));
        assert_eq!(get(&imported, "mt32model").as_deref(), Some("cm32l"));
        assert_eq!(get(&imported, "irq"), None, "an SB can't have IRQ 4");
        assert_eq!(get(&imported, "hdma"), None);
        assert_eq!(get(&imported, "soundfont"), None);
        assert!(imported.warnings.iter().any(|w| w.starts_with("irq=4")), "{:?}", imported.warnings);
        assert!(imported.warnings.iter().any(|w| w.contains("missing.sf2")), "{:?}", imported.warnings);
        let config = crate::config::parse(&imported.profile_text(None), Path::new("/"), None);
        assert!(config.warnings.is_empty(), "{:?}", config.warnings);

        let dir = scratch("soundfont");
        fs::write(dir.join("GM.SF2"), "").unwrap();
        let imported = import(&["[fluidsynth]\nsoundfont=gm.sf2 70\n"], std::slice::from_ref(&dir), "x", None);
        assert_eq!(get(&imported, "soundfont"), Some(dir.join("GM.SF2").display().to_string()));
    }

    #[test]
    fn the_mt32_rom_directory_is_imported() {
        let dir = scratch("mt32roms");
        fs::create_dir_all(dir.join("ROMS")).unwrap();
        let bases = std::slice::from_ref(&dir);
        let roms = dir.join("ROMS").display().to_string();
        let mt32roms = |imported: &Imported| get(imported, "mt32roms").map(PathBuf::from);
        // DOSBox Staging's, DOSBox-X's, the dashed and the underscored
        // spellings, in either section, relative to the game's folder or
        // absolute.
        let absolute = format!("[midi]\nmt32-romdir=\"{}\"\n", roms);
        let confs = [
            "[mt32]\nromdir=roms\n",
            "[midi]\nmt32.romdir=ROMS\n",
            "[mt32]\nmt32_romdir=ROMS\n",
            &absolute,
        ];
        for conf in confs {
            let imported = import(&[conf], bases, "x", None);
            assert_eq!(mt32roms(&imported), Some(dir.join("ROMS")), "{}", conf);
            let config = crate::config::parse(&imported.profile_text(None), Path::new("/"), None);
            assert!(config.warnings.is_empty(), "{:?}", config.warnings);
            assert_eq!(config.sound.mt32roms, Some(dir.join("ROMS")));
        }
        // The fork's own folder, and one that isn't there.
        let imported = import(&["[mt32]\nromdir=\n"], bases, "x", None);
        assert_eq!(get(&imported, "mt32roms"), None);
        assert!(imported.warnings.is_empty(), "{:?}", imported.warnings);
        let imported = import(&["[midi]\nmt32.romdir=nowhere\n"], bases, "x", None);
        assert_eq!(get(&imported, "mt32roms"), None);
        let missing = |w: &String| w.contains("mt32.romdir=nowhere");
        assert!(imported.warnings.iter().any(missing), "{:?}", imported.warnings);
        // rust-dos's own key in the same file goes over DOSBox's.
        let other = dir.join("DOSBOX");
        let conf = format!("[mt32]\nromdir={}\n[sound]\nmt32roms={}\n", roms, other.display());
        let imported = import(&[&conf], bases, "x", None);
        assert_eq!(mt32roms(&imported), Some(other));
        // `~` before a slash is the home folder; `~roms` is a folder of
        // the game's.
        fs::create_dir_all(dir.join("~ROMS")).unwrap();
        let home = dir.join("DOSBOX");
        fs::create_dir_all(home.join("roms")).unwrap();
        let imported = import(&["[mt32]\nromdir=~/roms\n"], bases, "x", Some(&home));
        assert_eq!(mt32roms(&imported), Some(home.join("roms")));
        let imported = import(&["[mt32]\nromdir=~roms\n"], bases, "x", Some(&home));
        assert_eq!(mt32roms(&imported), Some(dir.join("~ROMS")));
        // DOSBox-X's empty mt32.romdir is the folder DOSBox runs in, with
        // munt's names for both ROMs; Staging's empty romdir isn't.
        let empty = "[midi]\nmt32.romdir=\n";
        fs::write(dir.join("MT32_CONTROL.ROM"), [0u8; 4]).unwrap();
        assert_eq!(get(&import(&[empty], bases, "x", None), "mt32roms"), None);
        fs::write(dir.join("MT32_PCM.ROM"), [0u8; 4]).unwrap();
        assert_eq!(mt32roms(&import(&[empty], bases, "x", None)), Some(dir.clone()));
        let staging = import(&["[mt32]\nromdir=\n"], bases, "x", None);
        assert_eq!(get(&staging, "mt32roms"), None);
    }

    #[test]
    fn a_vibra16c_stays_a_plug_and_play_card() {
        let imported = import(&["[sblaster]
sbtype=sb16vibra
"], &[PathBuf::from("/")], "x", None);
        assert_eq!(get(&imported, "sbtype").as_deref(), Some("sb16vibra"));
        let config = crate::config::parse(&imported.profile_text(None), Path::new("/"), None);
        assert!(config.warnings.is_empty(), "{:?}", config.warnings);
    }

    #[test]
    fn dosbox_s_commands_become_rust_dos_s() {
        let conf = "[autoexec]\nmount c .\nc:\nconfig -set cpu cycles=9000\nconfig -set \"sblaster irq=5\"\nconfig -set memsize=32\nconfig -get cpu\nmixer sb 50:50 /noshow\nloadfix -64 game.exe -nosound\nloadfix\n";
        let imported = import(&[conf], &[PathBuf::from("/")], "x", None);
        assert_eq!(get(&imported, "cycles").as_deref(), Some("9000"));
        assert_eq!(get(&imported, "irq").as_deref(), Some("5"), "{:?}", imported.warnings);
        assert_eq!(get(&imported, "memsize").as_deref(), Some("32"));
        assert_eq!(imported.autoexec, ["c:", "mixer sb 50:50 /noshow", "game.exe -nosound"]);
        assert_eq!(imported.warnings.len(), 1, "{:?}", imported.warnings);
        assert!(imported.warnings[0].contains("config -get"));
    }

    /// A setting's name alone is looked for in every section the import
    /// knows, as eXoDOS's launchers name them (Shamus' composite choice).
    #[test]
    fn config_set_finds_a_setting_by_its_name_alone() {
        let conf = "[autoexec]\nconfig -set \"composite=on\"\nconfig -set mididevice=mt32\n";
        let imported = import(&[conf], &[PathBuf::from("/")], "x", None);
        assert_eq!(get(&imported, "composite").as_deref(), Some("on"), "{:?}", imported.warnings);
        assert!(imported.warnings.is_empty(), "{:?}", imported.warnings);
    }

    #[test]
    fn config_set_of_a_batch_file_says_what_it_sets() {
        let (settings, warnings) = config_set("-set \"cpu cycles=175000\"").unwrap();
        let entry = |k: &str, v: &str| ("emulator".to_string(), k.to_string(), v.to_string());
        assert_eq!(settings, [entry("cycles", "175000")]);
        assert!(warnings.is_empty());
        // A launcher's `max` is `auto` at run time too, as in an import.
        let (settings, _) = config_set("-set \"cpu cycles=max\"").unwrap();
        assert_eq!(settings, [entry("cycles", "auto")]);
        let (settings, _) = config_set("-SET composite=off").unwrap();
        assert_eq!(settings, [entry("composite", "off")]);
        // A value rust-dos has no equivalent for is a warning.
        let (settings, warnings) = config_set("-set \"cpu core=bogus\"").unwrap();
        assert!(settings.is_empty() && warnings.len() == 1, "{:?} {:?}", settings, warnings);
        assert!(config_set("-set \"nosuch=1\"").unwrap_err().contains("no setting"));
        assert!(config_set("-get cpu").unwrap_err().contains("only CONFIG -SET"));
    }

    /// DOSBox's forms without '=': the value after the setting's name, with
    /// its section before it or not, and [gus]'s setting of its own name.
    #[test]
    fn config_set_takes_the_value_after_a_space() {
        let cycles = [("emulator".to_string(), "cycles".to_string(), "9000".to_string())];
        assert_eq!(config_set("-set cpu cycles 9000").unwrap().0, cycles);
        assert_eq!(config_set("-set \"cycles 9000\"").unwrap().0, cycles);
        assert_eq!(config_set("-set cpu cycles=9000").unwrap().0, cycles);
        let gus = [("sound".to_string(), "gus".to_string(), "true".to_string())];
        assert_eq!(config_set("-set gus true").unwrap().0, gus);
        assert_eq!(config_set("-set gus gus true").unwrap().0, gus);
        assert!(config_set("-set cpu cycles").is_err());
    }

    /// A configuration in a game's zip or folder, which is
    /// its C: already.
    #[test]
    fn a_configuration_without_c_gets_the_game_s_folder() {
        let dir = scratch("in-package");
        let conf = "[cpu]\ncycles=10000\n[autoexec]\ncd game\ngame.exe\n";
        let imported = import_in(&[conf], std::slice::from_ref(&dir), "x", None, Some(&dir));
        assert_eq!(imported.drives[0].drive, crate::disk::DRIVE_C);
        assert_eq!(imported.drives[0].path, dir);
        assert_eq!(imported.autoexec, ["C:", "cd game", "game.exe"], "on C:, so its CD stays");
        // One that mounts its own C: keeps it.
        let imported = import_in(&["[autoexec]\nmount c sub\nc:\ngame\n"], std::slice::from_ref(&dir), "x", None, Some(&dir));
        assert_eq!(imported.drives.len(), 1);
        assert_eq!(imported.drives[0].path, dir.join("sub"));
        assert_eq!(imported.autoexec, ["c:", "game"]);
    }

    /// rust-dos's [rust-dos] os=, which DOSBox leaves alone.
    #[test]
    fn a_game_can_ask_for_an_operating_system() {
        let dir = scratch("package-os");
        let os = dir.join("os");
        fs::create_dir_all(&os).unwrap();
        fs::write(os.join("Win98Test.img"), "").unwrap();
        crate::os_images::add_search_dir(os.clone());
        let game = dir.join("game.dosz");
        let conf = "[cpu]\ncycles=max\n[rust-dos]\nos=win98test\n[autoexec]\ncd game\ngame.exe\n";
        let imported = import_in(&[conf], std::slice::from_ref(&dir), "x", None, Some(&game));
        let drive = |d| imported.drives.iter().find(|s| s.drive == d).map(|s| s.path.clone());
        assert_eq!(drive(3), Some(game.clone()), "the game is D:");
        assert_eq!(drive(crate::disk::numbered_drive(2)), Some(os.join("Win98Test.img")));
        assert_eq!(imported.autoexec, ["BOOT -l C"]);
        assert_eq!(imported.warnings.len(), 1, "{:?}", imported.warnings);
        // The configuration's hard disk isn't booted, so it doesn't keep the S3.
        let conf = "[rust-dos]\nos=win98test\n[autoexec]\nimgmount 2 win95.img -t hdd\nboot -l c\n";
        let imported = import_in(&[conf], std::slice::from_ref(&dir), "x", None, Some(&game));
        assert_eq!(get(&imported, "machine").as_deref(), Some("svga"));
        let imported = import_in(&["[rust-dos]\nos=nothing\n"], std::slice::from_ref(&dir), "x", None, Some(&game));
        assert!(imported.warnings[0].contains("nothing"), "{:?}", imported.warnings);
    }

    /// A game that is an archive of a hard disk image is the booted
    /// system's second hard disk, not files on a disk made of them.
    #[test]
    fn a_game_s_hard_disk_image_is_the_second_disk() {
        let dir = scratch("package-os-disk");
        let os = dir.join("os");
        fs::create_dir_all(&os).unwrap();
        fs::write(os.join("Win95Test.vhd"), "").unwrap();
        crate::os_images::add_search_dir(os.clone());
        let game = dir.join("store.dosz");
        let vhd = crate::vhd::make_dynamic(8 << 20, 2 << 20);
        fs::write(&game, crate::archive::zip::tests::zip(&[("STORE.VHD", &vhd, true)])).unwrap();
        let conf = "[rust-dos]\nos=win95test\n";
        let imported = import_in(&[conf], std::slice::from_ref(&dir), "x", None, Some(&game));
        let drive = |d| imported.drives.iter().find(|s| s.drive == d).map(|s| s.path.clone());
        assert_eq!(drive(crate::disk::numbered_drive(3)), Some(game.clone()));
        assert_eq!(drive(crate::disk::numbered_drive(2)), Some(os.join("Win95Test.vhd")));
        assert_eq!(drive(3), None);
        assert_eq!(imported.autoexec, ["BOOT -l C"]);
    }

    /// A system of files in the OS folder is C:, with the game on D:,
    /// and the commands run in it.
    #[test]
    fn a_game_can_ask_for_a_system_of_files() {
        let dir = scratch("package-os-files");
        let os = dir.join("os");
        fs::create_dir_all(&os).unwrap();
        fs::write(os.join("Win311Test.dosz"), "").unwrap();
        crate::os_images::add_search_dir(os.clone());
        let game = dir.join("game.dosz");
        let conf = "[rust-dos]\nos=win311test\n[autoexec]\nC:\\WINDOWS.BAT D:\\GAME.EXE\n";
        let imported = import_in(&[conf], std::slice::from_ref(&dir), "x", None, Some(&game));
        let drive = |d| imported.drives.iter().find(|s| s.drive == d).map(|s| s.path.clone());
        assert_eq!(drive(crate::disk::DRIVE_C), Some(os.join("Win311Test.dosz")));
        assert_eq!(drive(3), Some(game.clone()), "the game is D:");
        assert_eq!(drive(crate::disk::numbered_drive(2)), None);
        assert_eq!(imported.autoexec, ["D:", "C:\\WINDOWS.BAT D:\\GAME.EXE"]);
        assert!(imported.warnings.is_empty(), "{:?}", imported.warnings);
        // Set up in DOSBox on its S3, as it is without a machine, it keeps
        // the S3's driver; another card stays, and rust-dos's own section
        // has the last word.
        assert_eq!(get(&imported, "machine").as_deref(), Some("svga_s3"));
        let machine = |conf: &str| {
            get(
                &import_in(&[conf], std::slice::from_ref(&dir), "x", None, Some(&game)),
                "machine",
            )
        };
        let s3 =
            "[dosbox]\nmachine=svga_s3\n[rust-dos]\nos=win311test\n[autoexec]\nC:\\WINDOWS.BAT\n";
        assert_eq!(machine(s3).as_deref(), Some("svga_s3"));
        assert_eq!(
            machine(&s3.replace("svga_s3", "svga_et4000")).as_deref(),
            Some("svga_et4000")
        );
        assert_eq!(
            machine(&s3.replace("os=win311test", "os=win311test\nmachine=svga_s3virge")).as_deref(),
            Some("svga_s3virge")
        );
        assert_eq!(
            machine(&format!("{}[emulator]\nmachine=svga_s3virgevx\n", s3)).as_deref(),
            Some("svga_s3virgevx")
        );
        assert_eq!(
            machine("[dosbox]\nmachine=svga_s3\n[autoexec]\ngame.exe\n").as_deref(),
            Some("svga"),
            "DOS games get svga"
        );
        // A configuration of its own C: keeps it.
        let conf = "[rust-dos]\nos=win311test\n[autoexec]\nmount c sub\n";
        let imported = import_in(&[conf], std::slice::from_ref(&dir), "x", None, Some(&game));
        assert_eq!(imported.drives.len(), 1);
        assert!(imported.warnings[0].contains("C: is taken"), "{:?}", imported.warnings);
    }

    /// REMOUNT C D, with an operating system booted from C:.
    #[test]
    fn remount_moves_the_game_s_drive() {
        let dir = scratch("package-remount");
        let game = dir.join("game.zip");
        fs::write(&game, "").unwrap();
        fs::write(dir.join("win98.img"), "").unwrap();
        let bases = [game.clone(), dir.clone()];
        let conf = "[autoexec]\nremount c d\nimgmount c win98.img\nboot c:\n";
        let imported = import_in(&[conf], &bases, "x", None, Some(&game));
        let drive = |letter| imported.drives.iter().find(|d| d.drive == letter).map(|d| d.path.clone());
        assert_eq!(drive(3), Some(game.clone()), "{:?}", imported.drives);
        assert_eq!(drive(crate::disk::DRIVE_C), Some(dir.join("win98.img")), "beside the archive");
        assert_eq!(imported.autoexec, ["boot -l C"]);
        assert!(imported.warnings.is_empty(), "{:?}", imported.warnings);
        let imported = import_in(&["[autoexec]\nremount c e\nd:\n"], &bases, "x", None, Some(&game));
        assert!(imported.drives.iter().any(|d| d.drive == 4 && d.path == game), "{:?}", imported.drives);
        // A drive that isn't there.
        let imported = import_in(&["[autoexec]\nremount f g\n"], &bases, "x", None, Some(&game));
        assert_eq!(imported.warnings.len(), 1, "{:?}", imported.warnings);
    }

    /// A DOSBox-X package booting a hard disk image from its own folder,
    /// with a folder that isn't there: paths from the package's folder,
    /// not from a DOSBOX folder it hasn't, and `-ide 0m` no image.
    #[test]
    fn a_dosbox_x_disk_image_package_mounts_from_its_folder() {
        let dir = scratch("dosbox-x-image");
        fs::remove_dir(dir.join("DOSBOX")).unwrap();
        fs::write(dir.join("hdd.img"), "").unwrap();
        let bases = [dir.join("DOSBOX"), dir.clone()];
        let conf = "[autoexec]\nmount X \"..\\sources\"\nimgmount 2 hdd.img -ide 0m\nboot c:\n";
        let imported = import(&[conf], &bases, "x", None);
        let drive = |d| imported.drives.iter().find(|m| m.drive == d).map(|m| (m.path.clone(), m.opts.more_images.clone()));
        assert_eq!(drive(crate::disk::numbered_drive(2)), Some((dir.join("hdd.img"), vec![])), "{:?}", imported.drives);
        // From the package's folder, as MOUNT takes a host path: on
        // Windows `..\` is the folder above, elsewhere a part of the name.
        let sources = crate::mount::expand_host_path("..\\sources", &dir, None);
        assert_eq!(drive(23).map(|(p, _)| p), Some(sources));
    }

    /// A package's automount folder: its drives by their names, and its
    /// C: in place of the package's.
    #[test]
    fn a_package_s_automount_folder_mounts_its_drives() {
        use crate::disk::{DRIVE_C, DriveKind};
        let dir = scratch("automount");
        let game = dir.join("game");
        let folder = game.join("automount");
        fs::create_dir_all(folder.join("e.hd")).unwrap();
        fs::write(folder.join("c.img"), vec![0u8; 4 << 20]).unwrap();
        fs::write(folder.join("d[DISC 1].iso"), "").unwrap();
        fs::write(folder.join("d.iso2"), "").unwrap();
        let imported = import_in(&["[autoexec]\ngame.exe\n"], std::slice::from_ref(&game), "x", None, Some(&game));
        let drive = |d| imported.drives.iter().find(|s| s.drive == d).cloned();
        assert_eq!(drive(DRIVE_C).unwrap().path, folder.join("c.img"));
        assert!(!imported.drives.iter().any(|d| d.path == game), "the package isn't a drive: {:?}", imported.drives);
        let d = drive(3).unwrap();
        assert_eq!(d.path, folder.join("d[DISC 1].iso"));
        assert_eq!((d.opts.kind, d.opts.label.as_deref()), (DriveKind::CdRom, Some("DISC 1")));
        assert_eq!(d.opts.more_images, [folder.join("d.iso2")]);
        assert_eq!(drive(4).unwrap().path, folder.join("e.hd"));
        assert_eq!(imported.autoexec, ["C:", "game.exe"]);
        assert!(imported.warnings.is_empty(), "{:?}", imported.warnings);
        // The configuration's own D: stays.
        let imported = import_in(&["[autoexec]\nmount d .\n"], std::slice::from_ref(&game), "x", None, Some(&game));
        assert_eq!(imported.drives.iter().find(|s| s.drive == 3).unwrap().path, game);
        assert!(imported.warnings[0].contains("mounts D: itself"), "{:?}", imported.warnings);
    }

    /// A game installed in a system: the package's c.vhd, the changes to
    /// the system's disk, is booted, the system's image under it.
    #[test]
    fn a_package_s_c_vhd_is_its_changes_to_the_system() {
        use crate::disk::numbered_drive;
        let dir = scratch("automount-os");
        let os = dir.join("os");
        fs::create_dir_all(&os).unwrap();
        let system = crate::vhd::make_dynamic(4 << 20, 1 << 20);
        fs::write(os.join("Win98Auto.vhd"), &system).unwrap();
        crate::os_images::add_search_dir(os.clone());
        let game = dir.join("game");
        let folder = game.join("AUTOMOUNT");
        fs::create_dir_all(&folder).unwrap();
        let child = crate::vhd::make_differencing(4 << 20, 1 << 20, crate::vhd::image_id(&system), "Win98Auto.vhd");
        fs::write(folder.join("C.VHD"), &child).unwrap();
        fs::write(folder.join("D.VHD"), crate::vhd::make_dynamic(4 << 20, 1 << 20)).unwrap();
        fs::write(folder.join("E.ISO"), "").unwrap();
        let conf = "[rust-dos]\nos=win98auto\n";
        let imported = import_in(&[conf], std::slice::from_ref(&game), "x", None, Some(&game));
        let drive = |d| imported.drives.iter().find(|s| s.drive == d).map(|s| s.path.clone());
        assert_eq!(drive(numbered_drive(2)), Some(folder.join("C.VHD")));
        assert_eq!(drive(numbered_drive(3)), Some(folder.join("D.VHD")));
        assert_eq!(drive(4), Some(folder.join("E.ISO")));
        assert_eq!(drive(2), None);
        assert!(!imported.drives.iter().any(|d| d.path == game), "{:?}", imported.drives);
        assert_eq!(imported.autoexec, ["BOOT -l C"]);
        assert!(imported.warnings.is_empty(), "{:?}", imported.warnings);
        // Changes to another disk are left out, and the system is booted.
        fs::write(os.join("Win98Auto.vhd"), crate::vhd::make_dynamic(4 << 20, 1 << 20)).unwrap();
        let imported = import_in(&[conf], std::slice::from_ref(&game), "x", None, Some(&game));
        let drive = |d| imported.drives.iter().find(|s| s.drive == d).map(|s| s.path.clone());
        assert_eq!(drive(numbered_drive(2)), Some(os.join("Win98Auto.vhd")));
        assert!(imported.warnings.iter().any(|w| w.contains("C.VHD is left out")), "{:?}", imported.warnings);
        // The package's own system, over the OS folder's.
        fs::write(folder.join("win98auto.img"), vec![0u8; 4 << 20]).unwrap();
        let imported = import_in(&[conf], std::slice::from_ref(&game), "x", None, Some(&game));
        let drive = |d| imported.drives.iter().find(|s| s.drive == d).map(|s| s.path.clone());
        assert_eq!(drive(numbered_drive(2)), Some(folder.join("win98auto.img")));
        assert!(imported.warnings.iter().any(|w| w.contains("the package's own is used")), "{:?}", imported.warnings);
    }

    /// A system of files in a .dosz's automount folder is C:, the package
    /// on the first letter its drives leave.
    #[test]
    fn a_package_can_hold_its_system_of_files() {
        use crate::disk::DRIVE_C;
        let dir = scratch("automount-files");
        let game = dir.join("game.dosz");
        let zip = crate::archive::zip::tests::zip(&[
            ("GAME.EXE", b"MZ", false),
            ("automount/win31/WIN.COM", b"", false),
            ("automount/d.iso", b"", false),
        ]);
        fs::write(&game, zip).unwrap();
        let conf = "[rust-dos]\nos=win31\n[autoexec]\nwin game.exe\n";
        let imported = import_in(&[conf], std::slice::from_ref(&dir), "x", None, Some(&game));
        let drive = |d| imported.drives.iter().find(|s| s.drive == d).map(|s| s.path.clone());
        assert_eq!(drive(DRIVE_C), Some(game.join("automount/win31")));
        assert_eq!(drive(3), Some(game.join("automount/d.iso")));
        assert_eq!(drive(4), Some(game.clone()));
        assert_eq!(imported.autoexec, ["E:", "win game.exe"]);
        assert!(imported.warnings.is_empty(), "{:?}", imported.warnings);
    }
}
