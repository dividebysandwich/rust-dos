//! INT 21h AX=71xxh: the long file name functions that Windows 95 and 98
//! give the DOS calls of the programs they run, Windows 3.1 programs and
//! DOS boxes alike. They take and give long names; the 8.3 functions
//! they stand beside keep to 8.3 names.
//!
//! The built-in Windows has them while a Windows program runs
//! (`Win32::active`). At the DOS prompt the machine is plain MS-DOS,
//! which answers AX=7100h with CF set, as without Windows. Instalit's
//! setups (Shadow of the Horned Rat's) take a machine that runs Windows
//! 95 programs to have them and use nothing else for their files.

use crate::cpu::{Cpu, CpuFlags};
use crate::win32::convert;
use crate::win32::kernel32::path;
use crate::win32::object::{self, FindEntry, Kind};

/// The size of the find data 714Eh and 714Fh fill in: WIN32_FIND_DATA's,
/// its names in DOS's code page.
const FIND_DATA: usize = 318;
const FIND_NAME: u32 = 44;
const FIND_SHORT_NAME: u32 = 304;

/// The attributes a search finds only when asked for them.
const HIDDEN_SYSTEM_DIRECTORY: u32 = 0x16;
const DIRECTORY: u32 = 0x10;

/// 71A0h's file system flags: case is kept, names are stored in Unicode,
/// and these functions are there (FS_CASE_IS_PRESERVED,
/// FS_UNICODE_STORED_ON_DISK, FS_LFN_APIS), as VFAT's are.
const VFAT_FLAGS: u16 = 0x4006;
/// The longest name and path, NULs included, VFAT takes.
const MAX_NAME: u16 = 255;
const MAX_PATH: u16 = 260;

/// INT 21h AX=71xxh, AL the function.
pub(super) fn call(cpu: &mut Cpu) {
    if !cpu.bus.win32.active() {
        return unsupported(cpu);
    }
    // The calls make and find names as Windows 9x's VFAT does for a
    // long-name call (`DiskController::long_name_call`).
    let was = cpu.bus.disk.set_long_name_call(true);
    cpu.bus.disk.fold_dots(true);
    let al = cpu.get_al();
    match refused(cpu, al) {
        Some(code) => fail(cpu, code),
        None => run(cpu, al),
    }
    cpu.bus.disk.fold_dots(false);
    cpu.bus.disk.set_long_name_call(was);
}

fn run(cpu: &mut Cpu, al: u8) {
    match al {
        // Make, remove and change to a directory (DS:DX).
        0x39 | 0x3A => as_dos(cpu, al, 0),
        0x3B => change_directory(cpu),
        0x41 => delete(cpu),
        0x43 => attributes(cpu),
        0x47 => current_directory(cpu),
        0x4E => find_first(cpu),
        0x4F => find_next(cpu),
        // Rename DS:DX to ES:DI, as AH=56h.
        0x56 => as_dos(cpu, 0x56, 0),
        0x60 => true_name(cpu),
        // Extended open or create (DS:SI, BX, CX, DX), as AX=6C00h.
        0x6C | 0xA9 => as_dos(cpu, 0x6C, 0),
        0xA0 => volume_information(cpu),
        0xA1 => find_close(cpu),
        0xA6 => handle_information(cpu),
        0xA7 => time_conversion(cpu),
        _ => unsupported(cpu),
    }
}

