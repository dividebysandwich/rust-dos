//! Drives: which there are and their kinds, from DOS's, and their free
//! space as the built-in Windows sees it.

use super::path::{ERROR_FILE_NOT_FOUND, ERROR_INVALID_NAME, put_string};
use super::{
    ERROR_ACCESS_DENIED, ERROR_INSUFFICIENT_BUFFER, ERROR_INVALID_DRIVE, ERROR_PATH_NOT_FOUND,
    FALSE, TRUE, set_error, string_at,
};
use crate::cdrom::iso9660::LongNames;
use crate::cpu::Cpu;
use crate::disk::{DriveKind, LASTDRIVE, drive_letter, old_space};

/// GetDriveType's answers.
const DRIVE_NO_ROOT_DIR: u32 = 1;
const DRIVE_REMOVABLE: u32 = 2;
const DRIVE_FIXED: u32 = 3;
const DRIVE_CDROM: u32 = 5;

const ERROR_BAD_PATHNAME: u32 = 161;

/// The drives a Windows program sees (0 for A:), in order: those there
/// are, but not rust-dos's own drives held in memory
/// (`windows_drive_kind`).
pub(crate) fn drives(cpu: &Cpu) -> impl Iterator<Item = u8> + '_ {
    (0..LASTDRIVE).filter(|&d| cpu.bus.disk.windows_drive_kind(d).is_some())
}

/// A bit for each drive there is, A: the lowest.
pub(super) fn get_logical_drives(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(drives(cpu).fold(0, |bits, d| bits | 1 << d))
}

/// GetLogicalDriveStringsA: the root directory of each drive there is
/// ("A:\", "C:\"), each ending in a NUL and the list in one more, at
/// `args[1]`, and the list's length without that last NUL. If the list
/// doesn't fit in `args[0]` bytes, nothing is written and the size it
/// needs, the last NUL counted, is the answer.
pub(super) fn get_logical_drive_strings(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let list: String = drives(cpu)
        .map(|d| format!("{}:\\\0", drive_letter(d)))
        .collect();
    put_string(cpu, args[1], args[0], &list)
}

/// The drive (0 for A:) of the root directory `at` names, for
/// SetVolumeLabelA, which no probe has asked about relative paths:
/// "C:\", "C:" or "C:/", or the current drive's with NULL, "\" or "/".
/// Err if it names no root directory, and None if a page isn't there.
fn root(cpu: &mut Cpu, at: u32) -> Option<Result<u8, ()>> {
    if at == 0 {
        return Some(Ok(cpu.bus.disk.get_current_drive()));
    }
    let path = string_at(cpu, at)?;
    let bytes = path.as_bytes();
    Some(match bytes {
        [b'\\' | b'/'] => Ok(cpu.bus.disk.get_current_drive()),
        [letter, b':', rest @ ..]
            if letter.is_ascii_alphabetic() && matches!(rest, [] | [b'\\' | b'/']) =>
        {
            Ok(letter.to_ascii_uppercase() - b'A')
        }
        _ => Err(()),
    })
}

