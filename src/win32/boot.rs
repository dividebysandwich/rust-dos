//! The boot's work: what a setup program leaves for the next start of
//! Windows, when it replaces files that are in use or has more to do
//! after a restart. Windows 9x does it in two steps:
//!
//! - WININIT.EXE runs during the boot, before Windows starts. It carries
//!   out the `[rename]` section of `WININIT.INI` in the Windows directory,
//!   line by line: `NUL=file` deletes the file, `new=old` puts the file
//!   `old` in the place of `new`, replacing the file there. Then it
//!   renames `WININIT.INI` to `WININIT.BAK`.
//! - At the start, Windows runs the commands of the RunOnce keys and
//!   deletes each value before its command starts: HKLM's
//!   RunServicesOnce, then HKLM's RunOnce, then HKCU's RunOnce, each key's
//!   values in their order.
//!
//! The built-in Windows has no boot. Each program DOS starts opens a
//! session of its own: the registry is read again, HKEY_DYN_DATA is made
//! anew, and the session ends with its last process. So the start of a
//! session is the built-in Windows' boot, and its work runs there, before
//! the program DOS started. First it makes the temporary folders and
//! Program Files, which Windows has from its install on and a game's C:
//! drive starts without. Then WININIT.INI's work is done, and the RunOnce
//! commands run, one at a time. Each command's program, and what it starts,
//! runs to its end before the next one starts, and the program DOS started
//! comes last. Its exit code is the one DOS gets, and it starts in the
//! current directories DOS had before the commands, whatever they changed.
//!
//! A restart (ExitWindowsEx with EWX_REBOOT) boots at once: when the
//! session's last process has ended, WININIT.INI's work is done and the
//! RunOnce commands run in the same DOS process, as after a boot. Then
//! the DOS prompt comes back, with the exit code of the program that
//! asked for the restart.
//!
//! Both kinds of work stay on drive C:, in WININIT.INI and in the
//! registry's file. Work left when the emulator was closed before a
//! restart runs at the next session, as on Windows at the next boot.
//!
//! The commands are those the keys have when the boot starts. A value a
//! command's program sets in a RunOnce key waits for the next boot, as
//! on Windows, where a program that has more to do after the next
//! restart adds its value again. A value that is gone when its turn
//! comes doesn't run.

use super::directories::Directories;
use super::registry::{self, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};
use super::{kernel32, launcher};
use crate::cpu::Cpu;

/// WININIT.INI, in the Windows directory, and the name it gets once its
/// work is done.
pub const WININIT: &str = "C:\\WINDOWS\\WININIT.INI";
pub const WININIT_BAK: &str = "C:\\WINDOWS\\WININIT.BAK";

/// The keys whose commands a boot runs, in the order it runs them, with
/// the names the log gives them.
const RUN_ONCE: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\RunOnce";
const RUN_SERVICES_ONCE: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\RunServicesOnce";
const KEYS: [(u32, &str, &str); 3] = [
    (HKEY_LOCAL_MACHINE, RUN_SERVICES_ONCE, "HKLM"),
    (HKEY_LOCAL_MACHINE, RUN_ONCE, "HKLM"),
    (HKEY_CURRENT_USER, RUN_ONCE, "HKCU"),
];

/// The boot's state, for the DOS process the programs run in.
#[derive(Clone, Debug, Default)]
pub struct Boot {
    /// Whether the session had its boot.
    booted: bool,
    /// Whether the session ends with a restart: the boot runs when its
    /// last process has ended.
    restart: bool,
    /// The commands still to run, in order.
    commands: Vec<Command>,
    /// The program DOS started, which waits for the commands, and DOS's
    /// current directories when it was to start.
    program: Option<Program>,
    directories: Option<Directories>,
    /// Whether the program that is to start is one of the commands'.
    command: bool,
    /// The DOS command line ExitWindowsExec runs once the session has
    /// ended, while the session's end is being asked for. A state saved
    /// by an older rust-dos has none.
    exec: crate::savestate::Since<EXIT_EXEC, Option<String>>,
}

/// The W32 section's version that added ExitWindowsExec's command line.
pub const EXIT_EXEC: u16 = 83;

/// A command of a RunOnce key: the key, as `KEYS` has it, the value's
/// name and its command line.
#[derive(Clone, Debug, Default)]
pub struct Command {
    key: u32,
    name: String,
    line: String,
}

/// The W32 section's version that added the arguments of an engine DOS
/// started in its launcher's place.
pub const ENGINE_ARGUMENTS: u16 = 137;