/// The error of the call AL=`al` for a name it was given that Windows 98
/// SE looks no further into, as fixtures/probe-lfn-paths has it: no name, a
/// wildcard or a bad character in one, more folders up than there are, a
/// drive that isn't there, or a name on the network. A rename checks both
/// names for these before it looks for the file. 71A9h is the server's
/// open, taken as 716Ch: no probe ran it.
fn refused(cpu: &mut Cpu, al: u8) -> Option<u32> {
    let (ds, es) = (cpu.ds(), cpu.es());
    let (dx, si, di) = (cpu.dx(), cpu.si(), cpu.di());
    let mut search = false;
    let (seg, off) = match al {
        0x39 | 0x3A | 0x3B | 0x43 | 0x56 => (ds, dx),
        0x41 | 0x4E => {
            search = al == 0x4E || si != 0;
            (ds, dx)
        }
        0x60 | 0x6C | 0xA9 => (ds, si),
        _ => return None,
    };
    let folder_call = matches!(al, 0x39..=0x3B);
    // The error for the last part, and for a folder with a wildcard.
    let last = if folder_call { 3 } else { 2 };
    let wild_folder = if folder_call || search { 3 } else { 2 };
    let takes_wildcards = search || al == 0x60 && cpu.cx() as u8 == 0;
    let name = name_at(cpu, seg, off);
    if name.is_empty() {
        return Some(if matches!(al, 0x6C | 0xA9) { 2 } else { 3 });
    }
    if name.starts_with("\\\\") || name.starts_with("//") {
        return Some(match al {
            0x3B => 3,
            0x4E => 18,
            0x60 => 53,
            _ => 5,
        });
    }
    let of_name = |cpu: &Cpu, name: &str| {
        let error = path::first_refused(cpu, name, takes_wildcards)?;
        Some(match error {
            path::Refused::Last => last,
            path::Refused::WildFolder => wild_folder,
            path::Refused::Folder => 3,
        })
    };
    if let Some(code) = of_name(cpu, &name) {
        return Some(code);
    }
    if !on_a_drive(cpu, &name) {
        let wild = path::has_wildcards(&name);
        return Some(if wild { wild_folder } else { 3 });
    }
    let full = path::full_path(cpu, &path::dos_path(&name));
    let full = path::trim_slash(&full);
    let disk = &cpu.bus.disk;
    match al {
        // The 8.3 functions that do these (`as_dos`) answer otherwise for
        // a folder, the root, or a name that ends in dots.
        0x39 if disk.exists(full) => return Some(5),
        0x3A if path::is_root(full) => return Some(5),
        0x41 if !search && disk.is_directory(full) => return Some(2),
        0x6C | 0xA9 if disk.is_directory(full) => return Some(5),
        // With no action for a file that isn't there (DX).
        0x6C | 0xA9 if dx & 0xF0 == 0 && !disk.exists(full) => {
            return Some(path::not_found(cpu, full)).filter(|&error| error == 3);
        }
        0x56 => {}
        _ => return None,
    }
    let to = name_at(cpu, es, di);
    if to.is_empty() {
        return Some(3);
    }
    if let Some(code) = of_name(cpu, &to) {
        return Some(code);
    }
    if !on_a_drive(cpu, &to) {
        return Some(5);
    }
    if !cpu.bus.disk.exists(full) {
        return Some(path::not_found(cpu, full));
    }
    // A name that ends in dots is the folder they lead to.
    let last = to.rsplit(['\\', '/']).next().unwrap_or_default();
    let dots = last.bytes().all(|b| b == b'.');
    let to = path::full_path(cpu, &path::dos_path(&to));
    (dots && cpu.bus.disk.exists(path::trim_slash(&to))).then_some(5)
}

/// Whether the drive that `name` is on is there.
fn on_a_drive(cpu: &Cpu, name: &str) -> bool {
    let full = path::full_path(cpu, &path::dos_path(name));
    // A drive's letter can't be read off a name on the network.
    !full.starts_with("\\\\") && cpu.bus.disk.is_mounted(path::drive_of(&full))
}

/// AX=7100h and CF set: a function that isn't there.
fn unsupported(cpu: &mut Cpu) {
    cpu.set_ax(0x7100);
    cpu.set_cpu_flag(CpuFlags::CF, true);
}

fn fail(cpu: &mut Cpu, code: u32) {
    cpu.set_ax(code as u16);
    cpu.set_cpu_flag(CpuFlags::CF, true);
}

fn succeed(cpu: &mut Cpu) {
    cpu.set_cpu_flag(CpuFlags::CF, false);
}

