//! What a program couldn't do with a file: a line in the log, with the
//! file's full path and the reason, and a hint for the player when the
//! program then gives up.
//!
//! A game that can't make its saved game often says no more than "Cannot
//! create save game", and ends. The hint says which file it was, and
//! whether its folder is missing or the drive can't be written to. Many
//! programs try files that aren't there and go on, so only a file that
//! couldn't be made or written counts, and only if the program shows an
//! error box or ends shortly after. The hint changes nothing that the
//! program sees.

use std::fmt::Write;

use crate::cpu::Cpu;
use crate::disk::{DiskController, DriveKind};

/// How long after the failure an error box or the program's end counts as
/// due to it, in emulated nanoseconds. The time that a message box is open
/// in between doesn't count.
const SOON: u64 = 5_000_000_000;

/// What the program asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Asked {
    /// To open a file that is there: to read it, or to write to it too.
    Read,
    Write,
    /// To make a file, or to empty the one there.
    Create,
    /// To write to a file that is open.
    WriteTo,
    Delete,
    /// The file as it is named, or the new name.
    Rename,
    RenameTo,
    Copy,
    MakeFolder,
    RemoveFolder,
}

impl Asked {
    /// As the log has it, before the path.
    fn text(self) -> &'static str {
        match self {
            Asked::Read => "open",
            Asked::Write => "open for writing",
            Asked::Create => "create",
            Asked::WriteTo => "write to",
            Asked::Delete => "delete",
            Asked::Rename => "rename",
            Asked::RenameTo => "rename a file to",
            Asked::Copy => "copy",
            Asked::MakeFolder => "make the folder",
            Asked::RemoveFolder => "remove the folder",
        }
    }
}

/// Why it failed, where that is known.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Reason {
    /// This folder on the way isn't there, and this one is a file.
    NoFolder(String),
    NotAFolder(String),
    NoDrive(char),
    /// The drive's type is one that nothing writes to: a CD, or one of
    /// rust-dos's own.
    Fixed(char),
    /// The drive can't be written to: it was mounted with `-ro`, or its
    /// folder or image on the host is read-only.
    AskedReadOnly(char),
    HostReadOnly(char),
    ReadOnlyFile,
    IsFolder,
    Full(char),
    /// The host refused to make the file in a folder that is there.
    HostRefused,
}

impl Reason {
    /// The reason that `asked` failed for the full path `path` with DOS's
    /// or Windows' error `code`.
    fn of(disk: &DiskController, asked: Asked, path: &str, code: u32) -> Option<Reason> {
        let letter = match path.as_bytes() {
            [letter, b':', ..] if letter.is_ascii_alphabetic() => letter.to_ascii_uppercase(),
            _ => return None,
        };
        let (drive, letter) = (letter - b'A', letter as char);
        let Some(info) = disk.drive_info(drive) else {
            return Some(Reason::NoDrive(letter));
        };
        match code {
            3 => {
                let folders = path
                    .match_indices('\\')
                    .skip(1)
                    .map(|(end, _)| &path[..end]);
                let missing = folders
                    .into_iter()
                    .find(|folder| !disk.is_directory(folder))?;
                Some(match disk.exists(missing) {
                    true => Reason::NotAFolder(missing.to_string()),
                    false => Reason::NoFolder(missing.to_string()),
                })
            }
            // DOS says write protected (13h) for a read-only disk, a new
            // folder on a CD finds no room, and the rest is access denied.
            5 | 0x13 | 112 if asked != Asked::Read && info.read_only => {
                let asked_for = info.mount.is_some_and(|mount| mount.opts.read_only);
                Some(match info.kind {
                    DriveKind::CdRom | DriveKind::Virtual => Reason::Fixed(letter),
                    _ if asked_for => Reason::AskedReadOnly(letter),
                    _ => Reason::HostReadOnly(letter),
                })
            }
            5 if disk.is_directory(path) && asked != Asked::RemoveFolder => Some(Reason::IsFolder),
            5 if disk.get_file_attribute(path).is_ok_and(|a| a & 1 != 0) => {
                Some(Reason::ReadOnlyFile)
            }
            5 if asked == Asked::Create && info.root.is_some() && !disk.exists(path) => {
                Some(Reason::HostRefused)
            }
            0x27 | 112 => Some(Reason::Full(letter)),
            _ => None,
        }
    }

