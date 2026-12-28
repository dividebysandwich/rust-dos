//! BOOT: start an operating system from a disk image, with DOSBox
//! Staging's syntax. The images given on the command line go on A: (or the
//! drive -l names) as MOUNT puts them there; a hard disk image mounted
//! with MOUNT or IMGMOUNT boots with -l and its drive, or its number.

use crate::host_guard::Actor;
use crate::command::ShellCommand;
use crate::cpu::Cpu;
use crate::disk::{
    DriveKind, FLOPPY_DRIVES, MountOptions, drive_key, drive_number, numbered_drive,
};
use crate::mount::{
    MountCmd, MountSpec, PathContext, parse_dos_mount_tokens, parse_drive_name, tokenize,
};
use crate::video::print_string;
use std::path::{Path, PathBuf};

pub const BOOT_USAGE: &str = concat!(
    "Boots an operating system from a disk image.\r\n",
    "\r\n",
    "BOOT [image [image ...]] [-l drive]\r\n",
    "\r\n",
    "  image     Floppy disk images to put in A: and boot from; Ctrl+F4 changes\r\n",
    "            to the next one\r\n",
    "  -l drive  The drive to boot from: A: or B:, or a hard disk image mounted\r\n",
    "            with MOUNT or IMGMOUNT, by its letter or number (0 to 3)\r\n",
    "\r\n",
    "The system has the machine until it turns it off. Directories mounted as\r\n",
    "hard disks on D: and up are its hard disks after the images, and what it\r\n",
    "changes on them goes back into them when it shuts down; a directory\r\n",
    "mounted as a CD-ROM drive is a disc in its CD-ROM drive. Examples:\r\n",
    "  IMGMOUNT C win95.img\r\n",
    "  MOUNT D ~/shared\r\n",
    "  BOOT -l C\r\n",
);

/// What BOOT was asked to do.
#[derive(Debug, PartialEq, Eq)]
enum Request {
    Help,
    /// Boot from `drive` (A: unless -l says otherwise), after putting the
    /// images there.
    Boot { drive: u8, images: Vec<String> },
}

fn parse(tokens: &[String]) -> Result<Request, String> {
    let mut drive = None;
    let mut images = Vec::new();
    let mut i = 0;
    while i < tokens.len() {
        let token = &tokens[i];
        match token.to_ascii_lowercase().as_str() {
            "/?" | "-?" | "-h" | "--help" => return Ok(Request::Help),
            "-l" => {
                i += 1;
                let letter = tokens.get(i).ok_or("-l needs a drive letter")?;
                drive = Some(parse_letter(letter)?);
            }
            t if t.starts_with("-l") && t.len() > 2 => drive = Some(parse_letter(&token[2..])?),
            t if t.starts_with('-') => return Err(format!("Unknown option '{}'", token)),
            _ => images.push(token.clone()),
        }
        i += 1;
    }
    if drive.is_none() && images.is_empty() {
        return Ok(Request::Help);
    }
    Ok(Request::Boot { drive: drive.unwrap_or(0), images })
}

/// The images that the BOOT lines among `lines` name by their whole host
/// paths, as the import of a DOSBox configuration writes them, each as the
/// drive that BOOT puts it in. `C:\X.IMG` can also be a file on the C: of
/// `drives`, which BOOT takes first: that isn't one.
pub(crate) fn images_named<'a>(
    lines: impl IntoIterator<Item = &'a str>,
    drives: &[MountSpec],
) -> Vec<MountSpec> {
    let on_a_drive = |path: &Path| {
        let text = path.to_string_lossy();
        let (letter, rest) = text.split_once(':')?;
        let drive = parse_drive_name(letter)?;
        let spec = drives.iter().find(|spec| spec.drive == drive)?;
        let rest = rest.trim_start_matches(['\\', '/']);
        Some(crate::hostfs::is_file(spec.path.join(rest)))
    };
    let of_line = |line: &str| {
        let tokens = tokenize(line.trim().trim_start_matches('@')).ok()?;
        let (verb, args) = tokens.split_first()?;
        if !verb.eq_ignore_ascii_case("BOOT") {
            return None;
        }
        let Ok(Request::Boot { drive, images }) = parse(args) else {
            return None;
        };
        let whole = |path: &PathBuf| path.is_absolute() && on_a_drive(path) != Some(true);
        let home = crate::hostdirs::home_dir();
        let by_name = |word: &str| word.starts_with('~') || crate::frontend_dirs::split(word).is_some();
        let host = |word: String| match by_name(&word) {
            true => crate::mount::expand_host_path(&word, Path::new(""), home.as_deref()),
            false => PathBuf::from(word),
        };
        let mut images = images.into_iter().map(host).filter(whole);
        let path = images.next()?;
        let opts = MountOptions {
            more_images: images.collect(),
            ..MountOptions::default()
        };
        Some(MountSpec { drive, path, opts })
    };
    lines.into_iter().filter_map(of_line).collect()
}