/// Run the 8.3 function AH=`ah`, AL=`al` on the same registers, which
/// takes the long names as they are in a long-name call.
fn as_dos(cpu: &mut Cpu, ah: u8, al: u8) {
    cpu.set_ax(u16::from_be_bytes([ah, al]));
    super::int21::dispatch(cpu, ah);
}

/// The name at `seg:off`, in DOS's code page.
fn name_at(cpu: &mut Cpu, seg: u16, off: u16) -> String {
    let at = cpu.get_physical_addr(seg, off);
    let bytes = super::utils::read_asciiz_bytes(&mut cpu.bus, at);
    crate::dosstr::from_bytes(&bytes)
}

/// Write `text` and a NUL at `seg:off`, at most `size` bytes with it.
fn put_name(cpu: &mut Cpu, seg: u16, off: u16, text: &str, size: usize) {
    let mut bytes = crate::dosstr::to_bytes(text);
    bytes.truncate(size.saturating_sub(1));
    bytes.push(0);
    let at = cpu.get_physical_addr(seg, off) as u32;
    cpu.bus.guest_write_bytes(at, &bytes);
}

/// The full path of `path` with each name its long one, as 7160h CL=02h
/// gives it.
pub(crate) fn long_path(cpu: &Cpu, path: &str) -> String {
    let full = path::full_path(cpu, &path::dos_path(path));
    let mut parts = full.split('\\');
    let mut out = parts.next().unwrap_or_default().to_string();
    for part in parts {
        if part.is_empty() {
            continue;
        }
        let dir = format!("{out}\\");
        let names = cpu.bus.disk.long_names(&dir).unwrap_or_default();
        // By its 8.3 name or its long one in any case, or by the alias
        // DOSBox's rule gave it (`DiskController::old_alias_entry`): the
        // entry's own long name, as it is on the drive.
        let found = names
            .iter()
            .find(|(long, short)| {
                short.eq_ignore_ascii_case(part) || long.eq_ignore_ascii_case(part)
            })
            .cloned()
            .or_else(|| cpu.bus.disk.old_alias_entry(&dir, part));
        out.push('\\');
        out.push_str(found.as_ref().map_or(part, |(long, _)| long.as_str()));
    }
    if out.len() == 2 {
        out.push('\\');
    }
    out
}

/// 713Bh: change to the directory DS:DX, by its long or its short name,
/// as SetCurrentDirectoryA does. Its error is 3 for every name that is no
/// directory (fixtures/probe-lfn-paths). As AH=3Bh, it changes the directory of
/// the drive the name is on, and the current drive stays: "D:\SAVES"
/// from C: leaves C: current, where SetCurrentDirectoryA would go to D:.
fn change_directory(cpu: &mut Cpu) {
    let name = name_at(cpu, cpu.ds(), cpu.dx());
    let drive = cpu.bus.disk.get_current_drive();
    match path::go_to_directory(cpu, &name) {
        Ok(()) => {
            cpu.bus.disk.set_current_drive(drive);
            succeed(cpu)
        }
        Err(_) => fail(cpu, 0x03),
    }
}

/// 7141h: delete DS:DX. With SI=0 a file, as AH=41h deletes it; with
/// SI=1 every file its wildcards match whose attributes CL allows and
/// that has those CH requires.
fn delete(cpu: &mut Cpu) {
    if cpu.si() == 0 {
        return as_dos(cpu, 0x41, 0);
    }
    let name = path::dos_path(&name_at(cpu, cpu.ds(), cpu.dx()));
    let (allowed, required) = (cpu.cx() as u32 & 0xFF, cpu.cx() as u32 >> 8);
    let entries = match path::find_path(cpu, &name) {
        Ok(entries) => entries,
        Err(code) => return fail(cpu, code),
    };
    let full = path::full_path(cpu, &name);
    let dir = full
        .rsplit_once('\\')
        .map_or("", |(dir, _)| dir)
        .to_string();
    let mut deleted = false;
    for entry in entries
        .iter()
        .filter(|e| e.attributes & DIRECTORY == 0 && wanted(e, allowed, required))
    {
        let file = format!("{dir}\\{}", entry.name);
        // A program's file that a process has loaded stays (AH=41h).
        if crate::win32::kernel32::loaded_module(cpu, &file) {
            return fail(cpu, 0x05);
        }
        if let Err(code) = cpu.bus.disk.delete_file(&file) {
            return fail(cpu, code as u32);
        }
        deleted = true;
    }
    if deleted {
        succeed(cpu)
    } else {
        fail(cpu, 0x02)
    }
}