/// A program that starts at `START` (mod.rs): its DOS path, its command
/// line if it isn't the PSP's, and whether it is a Windows 3.1 program.
#[derive(Clone, Debug, Default)]
pub struct Program {
    pub path: String,
    pub line: Option<String>,
    pub win16: bool,
    /// The arguments of InstallShield's engine, which DOS started in its
    /// launcher's place (`launcher`), with no `line`: the launcher's
    /// command tail, which DOS writes to the PSP after `prepare`, goes
    /// before them. A state saved by an older rust-dos has none.
    pub engine_arguments: crate::savestate::Since<ENGINE_ARGUMENTS, Option<String>>,
    /// The name that a DOS program gave EXEC. A state doesn't have it: it
    /// matters only until the program's first instruction.
    pub exec_name: Option<String>,
}

/// A session starts the program pending: if it is the session's first,
/// this is the boot. The temporary folders and Program Files are made
/// and WININIT.INI's work is done, and if there are RunOnce commands,
/// the first of them is the program that starts, with the program DOS
/// started waiting for them.
pub fn session_starts(cpu: &mut Cpu) {
    if std::mem::replace(&mut cpu.bus.win32.boot.booted, true) {
        return;
    }
    boot(cpu);
    if cpu.bus.win32.boot.commands.is_empty() {
        return;
    }
    cpu.bus.win32.boot.program = cpu.bus.win32.pending.take();
    cpu.bus.win32.boot.directories = Some(Directories::now(cpu));
    next(cpu);
}

/// ExitWindowsEx ends the session with a restart.
pub fn restart(cpu: &mut Cpu) {
    cpu.bus.win32.boot.restart = true;
}

/// ExitWindowsExec asks for the session to end and the command line
/// `line` to run at the DOS prompt after it.
pub fn exec_after(cpu: &mut Cpu, line: String) {
    *cpu.bus.win32.boot.exec = Some(line);
}

/// The session ends (`ending`) or goes on, as its windows answered:
/// ExitWindowsExec's command line, if one was asked for, runs at the DOS
/// prompt next, before the rest of a batch file that started the program
/// DOS ran. Windows 3.1's WIN.COM runs it once Windows has ended, then
/// starts Windows again. The built-in Windows has no shell to come back
/// to, so the prompt comes back after the program, and the boot's work
/// runs when the next session starts, as after a restart.
pub fn session_decided(cpu: &mut Cpu, ending: bool) {
    let Some(line) = cpu.bus.win32.boot.exec.take() else {
        return;
    };
    if ending {
        let text = format!("[W32] ExitWindowsExec: DOS runs {line}");
        cpu.bus.log_string(&text);
        cpu.batch.push_lines(&[format!("@{line}")]);
    }
}

/// The session's last process ended, or the program that was to start
/// couldn't: make the next program the boot has pending, if there is
/// one. After a restart, that is the boot's. Whether one is.
pub fn next(cpu: &mut Cpu) -> bool {
    if std::mem::take(&mut cpu.bus.win32.boot.restart) {
        cpu.bus.log_string("[W32] Boot: Windows restarts");
        boot(cpu);
    }
    while !cpu.bus.win32.boot.commands.is_empty() {
        let command = cpu.bus.win32.boot.commands.remove(0);
        let Some(&(hkey, path, root)) = KEYS.get(command.key as usize) else {
            continue;
        };
        let place = format!("{}\\{}", root, path);
        // The value goes before the command starts, also when it can't.
        if !registry::delete_value_now(cpu, hkey, path, &command.name) {
            let line = format!("[W32] Boot: {} \"{}\" is gone", place, command.name);
            cpu.bus.log_string(&line);
            continue;
        }
        let line = format!(
            "[W32] Boot: {} \"{}\" runs {}",
            place, command.name, command.line
        );
        cpu.bus.log_string(&line);
        match program_of(cpu, &command.line) {
            Ok(program) => {
                cpu.bus.win32.pending = Some(program);
                cpu.bus.win32.boot.command = true;
                return true;
            }
            Err(message) => {
                let line = format!("[W32] Boot: {} can't run: {}", command.line, message);
                cpu.bus.log_string(&line);
            }
        }
    }
    let Some(program) = cpu.bus.win32.boot.program.take() else {
        return false;
    };
    if let Some(directories) = cpu.bus.win32.boot.directories.take() {
        super::directories::put_back(cpu, directories);
    }
    cpu.bus.win32.pending = Some(program);
    cpu.bus.win32.boot.command = false;
    true
}