    /// The reason in a line.
    fn text(&self) -> String {
        match self {
            Reason::NoFolder(folder) => format!("The folder {folder} doesn't exist"),
            Reason::NotAFolder(folder) => format!("{folder} is a file, not a folder"),
            Reason::NoDrive(drive) => format!("There is no drive {drive}:"),
            Reason::Fixed(drive) => format!("Drive {drive}: can't be written to"),
            Reason::AskedReadOnly(drive) => {
                format!("Drive {drive}: is read-only: it is mounted with -ro")
            }
            Reason::HostReadOnly(drive) => {
                format!("Drive {drive}: is read-only: Rust-DOS can't write to it on your computer")
            }
            Reason::ReadOnlyFile => "The file is read-only".to_string(),
            Reason::IsFolder => "It is a folder".to_string(),
            Reason::Full(drive) => format!("Drive {drive}: is full"),
            Reason::HostRefused => {
                "Your computer doesn't let Rust-DOS make files there".to_string()
            }
        }
    }

    /// Whether the player is told. A CD isn't among them: programs try to
    /// write to one to see whether it is a copy on a hard disk.
    fn is_for_the_player(&self) -> bool {
        matches!(
            self,
            Reason::NoFolder(_)
                | Reason::AskedReadOnly(_)
                | Reason::HostReadOnly(_)
                | Reason::HostRefused
        )
    }
}

/// A running program: a Windows process by its id, or a DOS program by its
/// PSP.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Program {
    Windows(u32),
    Dos(u16),
}

impl Program {
    fn running(cpu: &Cpu) -> Program {
        let win32 = &cpu.bus.win32;
        match win32.processes.get(win32.running) {
            // A DOS program that a Windows program started can have the
            // processor.
            Some(process) if !crate::win32::dosvm::dos_turn(win32) => Program::Windows(process.id),
            _ => Program::Dos(cpu.current_psp),
        }
    }

    /// What `look` finds on the disks for a full path of the program's:
    /// one of a Windows program can have long names, also on a disk image.
    fn look<T>(self, disk: &mut DiskController, look: impl FnOnce(&DiskController) -> T) -> T {
        match self {
            Program::Windows(_) => disk.long_name_call(|disk| look(disk)),
            Program::Dos(_) => look(disk),
        }
    }
}

/// A file that a program couldn't make or write.
#[derive(Clone, Debug)]
struct Trouble {
    program: Program,
    /// The file's full path.
    path: String,
    reason: Reason,
    /// The emulated time, in nanoseconds.
    at: u64,
}

impl Trouble {
    /// The hint, in two lines.
    fn text(&self) -> String {
        format!("The game can't write {}\n{}", self.path, self.reason.text())
    }

    /// Whether it still holds: a program that makes the missing folder
    /// itself and tries again has no trouble.
    fn holds(&self, cpu: &mut Cpu) -> bool {
        cpu.bus.clock.now_ns().saturating_sub(self.at) < SOON
            && self.program.look(&mut cpu.bus.disk, |disk| match &self.reason {
                Reason::NoFolder(folder) => !disk.is_directory(folder),
                Reason::HostRefused => !disk.exists(&self.path),
                _ => true,
            })
    }
}

/// What the machine knows of the programs' trouble with files. A saved
/// state doesn't have it.
#[derive(Default)]
pub struct FileTrouble {
    /// The last file that a program couldn't make or write.
    last: Option<Trouble>,
    /// The paths the player has been told of, each once for a program.
    told: Vec<(Program, String)>,
    /// The hint of the error box that is open.
    boxed: Option<String>,
    /// What to show until the next key: the program ended without a box.
    pub ended: Option<String>,
}

impl FileTrouble {
    /// No program of before runs any more: the shell has been loaded
    /// again, or a saved state. The next one can have the same PSP or id.
    pub fn forget_programs(&mut self) {
        self.last = None;
        self.told.clear();
        self.boxed = None;
    }
}