/// Whether a search with the attributes `allowed` and `required` finds
/// `entry`: hidden and system files and directories only when allowed,
/// and only those with every required attribute.
fn wanted(entry: &FindEntry, allowed: u32, required: u32) -> bool {
    entry.attributes & HIDDEN_SYSTEM_DIRECTORY & !allowed == 0
        && entry.attributes & required == required
}

/// 7143h: the attributes and times of the file DS:DX, by BL: 00h gets the
/// attributes in CX and 01h sets them, as AX=4300h and 4301h; 02h gets
/// its size, compressed as it is not, in DX:AX; 03h sets its last write
/// date and time (DI, CX) and 04h gets them; 05h and 07h set its last
/// access date and its creation time, which a FAT drive here doesn't
/// keep, and 06h and 08h get them as the last write's.
fn attributes(cpu: &mut Cpu) {
    let bl = cpu.bx() as u8;
    if bl <= 1 {
        return as_dos(cpu, 0x43, bl);
    }
    let name = name_at(cpu, cpu.ds(), cpu.dx());
    let full = path::full_path(cpu, &path::dos_path(&name));
    if bl == 3 {
        let (time, date) = (cpu.cx(), cpu.di());
        let psp = cpu.current_psp;
        let disk = &mut cpu.bus.disk;
        let result = disk.open_file(&full, 0x01, psp).and_then(|sft| {
            let set = disk.set_file_time(sft, time, date);
            disk.close_file(sft);
            set
        });
        return match result {
            Ok(()) => succeed(cpu),
            Err(code) => fail(cpu, code as u32),
        };
    }
    let entry = match path::find_path(cpu, &full) {
        Ok(mut entries) if entries.len() == 1 => entries.remove(0),
        Ok(_) => return fail(cpu, 0x02),
        Err(code) => return fail(cpu, code),
    };
    match bl {
        2 => {
            cpu.set_ax(entry.size as u16);
            cpu.set_dx((entry.size >> 16) as u16);
        }
        4 => {
            cpu.set_cx(entry.time);
            cpu.set_di(entry.date);
        }
        5 | 7 => {}
        6 => cpu.set_di(entry.date),
        8 => {
            cpu.set_cx(entry.time);
            cpu.set_di(entry.date);
            cpu.set_si(0);
        }
        _ => return fail(cpu, 0x01),
    }
    succeed(cpu)
}

/// 7147h: drive DL's current directory (0 the current drive), with long
/// names and no drive or first backslash, to DS:SI.
fn current_directory(cpu: &mut Cpu) {
    let drive = match cpu.get_dl() {
        0 => cpu.bus.disk.get_current_drive(),
        n => n - 1,
    };
    if !cpu.bus.disk.is_mounted(drive) {
        return fail(cpu, 0x0F);
    }
    let dir = path::current_directory(cpu, drive);
    let long = long_path(cpu, &dir);
    let rest = long.get(3..).unwrap_or("").to_string();
    put_name(cpu, cpu.ds(), cpu.si(), &rest, MAX_PATH as usize);
    succeed(cpu)
}