fn parse_letter(text: &str) -> Result<u8, String> {
    parse_drive_name(text).ok_or_else(|| format!("'{}' isn't a drive letter or number", text))
}

/// BOOT [image ...] [-l drive]
pub struct BootCommand;

impl ShellCommand for BootCommand {
    fn execute(&self, cpu: &mut Cpu, args: &str) {
        let request = tokenize(args).and_then(|tokens| parse(&tokens));
        let (drive, images) = match request {
            Ok(Request::Help) => {
                print_string(cpu, BOOT_USAGE);
                return;
            }
            Ok(Request::Boot { drive, images }) => (drive, images),
            Err(e) => {
                print_string(cpu, &format!("{}\r\n", e));
                return;
            }
        };
        if !cpu.process_stack.is_empty() || cpu.secondary.is_some() {
            print_string(cpu, "BOOT can't start a system while a program runs\r\n");
            return;
        }
        if !images.is_empty()
            && let Err(e) = mount_images(cpu, drive, images)
        {
            print_string(cpu, &format!("{}\r\n", e));
            return;
        }
        if let Err(e) = crate::boot::boot_drive(cpu, drive) {
            print_string(cpu, &format!("{}\r\n", e));
        }
    }
}

/// Put `images` in `drive` as MOUNT does: floppy images in A: and B:, hard
/// disk images elsewhere. Floppies without a DOS file system, as booter
/// games have, go in the floppy unit by number, as do those for a unit
/// that has a disk mounted by number.
fn mount_images(cpu: &mut Cpu, drive: u8, images: Vec<String>) -> Result<(), String> {
    let numbered = (drive < FLOPPY_DRIVES).then(|| numbered_drive(drive));
    match numbered {
        Some(numbered) if cpu.bus.disk.is_mounted(numbered) => mount_as(cpu, numbered, &images),
        Some(numbered) => mount_as(cpu, drive, &images).or_else(|e| mount_as(cpu, numbered, &images).map_err(|_| e)),
        None => mount_as(cpu, drive, &images),
    }
}

/// Mount `images` as `drive`, as MOUNT does.
fn mount_as(cpu: &mut Cpu, drive: u8, images: &[String]) -> Result<(), String> {
    let floppy = drive < FLOPPY_DRIVES || drive_number(drive).is_some_and(|n| n < FLOPPY_DRIVES);
    let kind = if floppy { "floppy" } else { "hdd" };
    let mut tokens = vec![drive_key(drive)];
    tokens.extend(images.iter().cloned());
    tokens.extend(["-t".to_string(), kind.to_string()]);
    let cwd = std::env::current_dir().unwrap_or_default();
    let home = crate::hostdirs::home_dir();
    let disk = &cpu.bus.disk;
    let locate = |path: &str| disk.resolve_path(path);
    let guest = cpu.actor == Actor::Guest;
    let _off = guest.then(|| disk.guard.off_other_shares());
    let paths = PathContext {
        base: &cwd,
        config_dir: cpu.bus.config_dir.as_deref(),
        home: home.as_deref(),
        locate: &locate,
        guard: guest.then_some(&disk.guard),
    };
    // Host paths as the host spells them (see MOUNT).
    let spec = match parse_dos_mount_tokens(&tokens, &paths)? {
        MountCmd::Mount(spec) => spec,
        _ => return Err("BOOT needs disk images".to_string()),
    };
    let spec = crate::command::check_mount(cpu, spec)?;
    if let [word] = images
        && let Some(e) = crate::os_images::not_a_disk(word, &spec.path)
    {
        return Err(e);
    }
    let replace = spec.path.is_file() && cpu.bus.disk.drive_kind(drive) != Some(DriveKind::Virtual);
    let mounted = cpu.bus.mount_drive(spec.drive, &spec.path, spec.opts.clone(), replace);
    mounted.map(|_| ()).map_err(|e| crate::command::not_mounted(cpu, &spec, e))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tokens(line: &str) -> Vec<String> {
        tokenize(line).unwrap()
    }

    #[test]
    fn boots_a_drive_or_images() {
        assert_eq!(parse(&tokens("-l C")), Ok(Request::Boot { drive: 2, images: vec![] }));
        assert_eq!(parse(&tokens("-lc:")), Ok(Request::Boot { drive: 2, images: vec![] }));
        assert_eq!(
            parse(&tokens("disk1.img disk2.img")),
            Ok(Request::Boot { drive: 0, images: vec!["disk1.img".into(), "disk2.img".into()] })
        );
        assert_eq!(parse(&tokens("")), Ok(Request::Help));
        assert_eq!(parse(&tokens("/?")), Ok(Request::Help));
        assert!(parse(&tokens("-l")).is_err());
        assert!(parse(&tokens("-x")).is_err());
    }
}