/// Whether the program that starts is one of the boot's commands' rather
/// than the one DOS started.
pub fn starts_command(cpu: &Cpu) -> bool {
    cpu.bus.win32.boot.command
}

/// The DOS process the programs ran in ended: the next one boots again.
pub fn dos_process_ended(cpu: &mut Cpu) {
    cpu.bus.win32.boot = Boot::default();
}

/// The boot: the temporary folders, Program Files and the Accessories
/// and Internet Explorer folders in it, which Windows has from its
/// install on, WININIT.INI's work, and the RunOnce keys' commands as they
/// are now, which run after it. Programs write to the folder TEMP names
/// without asking GetTempPathA, such as the InstallShield extractor of
/// Enemy Nations' Indeo setup, so it is there before the first starts.
fn boot(cpu: &mut Cpu) {
    temp_directories(cpu);
    // WordPad's and Internet Explorer's files go before their folders are
    // looked for. Shown from before, at a place that C: has lost since,
    // one would pass for the folders on the way to it, which then weren't
    // made. A session's first boot comes after `dll_files::sync`, which
    // looks at the place again, but a restart (`next`) doesn't.
    super::dll_files::hide_wordpad(&mut cpu.bus);
    super::dll_files::hide_iexplore(&mut cpu.bus);
    program_folders(cpu);
    accessories(cpu);
    internet_explorer(cpu);
    wininit(cpu);
    let keys = KEYS.map(|(hkey, path, _)| (hkey, path));
    let mut commands = Vec::new();
    for (key, values) in registry::string_values(cpu, &keys).into_iter().enumerate() {
        for (name, line) in values {
            if !line.trim().is_empty() {
                let key = key as u32;
                commands.push(Command { key, name, line });
            }
        }
    }
    cpu.bus.win32.boot.commands = commands;
}

/// The temporary folders, made when they aren't there: those TEMP and
/// TMP name, and the Windows folder's TEMP. Windows 98 has
/// C:\WINDOWS\TEMP from its install on, with TEMP and TMP naming it, and
/// programs take the folder from either variable, or from the Windows
/// folder, and write there: Microsoft's C library's _tempnam reads TMP,
/// InstallShield's extractor TEMP. One that can't be made, on a drive
/// that isn't there or can't be written, is logged.
fn temp_directories(cpu: &mut Cpu) {
    let environment = super::dos_environment(cpu, cpu.current_psp);
    let mut folders: Vec<String> = ["TEMP", "TMP"]
        .iter()
        .filter_map(|name| temp_variable(&environment, name))
        .collect();
    folders.push(windows_temp());
    for folder in folders {
        if make_folder(cpu, &folder).is_none() {
            let line = format!("[W32] Boot: the temporary folder {folder} can't be made");
            cpu.bus.log_string(&line);
        }
    }
}

/// The folders that the registry's ProgramFilesDir and CommonFilesDir name,
/// made when they aren't there. Windows 98 SE's Setup leaves C:\Program
/// Files on the disk with Common Files in it, and setups make their own
/// folder in it with CreateDirectoryA, which fails without the parent: Test
/// Drive: Off-Road 3's InstallShield setup then warns "CF_GetFullPath()
/// error." (#3556). One that can't be made, on a drive that isn't there or
/// can't be written, is logged. A value that isn't a full path below a
/// root, with its drive and the root's backslash, is passed over: made from
/// DOS's current directory, it would land in the game's folder. The
/// registry is read as for the RunOnce commands, and let go with no program
/// running, so the program DOS started reads it again after WININIT.INI's
/// work.
fn program_folders(cpu: &mut Cpu) {
    const KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion";
    let values = registry::string_values(cpu, &[(HKEY_LOCAL_MACHINE, KEY)]);
    let values = values.into_iter().next().unwrap_or_default();
    for name in ["ProgramFilesDir", "CommonFilesDir"] {
        let Some((_, folder)) = values.iter().find(|(n, _)| n.eq_ignore_ascii_case(name)) else {
            continue;
        };
        let folder = folder.trim().trim_end_matches('\\');
        let full = matches!(
            folder.as_bytes(),
            [drive, b':', b'\\', _, ..] if drive.is_ascii_alphabetic()
        );
        if full && !make_long_folder(cpu, folder) {
            let line = format!("[W32] Boot: the folder {folder} can't be made");
            cpu.bus.log_string(&line);
        }
    }
}