/// Write `entry` as the find data at ES:DI, its times as FILETIMEs or,
/// with SI=1, as DOS's time and date in the low double word.
fn put_find_data(cpu: &mut Cpu, entry: &FindEntry) {
    let at = cpu.get_physical_addr(cpu.es(), cpu.di()) as u32;
    let mut data = vec![0u8; FIND_DATA];
    data[0..4].copy_from_slice(&entry.attributes.to_le_bytes());
    let time = if cpu.si() == 1 {
        u64::from(entry.time) | u64::from(entry.date) << 16
    } else {
        convert::dos_to_ticks(entry.date, entry.time).unwrap_or(0)
    };
    for i in 0..3 {
        data[4 + 8 * i..12 + 8 * i].copy_from_slice(&time.to_le_bytes());
    }
    data[32..36].copy_from_slice(&entry.size.to_le_bytes());
    let mut name = crate::dosstr::to_bytes(&entry.name);
    name.truncate(MAX_NAME as usize);
    let at_name = FIND_NAME as usize;
    data[at_name..at_name + name.len()].copy_from_slice(&name);
    let mut short = crate::dosstr::to_bytes(&entry.short);
    short.truncate(13);
    let at_short = FIND_SHORT_NAME as usize;
    data[at_short..at_short + short.len()].copy_from_slice(&short);
    cpu.bus.guest_write_bytes(at, &data);
}

/// 714Eh: the first entry the name DS:DX matches whose attributes CL
/// allows and that has those CH requires, to the find data at ES:DI;
/// AX the search's handle for 714Fh and 71A1h, CX 0 (every name came
/// over from Unicode).
fn find_first(cpu: &mut Cpu) {
    // As FindFirstFileA takes it (`path_arg`), as the other calls here do.
    let name = path::dos_path(&name_at(cpu, cpu.ds(), cpu.dx()));
    let (allowed, required) = (cpu.cx() as u32 & 0xFF, cpu.cx() as u32 >> 8);
    let found = path::find_path(cpu, &name);
    cpu.bus.log_listing_notes();
    let mut entries: Vec<FindEntry> = match found {
        Ok(entries) => entries
            .into_iter()
            .filter(|e| wanted(e, allowed, required))
            .collect(),
        Err(code) => return fail(cpu, code),
    };
    if entries.is_empty() {
        return fail(cpu, 0x12);
    }
    let first = entries.remove(0);
    put_find_data(cpu, &first);
    let handle = object::create(cpu, Kind::Find { entries }, None);
    cpu.set_ax(handle as u16);
    cpu.set_cx(0);
    succeed(cpu)
}

/// The entries left of the search BX, or None when BX isn't one.
fn search(cpu: &mut Cpu) -> Option<&mut Vec<FindEntry>> {
    let id = object::resolve(cpu, cpu.bx() as u32)?;
    match object::objects(cpu).get_mut(id) {
        Some(object::Object {
            kind: Kind::Find { entries },
            ..
        }) => Some(entries),
        _ => None,
    }
}

/// 714Fh: the next entry of the search BX to the find data at ES:DI, or
/// error 12h when there are no more.
fn find_next(cpu: &mut Cpu) {
    let next = match search(cpu) {
        None => return fail(cpu, 0x06),
        Some(entries) if entries.is_empty() => return fail(cpu, 0x12),
        Some(entries) => entries.remove(0),
    };
    put_find_data(cpu, &next);
    cpu.set_cx(0);
    succeed(cpu)
}

/// 71A1h: the search BX ends.
fn find_close(cpu: &mut Cpu) {
    if search(cpu).is_none() {
        return fail(cpu, 0x06);
    }
    object::close(cpu, cpu.bx() as u32);
    succeed(cpu)
}