/// What a DOS or Windows error says, in words of our own.
fn error_text(code: u32) -> &'static str {
    match code {
        2 => "the file isn't there",
        3 => "the path isn't there",
        4 => "too many files are open",
        5 => "access denied",
        12 => "the access asked for isn't one",
        15 => "the drive isn't there",
        16 => "it is the current folder",
        17 => "it is on another drive",
        0x13 => "the disk is write-protected",
        32 => "another program has it open",
        0x27 | 112 => "the disk is full",
        53 => "the network path isn't there",
        80 | 183 => "it is there already",
        87 => "a wrong argument",
        123 | 161 => "not a valid name",
        145 => "the folder isn't empty",
        206 => "the name is too long",
        _ => "it failed",
    }
}

/// A call of the running program that asked for `asked` with the file or
/// folder `path` failed with DOS's or Windows' error `code`. It is logged,
/// and kept for the hint if the program couldn't make or write a file.
#[cold]
pub fn failed(cpu: &mut Cpu, asked: Asked, path: &str, code: u32) {
    let writes = matches!(asked, Asked::Write | Asked::Create | Asked::WriteTo);
    if !writes && !cpu.bus.logs() {
        return;
    }
    let program = Program::running(cpu);
    let windows = matches!(program, Program::Windows(_));
    let full = match windows {
        true => crate::win32::kernel32::files::full_path(cpu, path),
        false => cpu
            .bus
            .disk
            .qualify_path(path)
            .unwrap_or_else(|| path.to_uppercase()),
    };
    let reason = program.look(&mut cpu.bus.disk, |disk| Reason::of(disk, asked, &full, code));
    let mut line = format!(
        "[{}] Couldn't {} {full}: {} ({code})",
        if windows { "W32" } else { "DOS" },
        asked.text(),
        error_text(code)
    );
    if let Some(reason) = &reason {
        let _ = write!(line, ". {}", reason.text());
    }
    cpu.bus.log_limited((asked, &full, code), || line);
    // Only a create makes a file: an open for writing of one that isn't
    // there is a look whether it is.
    let missing = matches!(reason, Some(Reason::NoFolder(_)));
    if writes
        && !(missing && asked != Asked::Create)
        && let Some(reason) = reason.filter(Reason::is_for_the_player)
    {
        cpu.bus.file_trouble.last = Some(Trouble {
            program,
            path: full,
            reason,
            at: cpu.bus.clock.now_ns(),
        });
    }
}

/// `result`, with a failure noted (`failed`).
pub fn note<T>(cpu: &mut Cpu, asked: Asked, path: &str, result: Result<T, u32>) -> Result<T, u32> {
    if let Err(code) = result {
        failed(cpu, asked, path, code);
    }
    result
}

/// `note`, for DOS's errors.
pub fn note_dos<T>(
    cpu: &mut Cpu,
    asked: Asked,
    path: &str,
    result: Result<T, u8>,
) -> Result<T, u8> {
    if let Err(code) = result {
        failed(cpu, asked, path, code as u32);
    }
    result
}

/// The hint for `program`'s last trouble, if it still holds and the player
/// hasn't been told of it.
fn hint(cpu: &mut Cpu, program: Program) -> Option<String> {
    let trouble = cpu
        .bus
        .file_trouble
        .last
        .take_if(|t| t.program == program)?;
    let key = (program, trouble.path.clone());
    if !trouble.holds(cpu) || cpu.bus.file_trouble.told.contains(&key) {
        return None;
    }
    cpu.bus.file_trouble.told.push(key);
    Some(trouble.text())
}

/// The running program shows a message box, an error's (`error`) or
/// another: whether it follows trouble with a file. An error's has the
/// hint. After another one the program may end, and gets the hint then:
/// `box_ended` is called when it closes.
pub fn boxed(cpu: &mut Cpu, error: bool) -> bool {
    if cpu.bus.file_trouble.last.is_none() {
        return false;
    }
    let program = Program::running(cpu);
    if !error {
        let last = cpu.bus.file_trouble.last.clone();
        return last.is_some_and(|t| t.program == program && t.holds(cpu));
    }
    let Some(hint) = hint(cpu, program) else {
        return false;
    };
    cpu.bus
        .log_string(&format!("[HINT] {}", hint.replace('\n', ". ")));
    cpu.bus.file_trouble.boxed = Some(hint);
    true
}