/// The folder of WordPad, C:\Program Files\Accessories, which Windows 95
/// and 98 have from their setup, made when it isn't there, with the
/// built-in WORDPAD.EXE shown in it: the registry opens .rtf, .doc and
/// .wri files with that path.
fn accessories(cpu: &mut Cpu) {
    use super::dll_files;
    if !make_long_folder(cpu, dll_files::ACCESSORIES_DIR) {
        let line = format!(
            "[W32] Boot: the folder {} can't be made",
            dll_files::ACCESSORIES_DIR
        );
        cpu.bus.log_string(&line);
    }
    dll_files::show_wordpad(&mut cpu.bus);
}

/// The folder of Internet Explorer, C:\Program Files\Internet Explorer,
/// with its PLUGINS folder, which Windows 98 SE has from its setup
/// (fixtures/probe-iexplore-exe), made when it isn't there, with the
/// built-in IEXPLORE.EXE shown in it: its App Paths key names that path.
/// Under Windows 95 neither is made (iexplore.rs).
fn internet_explorer(cpu: &mut Cpu) {
    use super::{dll_files, iexplore};
    if !super::version::shown(&cpu.bus.win32).is_98() {
        return;
    }
    for folder in [iexplore::DIR, iexplore::PLUGINS_DIR] {
        if !make_long_folder(cpu, folder) {
            let line = format!("[W32] Boot: the folder {folder} can't be made");
            cpu.bus.log_string(&line);
        }
    }
    dll_files::show_iexplore(&mut cpu.bus);
}

/// Make the folder `full` ("X:\..." below the root) and each folder on
/// the way that isn't there, with the names in the case they are given,
/// as CreateDirectoryA makes them: "Program Files" as on Windows 98 SE's
/// disk, where `make_folder`'s DOS names would be "PROGRAM FILES".
/// Whether the folder is there at the end.
fn make_long_folder(cpu: &mut Cpu, full: &str) -> bool {
    let disk = &mut cpu.bus.disk;
    let mut ends: Vec<usize> = full.match_indices('\\').skip(1).map(|(i, _)| i).collect();
    ends.push(full.len());
    ends.into_iter().all(|end| {
        let folder = &full[..end];
        disk.is_directory(folder)
            || disk
                .long_name_call(|disk| disk.create_directory(folder))
                .is_ok()
    })
}

/// The temporary folder: TEMP's value, or TMP's, or the Windows folder's
/// TEMP, made when it isn't there. None when it can't be made.
pub(super) fn temp_directory(cpu: &mut Cpu) -> Option<String> {
    let environment = super::dos_environment(cpu, cpu.current_psp);
    let wanted = temp_variable(&environment, "TEMP")
        .or_else(|| temp_variable(&environment, "TMP"))
        .unwrap_or_else(windows_temp);
    make_folder(cpu, &wanted)
}

/// The value of the variable `name` among the environment strings
/// `environment`, trimmed, when it is set to more than blanks: one set
/// to blanks names no folder, and the next variable is asked.
fn temp_variable(environment: &[String], name: &str) -> Option<String> {
    let value = super::variable_value(environment, name)?.trim();
    (!value.is_empty()).then(|| value.to_string())
}

/// The Windows folder's TEMP.
fn windows_temp() -> String {
    format!("{}\\TEMP", super::loader::WINDOWS_DIR)
}

/// DOS's environment `environment` as Windows 98 SE has it when it starts
/// a program. With an empty AUTOEXEC.BAT and CONFIG.SYS, Windows 98 SE
/// gives a program TMP and TEMP naming C:\WINDOWS\TEMP, PROMPT=$p$g,
/// winbootdir and windir naming C:\WINDOWS, those two in lowercase, and
/// PATH and COMSPEC (the probe in fixtures/probe-win98-environment). Of
/// these the built-in DOS sets PATH and COMSPEC, and none of the others.
/// COMSPEC stays as DOS set it, since its COMMAND.COM is the one on Z:.
/// PATH stays too: the built-in DOS always sets one, as a PATH line in
/// AUTOEXEC.BAT would, and whether Windows keeps such a line isn't
/// probed (#4192). Each of the others that isn't there under any case of
/// its name is added, after DOS's own variables: Windows 98 SE puts them
/// first, but programs look a variable up by its name, not its place. No
/// probe has shown which of them AUTOEXEC.BAT can change: one that DOS
/// has under another case, such as WINDIR, is kept, and no second one is
/// added.
///
/// Without TMP and TEMP a program that asks for the temporary folder gets
/// the current one, the read-only CD when a setup starts from there:
/// Silent Hill 2's InstallShield 6 setup can't make its log file and stops
/// with 0x8003001D. Without windir, FIFA 2001's setup looks for
/// "(null)\system32\regsvr32.exe" and says it isn't found (#4189).
pub(super) fn with_boot_variables(mut environment: Vec<String>) -> Vec<String> {
    let windows = super::loader::WINDOWS_DIR;
    let temp = windows_temp();
    let variables = [
        ("TMP", temp.as_str()),
        ("TEMP", temp.as_str()),
        ("PROMPT", "$p$g"),
        ("winbootdir", windows),
        ("windir", windows),
    ];
    for (name, value) in variables {
        if super::variable_value(&environment, name).is_none() {
            environment.push(format!("{name}={value}"));
        }
    }
    environment
}