/// GetDriveTypeA: the kind of the drive whose root directory `args[0]`
/// names, as Windows 98 SE answers it
/// (`fixtures/probe-get-drive-type-paths` and
/// `fixtures/probe-get-drive-type-letter`). The path is resolved as
/// GetFullPathNameA resolves it (`resolved_root`), and names a root when
/// that leaves no folder: "C:\", "C:/", "\" and NULL, but also "C:\PRB\..",
/// "..\.." from C:\WINDOWS\SYSTEM, or "C:", "C:." and "." while the current
/// directory is a root. A drive other than the current one counts from its
/// root, as if a Win32 process on Windows 98 kept one current directory.
/// Final Fantasy VIII looks for its CD by asking about "c:", "d:" and on,
/// from its own folder on C:. A folder or a file, even one that is there,
/// are DRIVE_NO_ROOT_DIR, as are two separators at the start ("C:\\"),
/// drives that aren't there and rust-dos's own drives held in memory
/// (`windows_drive_kind`). An empty name later in the path is a level that
/// ".." takes off (`names_root`), so "..\\" from C:\PRB is the root. An
/// empty string, and a colon after a character that isn't a letter ("1:\",
/// "?:\", "1:"), set ERROR_BAD_PATHNAME; other strings that name no root,
/// such as "?", "1" or "/WINDOWS", leave the last error as it was. The root
/// of a hard disk sets ERROR_FILE_NOT_FOUND, though it answers DRIVE_FIXED.
pub(super) fn get_drive_type(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let drive = match resolved_root(cpu, args[0])? {
        Ok(drive) => drive,
        Err(NoRoot::BadPathname) => {
            set_error(cpu, ERROR_BAD_PATHNAME);
            return Some(DRIVE_NO_ROOT_DIR);
        }
        Err(NoRoot::Other) => return Some(DRIVE_NO_ROOT_DIR),
    };
    Some(match cpu.bus.disk.windows_drive_kind(drive) {
        // A drive that isn't there, or one of rust-dos's own drives held
        // in memory, which windows_drive_kind never gives.
        None | Some(DriveKind::Virtual) => DRIVE_NO_ROOT_DIR,
        Some(DriveKind::Floppy) => DRIVE_REMOVABLE,
        Some(DriveKind::HardDisk) => {
            set_error(cpu, ERROR_FILE_NOT_FOUND);
            DRIVE_FIXED
        }
        Some(DriveKind::CdRom) => DRIVE_CDROM,
    })
}

/// Why a path names no root directory: an empty string or a colon after a
/// character that isn't a letter (`BadPathname`), or anything else.
enum NoRoot {
    BadPathname,
    Other,
}

/// The drive (0 for A:) of the root directory the path `at` names, as
/// GetDriveTypeA, GetDiskFreeSpaceA and GetVolumeInformationA resolve it
/// on Windows 98 SE (`fixtures/probe-get-drive-type-letter`), the
/// current drive's for NULL; None if a page isn't there.
fn resolved_root(cpu: &mut Cpu, at: u32) -> Option<Result<u8, NoRoot>> {
    let current = cpu.bus.disk.get_current_drive();
    if at == 0 {
        return Some(Ok(current));
    }
    let path = string_at(cpu, at)?;
    let (drive, rest) = match path.as_bytes() {
        [] => return Some(Err(NoRoot::BadPathname)),
        [first, b':', ..] if !first.is_ascii_alphabetic() => {
            return Some(Err(NoRoot::BadPathname));
        }
        [letter, b':', ..] => (letter.to_ascii_uppercase() - b'A', &path[2..]),
        _ => (current, path.as_str()),
    };
    Some(if names_root(cpu, drive == current, rest) {
        Ok(drive)
    } else {
        Err(NoRoot::Other)
    })
}

/// Whether `rest`, a path after its drive, resolves to the drive's root as
/// Windows 98 SE's GetFullPathNameA resolves it, which rust-dos's
/// `full_path` doesn't follow yet (#4092): from the root if it starts with
/// one separator, else from the current directory if the drive is the
/// `current` one, else from the root. Two separators at its start name no
/// root. "." stays, and ".." takes off the last name and stops at the root.
/// An empty name between two separators is a level that names no folder:
/// ".." takes it off, so "C:\WINDOWS\\.." is C:\WINDOWS and
/// "C:\WINDOWS\..\\" the root. The probe asked only about an empty name
/// just before ".." or at the end; one before a folder's name, or several
/// in a row, is taken as a level too, unprobed.
fn names_root(cpu: &Cpu, current: bool, rest: &str) -> bool {
    let sep = |c: char| c == '\\' || c == '/';
    // The levels below the root: true for a folder's name, false for an
    // empty one.
    let mut levels: Vec<bool> = Vec::new();
    let rest = match rest.strip_prefix(sep) {
        Some(rest) if rest.starts_with(sep) => return false,
        Some(rest) => rest,
        None => {
            if current {
                let dir = cpu.bus.disk.get_current_directory();
                levels.extend(dir.split('\\').filter(|d| !d.is_empty()).map(|_| true));
            }
            rest
        }
    };
    let rest = rest.strip_suffix(sep).unwrap_or(rest);
    if !rest.is_empty() {
        for name in rest.split(sep) {
            match name {
                "." => {}
                ".." => {
                    levels.pop();
                }
                name => levels.push(!name.is_empty()),
            }
        }
    }
    !levels.contains(&true)
}