/// 7160h: the full path of DS:SI to ES:DI, by CL: 00h as it is named,
/// 01h with each name its 8.3 one, 02h with each its long one. 01h and
/// 02h read the names on the drive, so they fail with error 3 for a name
/// that isn't there (fixtures/probe-lfn-paths). Instalit's setups keep a
/// string as it is when 01h fails for it: a program item's name
/// ("Uninstall") is no path.
fn true_name(cpu: &mut Cpu) {
    let name = name_at(cpu, cpu.ds(), cpu.si());
    let full = path::full_path(cpu, &path::dos_path(&name));
    if matches!(cpu.cx() as u8, 1 | 2) && !cpu.bus.disk.exists(path::trim_slash(&full)) {
        return fail(cpu, 0x03);
    }
    let out = match cpu.cx() as u8 {
        0 => full,
        1 => path::short_path(cpu, &full),
        2 => long_path(cpu, &full),
        _ => return fail(cpu, 0x01),
    };
    put_name(cpu, cpu.es(), cpu.di(), &out, MAX_PATH as usize);
    succeed(cpu)
}

/// 71A0h: the file system of the root DS:DX: its name to ES:DI (CX
/// bytes), its flags in BX, the longest name in CX and path in DX.
fn volume_information(cpu: &mut Cpu) {
    let root = name_at(cpu, cpu.ds(), cpu.dx());
    let drive = match root.as_bytes() {
        [d, b':', ..] if d.is_ascii_alphabetic() => d.to_ascii_uppercase() - b'A',
        _ => cpu.bus.disk.get_current_drive(),
    };
    let Some(kind) = cpu.bus.disk.drive_kind(drive) else {
        return fail(cpu, 0x0F);
    };
    let name = if kind == crate::disk::DriveKind::CdRom {
        "CDFS"
    } else {
        "FAT"
    };
    let size = cpu.cx() as usize;
    if size > 0 {
        put_name(cpu, cpu.es(), cpu.di(), name, size);
    }
    cpu.set_bx(VFAT_FLAGS);
    cpu.set_cx(MAX_NAME);
    cpu.set_dx(MAX_PATH);
    succeed(cpu)
}

/// 71A6h: BY_HANDLE_FILE_INFORMATION of the file handle BX to DS:DX:
/// its attributes, times, size and one link. The volume's serial number
/// and the file's index are 0.
fn handle_information(cpu: &mut Cpu) {
    let Some(sft) = super::int21::file_of(cpu, cpu.bx()) else {
        return fail(cpu, 0x06);
    };
    let disk = &cpu.bus.disk;
    let (Ok((time, date)), Some(size)) = (disk.file_time(sft), disk.file_size(sft)) else {
        return fail(cpu, 0x06);
    };
    let ticks = convert::dos_to_ticks(date, time).unwrap_or(0);
    let mut data = [0u8; 52];
    data[0..4].copy_from_slice(&0x20u32.to_le_bytes());
    for i in 0..3 {
        data[4 + 8 * i..12 + 8 * i].copy_from_slice(&ticks.to_le_bytes());
    }
    data[36..40].copy_from_slice(&size.to_le_bytes());
    data[40..44].copy_from_slice(&1u32.to_le_bytes());
    let at = cpu.get_physical_addr(cpu.ds(), cpu.dx()) as u32;
    cpu.bus.guest_write_bytes(at, &data);
    succeed(cpu)
}