/// The folder `wanted`, fully qualified with no backslash at its end,
/// made with the folders on the way when it isn't there. A drive's root
/// is there. None when it can't be made.
fn make_folder(cpu: &mut Cpu, wanted: &str) -> Option<String> {
    let disk = &mut cpu.bus.disk;
    let full = disk.qualify_path(wanted)?;
    let temp = full.trim_end_matches('\\').to_string();
    if full.len() > 3 && !disk.is_directory(&temp) {
        // Each folder on the way, from the root.
        let mut at = 0;
        while let Some(next) = temp[at..].find('\\').map(|i| at + i + 1) {
            let folder = &temp[..next - 1];
            if folder.len() > 2 && !disk.is_directory(folder) {
                disk.create_directory(folder).ok()?;
            }
            at = next;
        }
        disk.create_directory(&temp).ok()?;
    }
    Some(temp)
}

/// The program the command line `line` names first, as it starts: found
/// as CreateProcessA finds the name, from Explorer, which runs the
/// commands on Windows. Blanks before the name are skipped and the
/// program gets them; what Explorer does with them hasn't been probed
/// (CreateProcessA drops them, `spawn_in` in kernel32/process.rs). A DOS
/// program or a batch file can't start here.
fn program_of(cpu: &mut Cpu, line: &str) -> Result<Program, String> {
    let found = kernel32::program_in_line(cpu, line).ok_or("no such program")?;
    let (path, args, command_line) = (found.path.clone(), found.args, found.command_line(line));
    // Its headers show what it is: what starts it reads the rest.
    let file = cpu.peek_program_file(&path).ok_or("it can't be read")?;
    cpu.charge_program_read(&path, crate::diskio::headers_len(&file) as u32);
    if rust_dos_pe::is_pe(&file) {
        return Ok(Program {
            path,
            line: Some(command_line),
            win16: false,
            ..Default::default()
        });
    }
    if let Some((engine, arguments)) = launcher::engine(cpu, &path, &file, args) {
        return Ok(Program {
            line: Some(format!("{} {}", engine, arguments)),
            path: engine,
            win16: false,
            ..Default::default()
        });
    }
    if launcher::is_win16(&file) {
        // The Win16 layer finds the arguments after the path.
        let line = Some(format!("{}{}", path, args));
        return Ok(Program {
            path,
            line,
            win16: true,
            ..Default::default()
        });
    }
    Err("it isn't a Windows program".to_string())
}

/// WININIT.INI's work, if there is the file: its `[rename]` section, then
/// the file is renamed to WININIT.BAK, replacing an older one.
fn wininit(cpu: &mut Cpu) {
    let Some(text) = cpu.bus.disk.file_data(WININIT).and_then(|f| f.read().ok()) else {
        return;
    };
    cpu.bus.log_string(&format!("[W32] Boot: {}", WININIT));
    for (new, old) in renames(&text) {
        let done = if new.eq_ignore_ascii_case("NUL") {
            cpu.bus.disk.delete_file(&old)
        } else {
            replace(cpu, &new, &old)
        };
        let line = match done {
            Ok(()) if new.eq_ignore_ascii_case("NUL") => format!("[W32] Boot: deleted {}", old),
            Ok(()) => format!("[W32] Boot: {} replaced {}", old, new),
            Err(code) => format!(
                "[W32] Boot: {}={} not done, DOS error {:02X}h",
                new, old, code
            ),
        };
        cpu.bus.log_string(&line);
    }
    let disk = &mut cpu.bus.disk;
    if disk.is_file(WININIT_BAK) {
        let _ = disk.delete_file(WININIT_BAK);
    }
    if let Err(code) = disk.rename_file(WININIT, WININIT_BAK) {
        let line = format!(
            "[W32] Boot: {} can't be renamed, DOS error {:02X}h",
            WININIT, code
        );
        cpu.bus.log_string(&line);
    }
}