/// The free space of the root directory `args[0]` names: sectors per
/// cluster, bytes per sector, free and total clusters, of the drive as the
/// built-in Windows sees it (`windows_free_space`), in larger clusters
/// past 65535 and below 2 GB in all (`old_space`), as Windows 95 and 98
/// give them. The path names a root as for GetDriveTypeA
/// (`resolved_root`); one that doesn't fails with ERROR_INVALID_NAME, as
/// on Windows 98 SE (`fixtures/probe-get-drive-type-letter`). The root of
/// a drive that isn't there fails with ERROR_INVALID_DRIVE, which no
/// probe has checked.
pub(super) fn get_disk_free_space(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Ok(drive) = resolved_root(cpu, args[0])? else {
        set_error(cpu, ERROR_INVALID_NAME);
        return Some(FALSE);
    };
    let Some((sectors, free, bytes, total)) = free_space(cpu, drive) else {
        set_error(cpu, ERROR_INVALID_DRIVE);
        return Some(FALSE);
    };
    for (at, value) in args[1..].iter().zip([sectors, bytes, free, total]) {
        if *at != 0 {
            cpu.bus.guest_write_32(*at, value);
        }
    }
    Some(TRUE)
}

/// What GetDiskFreeSpaceA gives for `drive` (0 for A:): sectors per
/// cluster, free clusters, bytes per sector and total clusters, or None
/// for a drive that a Windows program doesn't see
/// (`windows_drive_kind`). MSVCRT's _getdiskfree gives the same.
pub(crate) fn free_space(cpu: &Cpu, drive: u8) -> Option<(u32, u32, u32, u32)> {
    cpu.bus.disk.windows_drive_kind(drive)?;
    let (spc, free, bps, total) = cpu.bus.disk.windows_free_space(drive + 1).ok()?;
    let (spc, free, bps, total) = old_space(spc, free, bps, total);
    Some((spc.into(), free.into(), bps.into(), total.into()))
}

/// File system flags: FS_CASE_IS_PRESERVED, FS_UNICODE_STORED_ON_DISK and
/// FS_LFN_APIS.
const CASE: u32 = 0x2;
const UNICODE: u32 = 0x4;
const LFN: u32 = 0x4000;

/// The file system of `drive`, of `kind`: its name, its flags and its
/// longest name, as GetVolumeInformationA and INT 21h AX=71A0h give them
/// (`fixtures/probe-cd-volume`). Storm's CD check in Diablo wants
/// FS_UNICODE_STORED_ON_DISK clear for its disc, which has only ISO 9660
/// names. A folder mounted as a CD has the host's long names, and gives
/// what a Joliet disc does.
pub(crate) fn file_system(
    disk: &crate::disk::DiskController,
    drive: u8,
    kind: DriveKind,
) -> (&'static str, u32, u32) {
    match kind {
        DriveKind::CdRom => match disk.cd_long_names(drive) {
            Some(LongNames::Primary) => ("CDFS", LFN, 221),
            Some(LongNames::Udf) => ("UDF", LFN | UNICODE, 255),
            Some(LongNames::Joliet) | None => ("CDFS", LFN | UNICODE, 110),
        },
        _ if disk.layout(drive).is_some_and(|l| l.fat32.is_some()) => {
            ("FAT32", LFN | UNICODE | CASE, 255)
        }
        _ => ("FAT", LFN | UNICODE | CASE, 255),
    }
}