/// A message box that followed trouble with a file closes: how long the
/// player took to read it doesn't count.
pub fn box_ended(cpu: &mut Cpu) {
    let now = cpu.bus.clock.now_ns();
    if let Some(trouble) = &mut cpu.bus.file_trouble.last {
        trouble.at = now;
    }
}

/// The hint to show now, while the error box is open.
pub fn shown(cpu: &Cpu) -> Option<&str> {
    let hint = cpu.bus.file_trouble.boxed.as_deref()?;
    crate::win32::user32::dialog::file_box_open(&cpu.bus.win32.user).then_some(hint)
}

/// `program` ends. If it showed no box since its last trouble, the player
/// gets the hint now.
pub fn ended(cpu: &mut Cpu, program: Program) {
    if cpu.bus.file_trouble.last.is_some()
        && let Some(hint) = hint(cpu, program)
    {
        cpu.bus
            .log_string(&format!("[HINT] {}", hint.replace('\n', ". ")));
        cpu.bus.file_trouble.ended = Some(hint);
    }
    // The next program can have the same PSP.
    cpu.bus
        .file_trouble
        .told
        .retain(|(told, _)| *told != program);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::disk::MountOptions;

    /// A machine with a folder of the host as C:.
    fn machine(name: &str, read_only: bool) -> (Box<Cpu>, std::path::PathBuf) {
        let dir =
            std::env::temp_dir().join(format!("rust-dos-trouble-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("GAME")).unwrap();
        let mut cpu = Cpu::new(dir.clone());
        if read_only {
            let opts = MountOptions {
                read_only: true,
                ..Default::default()
            };
            cpu.bus.mount_drive(2, &dir, opts, true).unwrap();
        }
        (cpu, dir)
    }

    fn create(cpu: &mut Cpu, path: &str) {
        let made = cpu.bus.disk.create_file(path, 0);
        assert!(note_dos(cpu, Asked::Create, path, made).is_err());
    }

    fn pass(cpu: &mut Cpu, ns: u64) {
        let cycles_per_ms = cpu.bus.clock.cycles_per_ms() as u64;
        cpu.bus.clock.icount += ns / 1_000_000 * cycles_per_ms;
    }

    /// DOS's create (AH=3Ch), as a program calls it: the log has the path
    /// and the reason, DOS's error is the program's, and the hint comes
    /// when the program ends, once for the path.
    #[test]
    fn dos_create_logs_the_reason_and_leaves_the_error() {
        use crate::cpu::CpuFlags;
        use iced_x86::Register;
        use std::sync::{Arc, Mutex};
        const NAME: usize = 0x5_0000;
        let (mut cpu, dir) = machine("create", false);
        let lines = Arc::new(Mutex::new(Vec::new()));
        let log = lines.clone();
        cpu.bus.log_hook = Some(Box::new(move |line: &str| {
            log.lock().unwrap().push(line.to_string());
        }));
        for (i, &byte) in b"C:\\GAME\\SAVE\\A.SAV\0".iter().enumerate() {
            cpu.bus.write_8(NAME + i, byte);
        }
        let psp = cpu.current_psp;
        for told in [true, false] {
            cpu.set_reg16(Register::DS, (NAME >> 4) as u16);
            cpu.set_reg16(Register::DX, 0);
            cpu.set_reg16(Register::CX, 0);
            cpu.set_ax(0x3C00);
            crate::interrupts::int21::handle(&mut cpu);
            assert!(cpu.get_cpu_flag(CpuFlags::CF));
            assert_eq!((cpu.ax(), cpu.last_dos_error), (3, 3));
            let hint = hint(&mut cpu, Program::Dos(psp));
            assert_eq!(hint.is_some(), told, "once for the path");
        }
        let line = "[DOS] Couldn't create C:\\GAME\\SAVE\\A.SAV: the path isn't there (3). \
                    The folder C:\\GAME\\SAVE doesn't exist";
        assert!(lines.lock().unwrap().iter().any(|l| l == line), "{lines:?}");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// A game opens its save, which a read-only drive lets it, and fails to
    /// write. A CD says no to a program that tries whether it is one.
    #[test]
    fn a_write_to_a_read_only_drive_counts_and_one_to_a_cd_does_not() {
        let (mut cpu, dir) = machine("write", true);
        std::fs::write(dir.join("GAME").join("A.SAV"), b"old").unwrap();
        let psp = cpu.current_psp;
        let path = "C:\\GAME\\A.SAV";
        let sft = cpu.bus.disk.open_file(path, 2, psp).unwrap();
        assert!(crate::interrupts::int21::write_open_file(&mut cpu, 5, sft, b"new").is_err());
        let reason = "Drive C: is read-only: it is mounted with -ro";
        let want = format!("The game can't write {path}\n{reason}");
        assert_eq!(hint(&mut cpu, Program::Dos(psp)), Some(want));

        failed(&mut cpu, Asked::Create, "Z:\\A.TMP", 5);
        assert!(cpu.bus.file_trouble.last.is_none());
        assert!(!Reason::Fixed('D').is_for_the_player());
        let _ = std::fs::remove_dir_all(dir);
    }

    /// The program says so in a box without an error's icon and ends when
    /// the player has read it.
    #[test]
    fn the_time_in_a_message_box_does_not_count() {
        let (mut cpu, dir) = machine("box", false);
        let program = Program::Dos(cpu.current_psp);
        create(&mut cpu, "C:\\GAME\\SAVE\\A.SAV");
        assert!(boxed(&mut cpu, false));
        assert_eq!(cpu.bus.file_trouble.boxed, None);
        pass(&mut cpu, 10 * SOON);
        box_ended(&mut cpu);
        ended(&mut cpu, program);
        assert!(cpu.bus.file_trouble.ended.is_some());
        // Too long after the failure for the box to be about it.
        create(&mut cpu, "C:\\GAME\\SAVE\\B.SAV");
        pass(&mut cpu, SOON);
        assert!(!boxed(&mut cpu, false));
        let _ = std::fs::remove_dir_all(dir);
    }

    /// The hint names a missing folder where one is missing and the drive
    /// where it is read-only, and only at the program's end.
    #[test]
    fn a_program_that_ends_gets_the_reason() {
        for (read_only, path, reason) in [
            (
                false,
                "C:\\GAME\\SAVE\\A.SAV",
                "The folder C:\\GAME\\SAVE doesn't exist",
            ),
            (false, "C:\\X\\Y\\A.SAV", "The folder C:\\X doesn't exist"),
            (
                true,
                "C:\\GAME\\A.SAV",
                "Drive C: is read-only: it is mounted with -ro",
            ),
        ] {
            let (mut cpu, dir) = machine("reason", read_only);
            let psp = cpu.current_psp;
            create(&mut cpu, path);
            assert_eq!(cpu.bus.file_trouble.ended, None);
            ended(&mut cpu, Program::Dos(psp ^ 1));
            assert_eq!(cpu.bus.file_trouble.ended, None);
            ended(&mut cpu, Program::Dos(psp));
            let want = format!("The game can't write {path}\n{reason}");
            assert_eq!(cpu.bus.file_trouble.ended.take(), Some(want));
            let _ = std::fs::remove_dir_all(dir);
        }
    }

    /// No hint for a look at a path that isn't there, for a folder that the
    /// program then makes, or long after the failure.
    #[test]
    fn a_program_that_goes_on_gets_no_hint() {
        let (mut cpu, dir) = machine("quiet", false);
        let program = Program::Dos(cpu.current_psp);
        let path = "C:\\GAME\\SAVE\\A.SAV";
        for (asked, mode) in [(Asked::Read, 0), (Asked::Write, 2)] {
            let opened = cpu.bus.disk.open_file(path, mode, 0);
            assert!(note_dos(&mut cpu, asked, path, opened).is_err());
            ended(&mut cpu, program);
            assert_eq!(cpu.bus.file_trouble.ended, None);
        }

        create(&mut cpu, path);
        pass(&mut cpu, SOON);
        ended(&mut cpu, program);
        assert_eq!(cpu.bus.file_trouble.ended, None);

        create(&mut cpu, path);
        cpu.bus.disk.create_directory("C:\\GAME\\SAVE").unwrap();
        ended(&mut cpu, program);
        assert_eq!(cpu.bus.file_trouble.ended, None);
        let _ = std::fs::remove_dir_all(dir);
    }
}