/// Put the file `old` in the place of `new`: the file at `new` goes, and
/// `old` is moved there, or copied and deleted when it is on another
/// drive. Nothing changes when there is no file `old`.
fn replace(cpu: &mut Cpu, new: &str, old: &str) -> Result<(), u8> {
    const NOT_SAME_DEVICE: u8 = 0x11;
    let disk = &mut cpu.bus.disk;
    if !disk.is_file(old) {
        return Err(0x02);
    }
    if disk.is_file(new) {
        disk.delete_file(new)?;
    }
    match disk.rename_file(old, new) {
        Err(NOT_SAME_DEVICE) => {
            let data = disk
                .file_data(old)
                .and_then(|f| f.read().ok())
                .ok_or(0x05)?;
            disk.write_whole_file(new, &data, None)?;
            disk.delete_file(old)
        }
        done => done,
    }
}

/// The `[rename]` section of WININIT.INI's text: (new, old) for each
/// "new=old" line, in order. A name may come more than once, as NUL
/// does. Lines starting with ';' are comments.
pub fn renames(text: &[u8]) -> Vec<(String, String)> {
    let text = crate::dosstr::from_bytes(text);
    let mut section = false;
    let mut renames = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with(';') {
            continue;
        }
        if let Some(name) = line.strip_prefix('[') {
            let name = name.split(']').next().unwrap_or("").trim();
            section = name.eq_ignore_ascii_case("rename");
            continue;
        }
        if !section {
            continue;
        }
        if let Some((new, old)) = line.split_once('=') {
            let (new, old) = (new.trim(), old.trim());
            if !new.is_empty() && !old.is_empty() {
                renames.push((new.to_string(), old.to_string()));
            }
        }
    }
    renames
}

crate::state_fields!(Command { key, name, line });
crate::state_fields!(Program {
    path,
    line,
    win16,
    engine_arguments
} skip {
    exec_name
});
crate::state_fields!(Boot {
    booted,
    restart,
    commands,
    program,
    directories,
    command,
    exec
});

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renames_reads_the_rename_section_in_order() {
        let text = b"[CombineVxDs]\r\nC:\\X=Y\r\n[rename]\r\n; a comment\r\n\
            NUL=C:\\WINDOWS\\TEMP\\A.TMP\r\n\
            C:\\WINDOWS\\SYSTEM\\Q.DLL=C:\\WINDOWS\\SYSTEM\\Q.NEW\r\n\
            NUL=C:\\B.TMP\r\n\r\n[Other]\r\nC:\\Z=W\r\n";
        assert_eq!(
            renames(text),
            [
                ("NUL", "C:\\WINDOWS\\TEMP\\A.TMP"),
                ("C:\\WINDOWS\\SYSTEM\\Q.DLL", "C:\\WINDOWS\\SYSTEM\\Q.NEW"),
                ("NUL", "C:\\B.TMP"),
            ]
            .map(|(a, b)| (a.to_string(), b.to_string()))
        );
    }

    #[test]
    fn programs_get_the_variables_dos_leaves_out() {
        let dos = ["PATH=C:\\;Z:\\", "temp=D:\\TMP", "WINDIR=D:\\WIN"].map(String::from).to_vec();
        assert_eq!(
            with_boot_variables(dos),
            [
                "PATH=C:\\;Z:\\",
                "temp=D:\\TMP",
                "WINDIR=D:\\WIN",
                "TMP=C:\\WINDOWS\\TEMP",
                "PROMPT=$p$g",
                "winbootdir=C:\\WINDOWS",
            ]
        );
        assert_eq!(
            with_boot_variables(Vec::new()),
            [
                "TMP=C:\\WINDOWS\\TEMP",
                "TEMP=C:\\WINDOWS\\TEMP",
                "PROMPT=$p$g",
                "winbootdir=C:\\WINDOWS",
                "windir=C:\\WINDOWS",
            ]
        );
    }

    #[test]
    fn renames_finds_the_section_whatever_its_case() {
        let text = b"[RENAME]\nNUL = C:\\A\n";
        assert_eq!(renames(text), [("NUL".to_string(), "C:\\A".to_string())]);
    }
}