/// GetVolumeInformationA: the volume of the root directory `args[0]` names.
/// Its label (`args[1]`, `args[2]` bytes), serial number (`args[3]`),
/// longest name (`args[4]`), file system flags (`args[5]`) and file
/// system's name (`args[6]`, `args[7]` bytes), each only where its pointer
/// isn't NULL. The label is a CD image's own, as Windows 98's CDFS gives
/// it, and DOS's for the other drives (`win32_volume_label`); the serial
/// number is the disk or CD image's, or for the other drives the one DOS
/// and GetFileInformationByHandle give (`VOLUME_SERIAL` plus the drive).
/// What a CD gives is from `fixtures/probe-cd-volume`. The file system is
/// "FAT32" for a FAT32 image, as Windows 98 names it, and "FAT" for the
/// other disks. The path names a root as for GetDriveTypeA
/// (`resolved_root`); one that doesn't fails with ERROR_BAD_PATHNAME, and a
/// hard disk's root sets ERROR_FILE_NOT_FOUND though it succeeds, as on
/// Windows 98 SE (`fixtures/probe-get-drive-type-letter`). The root of a
/// drive that isn't there fails with ERROR_INVALID_DRIVE, which no probe
/// has checked.
pub(super) fn get_volume_information(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Ok(drive) = resolved_root(cpu, args[0])? else {
        set_error(cpu, ERROR_BAD_PATHNAME);
        return Some(FALSE);
    };
    let Some(kind) = cpu.bus.disk.windows_drive_kind(drive) else {
        set_error(cpu, ERROR_INVALID_DRIVE);
        return Some(FALSE);
    };
    let label = cpu.bus.disk.win32_volume_label(drive).unwrap_or_default();
    let serial = cpu
        .bus
        .disk
        .volume_serial(drive)
        .unwrap_or(crate::interrupts::int21::VOLUME_SERIAL + drive as u32);
    let (fs, flags, longest) = file_system(&cpu.bus.disk, drive, kind);
    for (at, size, s) in [(args[1], args[2], label.as_str()), (args[6], args[7], fs)] {
        // put_string gives the size it needs, NUL included, when the
        // buffer is too small, and the length it wrote otherwise.
        if at != 0 && put_string(cpu, at, size, s)? >= size {
            set_error(cpu, ERROR_INSUFFICIENT_BUFFER);
            return Some(FALSE);
        }
    }
    for (at, value) in [(args[3], serial), (args[4], longest), (args[5], flags)] {
        if at != 0 {
            cpu.bus.guest_write_32(at, value);
        }
    }
    if kind == DriveKind::HardDisk {
        set_error(cpu, ERROR_FILE_NOT_FOUND);
    }
    Some(TRUE)
}

/// SetVolumeLabel's error for a disk that can't be written.
const ERROR_WRITE_PROTECT: u32 = 19;

/// The characters a FAT volume label can't hold, besides the control
/// characters: those a short file name can't, and the dot.
const LABEL_INVALID: &[u8] = b"\"*+,./:;<=>?[\\]|";

/// SetVolumeLabelA: give the volume of the root directory `args[0]`
/// names the label `args[1]`, upper-cased, or take its label away with
/// NULL or "". A label holds at most 11 characters, a byte each, and
/// none of `LABEL_INVALID`: another fails with ERROR_INVALID_NAME. Its
/// trailing spaces go, as a FAT disk pads a label with spaces and gives
/// it back without them. A CD's label can't change, which fails with
/// ERROR_ACCESS_DENIED, and a read-only disk's fails with
/// ERROR_WRITE_PROTECT. Installers call it with the root directory as
/// the label too, to tell a drive with a disk in it (any error) from one
/// without (ERROR_NOT_READY). The new label is the one DOS and
/// GetVolumeInformationA give until another disk goes in or the drive
/// is mounted again, and a state keeps it: a disk image's root
/// directory doesn't get it.
pub(super) fn set_volume_label(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let drive = match root(cpu, args[0])? {
        Ok(drive) => drive,
        Err(()) => {
            set_error(cpu, ERROR_PATH_NOT_FOUND);
            return Some(FALSE);
        }
    };
    let Some(kind) = cpu.bus.disk.windows_drive_kind(drive) else {
        set_error(cpu, ERROR_INVALID_DRIVE);
        return Some(FALSE);
    };
    let label = match args[1] {
        0 => String::new(),
        at => string_at(cpu, at)?,
    };
    let error = if kind == DriveKind::CdRom {
        Some(ERROR_ACCESS_DENIED)
    } else if label.chars().count() > 11
        || label
            .bytes()
            .any(|b| b < 0x20 || LABEL_INVALID.contains(&b))
    {
        Some(ERROR_INVALID_NAME)
    } else if !cpu.bus.disk.is_writable(drive) {
        Some(ERROR_WRITE_PROTECT)
    } else {
        None
    };
    if let Some(error) = error {
        set_error(cpu, error);
        return Some(FALSE);
    }
    let label = label.trim_end_matches(' ').to_ascii_uppercase();
    cpu.bus.disk.set_volume_label(drive, &label);
    Some(TRUE)
}