/// 71A7h: BL=00h turns the FILETIME at DS:SI into DOS's time (CX), date
/// (DX) and hundredths of seconds (BH); BL=01h turns those into a
/// FILETIME at ES:DI.
fn time_conversion(cpu: &mut Cpu) {
    match cpu.bx() as u8 {
        0 => {
            let at = cpu.get_physical_addr(cpu.ds(), cpu.si()) as u32;
            let low = cpu.bus.guest_read_32(at) as u64;
            let ticks = low | (cpu.bus.guest_read_32(at + 4) as u64) << 32;
            let Some((date, time)) = convert::ticks_to_dos(ticks) else {
                return fail(cpu, 0x01);
            };
            // The odd second DOS's time leaves out, in hundredths.
            let hundredths = (ticks / 100_000 % 200) as u16;
            cpu.set_cx(time);
            cpu.set_dx(date);
            cpu.set_bx(hundredths << 8 | (cpu.bx() & 0xFF));
        }
        1 => {
            let Some(ticks) = convert::dos_to_ticks(cpu.dx(), cpu.cx()) else {
                return fail(cpu, 0x01);
            };
            let ticks = ticks + u64::from(cpu.bx() >> 8) * 100_000;
            let at = cpu.get_physical_addr(cpu.es(), cpu.di()) as u32;
            cpu.bus.guest_write_bytes(at, &ticks.to_le_bytes());
        }
        _ => return fail(cpu, 0x01),
    }
    succeed(cpu)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    const NAME: u16 = 0x100;
    const OTHER: u16 = 0x300;
    const BUFFER: u16 = 0x500;
    const F: &str = r"C:\WP\DIR\F.TXT";
    const N: &str = r"C:\WP\DIR\N";

    /// The error of the call AX with BX, CX, DX, SI and DI, or -1.
    fn long(cpu: &mut Cpu, ax: u16, regs: [u16; 5]) -> i32 {
        cpu.set_ax(ax);
        let [bx, cx, dx, si, di] = regs;
        cpu.set_bx(bx);
        cpu.set_cx(cx);
        cpu.set_dx(dx);
        cpu.set_si(si);
        cpu.set_di(di);
        call(cpu);
        match cpu.get_cpu_flag(CpuFlags::CF) {
            true => i32::from(cpu.ax()),
            false => -1,
        }
    }

    fn put(cpu: &mut Cpu, at: u16, name: &str) {
        put_name(cpu, cpu.ds(), at, name, 260);
    }

    /// A call that takes its name in DS:DX.
    fn named(cpu: &mut Cpu, ax: u16, name: &str) -> i32 {
        put(cpu, NAME, name);
        long(cpu, ax, [0, 0, NAME, 0, 0])
    }

    fn open(cpu: &mut Cpu, name: &str, action: u16) -> i32 {
        put(cpu, NAME, name);
        let mode = if action == 1 { 0 } else { 2 };
        let error = long(cpu, 0x716C, [mode, 0, action, NAME, 0]);
        if error == -1 {
            cpu.set_bx(cpu.ax());
            cpu.set_ax(0x3E00);
            super::super::int21::dispatch(cpu, 0x3E);
        }
        error
    }

    fn rename(cpu: &mut Cpu, from: &str, to: &str) -> i32 {
        put(cpu, NAME, from);
        put(cpu, OTHER, to);
        long(cpu, 0x7156, [0, 0, NAME, 0, OTHER])
    }

    /// `lfnp.c`'s `one`: what it logs for a path.
    fn answers(cpu: &mut Cpu, path: &str) -> Vec<String> {
        let there = |cpu: &mut Cpu, name: &str| named(cpu, 0x7143, name);
        let make_f = |cpu: &mut Cpu| open(cpu, F, 0x12);
        let mut log = vec![format!("attributes {}", there(cpu, path))];
        put(cpu, NAME, path);
        let found = long(cpu, 0x714E, [0, 0x37, NAME, 1, BUFFER]);
        let mut name = String::new();
        if found == -1 {
            name = name_at(cpu, cpu.ds(), BUFFER + FIND_NAME as u16);
            let search = cpu.ax();
            long(cpu, 0x71A1, [search, 0, 0, 0, 0]);
        }
        log.push(format!("find {found} {name}"));
        for cl in 0..3 {
            put(cpu, NAME, path);
            let error = long(cpu, 0x7160, [0, cl, 0, NAME, BUFFER]);
            let full = match error {
                -1 => name_at(cpu, cpu.ds(), BUFFER),
                _ => String::new(),
            };
            log.push(format!("name {cl}: {error} {full}"));
        }
        log.push(format!("open {}", open(cpu, path, 1)));
        let error = open(cpu, path, 0x10);
        log.push(format!("create {error}, {N} {}", there(cpu, N)));
        named(cpu, 0x7141, N);
        let error = named(cpu, 0x7139, path);
        log.push(format!("mkdir {error}, {N} {}", there(cpu, N)));
        log.push(format!("rmdir {}", named(cpu, 0x713A, path)));
        named(cpu, 0x713A, N);
        named(cpu, 0x713B, r"C:\WP\DIR\SUB");
        let error = named(cpu, 0x713B, path);
        long(cpu, 0x7147, [0, 0, 0, BUFFER, 0]);
        let here = name_at(cpu, cpu.ds(), BUFFER);
        log.push(format!("chdir {error}, now {here}"));
        named(cpu, 0x713B, "C:\\");
        for wild in 0..2 {
            put(cpu, NAME, path);
            let error = long(cpu, 0x7141, [0, 0x27, NAME, wild, 0]);
            log.push(format!("delete {wild}: {error}, {F} {}", there(cpu, F)));
            make_f(cpu);
        }
        if ![r"C:\WP\DIR", r"C:\WP\DIR\NONE\.."].contains(&path) && !path.contains("...") {
            let error = rename(cpu, path, N);
            log.push(format!("rename {error}, {N} {}", there(cpu, N)));
            named(cpu, 0x7141, N);
            make_f(cpu);
            let error = rename(cpu, F, path);
            log.push(format!("rename to {error}, {F} {}", there(cpu, F)));
            named(cpu, 0x7141, N);
            named(cpu, 0x7141, r"C:\WP\DIR\NONE.TXT");
            make_f(cpu);
        }
        log
    }

    /// Every answer of Windows 98 SE's DOS box for paths with "...", "..",
    /// wildcards, bad characters and a missing drive
    /// (fixtures/probe-lfn-paths).
    #[test]
    fn the_calls_answer_odd_paths_as_windows_98_se_does() {
        const LOG: &str =
            include_str!("../../fixtures/probe-lfn-paths/results-win98se-86box.txt");
        let dir = crate::test_dir::path("lfn-odd-paths");
        fs::create_dir_all(dir.join("WP/DIR/SUB")).unwrap();
        fs::write(dir.join("WP/DIR/F.TXT"), "x").unwrap();
        let mut cpu = Cpu::new(dir);
        cpu.bus.win32.enabled = true;
        cpu.bus.win32.processes.push(Default::default());
        cpu.set_ds(0x3000);
        cpu.set_es(0x3000);
        let mut wrong = Vec::new();
        // The names on their own come first, then pairs and values.
        let (names, others) = LOG.split_once("pair ").unwrap();
        for paths in names.split("path ").skip(1) {
            let mut lines = paths.lines().map(str::trim);
            let path = lines.next().unwrap_or_default();
            let expected: Vec<&str> = lines.collect();
            let got = answers(&mut cpu, path);
            assert_eq!(got.len(), expected.len(), "{path}");
            for (got, expected) in got.iter().zip(expected) {
                if got.trim() != expected {
                    wrong.push(format!("{path}: {got}, on Windows {expected}"));
                }
            }
        }
        for line in format!("pair {others}").lines() {
            let got = if let Some(pair) = line.strip_prefix("pair ") {
                let (names, _) = pair.rsplit_once(": ").unwrap();
                let (from, to) = names.split_once(", ").unwrap();
                let error = rename(&mut cpu, from, to);
                let there = named(&mut cpu, 0x7143, F);
                named(&mut cpu, 0x7141, N);
                open(&mut cpu, F, 0x12);
                format!("pair {from}, {to}: {error}, {F} {there}")
            } else if let Some(values) = line.strip_prefix("values ") {
                let (name, _) = values.rsplit_once(": ").unwrap();
                let got = [1, 2, 4, 6].map(|bl| {
                    put(&mut cpu, NAME, name);
                    long(&mut cpu, 0x7143, [bl, 0x20, NAME, 0, 0]).to_string()
                });
                format!("values {name}: {}", got.join(" "))
            } else {
                continue;
            };
            if got != line {
                wrong.push(format!("{got}, on Windows {line}"));
            }
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }
}
