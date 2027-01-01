//! The job of InstallShield's 16-bit setup launcher, which the built-in
//! Windows does in its place, whether DOS, a Win32 program
//! (CreateProcessA) or a RunOnce command starts it.
//!
//! The `SETUP.EXE` of an InstallShield 3 to 5 setup is a Windows 3.1
//! program ("Setup Launcher") whose job, on Windows 95 and 98, is to start
//! the setup's 32-bit engine. It unpacks the engine from `_INST32I.EX_`
//! beside it into the temporary folder and runs it with a command line
//! naming the compiled script and that folder. On Windows 98 SE, Enemy
//! Infestation's launcher left these in `C:\WINDOWS\TEMP` (TEMP's value),
//! and started the first with the command line after it:
//!
//! ```text
//! _INS0432._MP  ZDATA.DLL  _WUTL95.DLL
//! C:\WINDOWS\TEMP\_INS0432._MP -fE:\SETUP.INS  -z1 -cx -xC:\WINDOWS\TEMP\
//! ```
//!
//! Later launchers (5.00.212 and 5.00.221, whose engines come with
//! `ZDATAI5.DLL` and `_WUTL50.DLL`) add the setup's folder and its
//! language from `SETUP.LID`. Xenocracy's, with its CD in D:, gave this
//! on Windows 98 SE (`-q1` and the language, English's 0009):
//!
//! ```text
//! -fD:\SETUP.INS  -z1 -cx -xC:\WINDOWS\TEMP\ -x1D:\ -q10009
//! ```
//!
//! Without `-x1` such an engine looks for the setup's `layout.bin` and
//! cabinets in the temporary folder, and ends at once when they aren't
//! there. A launcher's arguments are in a table of strings in it, each
//! ending in a zero: those with `-x1` and `-q1%04x` give these too.
//!
//! The launcher names the setup's folder by its 8.3 names, in `-f` and
//! `-x1`. InstallShield 5.0/5.1 launchers (`\0 -x1\0`) leave both
//! unquoted, while InstallShield 5.5 launchers (`\0 -x1"\0`, such as
//! Battleship: Surface Thunder's, whose 32-bit engine is `_INS5576._MP`)
//! quote `-x1` as `-x1"<dir>\"` (`tests/win32/data/installshield55-handoff.md`).
//! The Gungan Frontier's CD launcher starts it
//! from `D:\Lucas Learning Folder\The Gungan Frontier`, and on Windows 98
//! SE it gave the engine `-fD:\LUCASL~5\THEGUN~5\SETUP.INS` and
//! `-x1D:\LUCASL~5\THEGUN~5\`, as the probe in
//! `tests/win32/data/installshield-handoff.md` shows. A long name with a
//! space would end an unquoted value at the space, and the engine would
//! find neither its script nor the setup's files.
//!
//! The launcher's own command line goes first, and the setup script finds
//! what isn't a switch of the engine's in `CMDLINE`. The Sims' CD
//! launcher starts `_s327.exe 1`, and its script ends with "Please use
//! the launcher to install" when the engine isn't given the `1`. Its
//! launcher, run as a Win16 task from a copy of the setup in
//! `C:\WINDOWS\TEMP\X`, gave the engine this, in `_INS0432.INI` in the
//! temporary folder, which the engine reads and deletes; the engine takes
//! the same arguments on its command line too:
//!
//! ```text
//!  1 -fC:\WINDOWS\TEMP\X\SETUP.INS  -z1 -cx -xC:\WINDOWS\TEMP\ -x1C:\WINDOWS\TEMP\X\ -q10009
//! ```
//!
//! A launcher can have any file name, and other 16-bit programs, such as
//! a publisher's own setup program, can be beside its archive. The
//! launchers checked for #2433 are all the module `ISSET_SE`, whatever
//! their file is called, and hold the archive's name. A Windows 3.1
//! program that lacks either runs itself, as a Win16 task.
//!
//! When a Windows 3.1 program starts a launcher (WinExec, LoadModule or
//! INT 21h AH=4Bh, `win16::task::exec`), the launcher runs itself too, as
//! a task, and its caller gets the task's instance.
//!
//! The archive's 16-bit helper (`BOOT16.EXE`) stays in it. When the
//! engine has ended, the launcher starts `_ISDEL.EXE` from the setup's
//! folder to delete the files it unpacked: here they stay in the
//! temporary folder, as they do when a setup is cut short.
//!
//! 64-bit Windows, which runs no Windows 3.1 programs either, runs a
//! 32-bit launcher in place of these.

use crate::cpu::Cpu;
use rust_dos_installshield::{EngineArchive, is_engine_archive};

/// The archive the engine comes in, beside the launcher.
const ARCHIVE: &str = "_INST32I.EX_";
/// The launcher's module name, the first of its resident names.
const MODULE: &str = "ISSET_SE";
/// The setup's compiled script, beside the launcher.
const SCRIPT: &str = "SETUP.INS";
/// The setup's languages, beside the launcher: `Default=` in its
/// `[Languages]` is the language's number in hex.
const LANGUAGES: &str = "SETUP.LID";
/// The entry of a later launcher's table of arguments that gives the
/// engine the setup's folder, with the zeros on either side.
const SOURCE_ARGUMENT: &[u8] = b"\0 -x1\0";
/// InstallShield 5.5's table entry for the same argument, which quotes
/// the setup's folder (`-x1"D:\"`).
const QUOTED_SOURCE_ARGUMENT: &[u8] = b"\0 -x1\"\0";
/// The entry of a later launcher's table of arguments that gives the
/// engine the setup's language, with the zeros on either side.
const LANGUAGE_ARGUMENT: &[u8] = b"\0 -q1%04x\0";
/// The engine's name in the archive.
const ENGINE: &str = "INSTALL.EXE";
/// The archive's Windows 3.1 helper, which Windows 95 and 98 don't
/// unpack.
const BOOT16: &str = "BOOT16.EXE";

/// Whether `bytes` are a Windows 3.1 program: an MZ header whose new
/// header (at the offset in 3Ch) starts "NE".
pub fn is_ne(bytes: &[u8]) -> bool {
    let Some(at) = bytes.get(0x3C..0x40) else {
        return false;
    };
    let at = u32::from_le_bytes([at[0], at[1], at[2], at[3]]) as usize;
    bytes.starts_with(b"MZ") && bytes.get(at..at.saturating_add(2)) == Some(b"NE")
}

/// The module of the Windows 3.1 program `bytes`, if the Win16 layer runs
/// it: an NE file that parses and isn't for OS/2, as Borland's DPMI16
/// (RTM) programs are.
fn win16_module(bytes: &[u8]) -> Option<rust_dos_ne::Module> {
    rust_dos_ne::Module::parse(bytes)
        .ok()
        .filter(|m| m.target_os != rust_dos_ne::OS_OS2)
}

/// Whether `bytes` are a Windows 3.1 program of which a part is missing: an
/// NE file for Windows that doesn't parse.
pub fn is_cut_win16(bytes: &[u8]) -> bool {
    // The NE header's system, at 36h: 2 is Windows.
    is_ne(bytes)
        && rust_dos_ne::Module::parse(bytes).is_err()
        && bytes.get(new_header(bytes) + 0x36) == Some(&2)
}

/// Whether the PE file `bytes` is for the processor here: its header's
/// machine is IMAGE_FILE_MACHINE_I386.
pub fn is_for_386(bytes: &[u8]) -> bool {
    let at = new_header(bytes) + 4;
    bytes.get(at..at + 2) == Some(&[0x4C, 0x01])
}

/// Where the new header of the EXE file `bytes` is (3Ch), or 0.
fn new_header(bytes: &[u8]) -> usize {
    let at = bytes.get(0x3C..0x40);
    at.map_or(0, |at| u32::from_le_bytes(at.try_into().unwrap()) as usize)
}

/// Whether `bytes` are a Windows 3.1 program the Win16 layer runs
/// (`win16_module`).
pub fn is_win16(bytes: &[u8]) -> bool {
    win16_module(bytes).is_some()
}

/// Whether `bytes` are InstallShield's setup launcher: a Windows 3.1
/// program (`win16_module`) that is the module `ISSET_SE` and holds the
/// name of the archive it unpacks (in any case, as DOS opens it).
fn is_launcher(bytes: &[u8]) -> bool {
    win16_module(bytes).is_some_and(|m| m.name().eq_ignore_ascii_case(MODULE))
        && bytes
            .windows(ARCHIVE.len())
            .any(|w| w.eq_ignore_ascii_case(ARCHIVE.as_bytes()))
}

/// How a later launcher (5.00.212 on) passes `-x1`, the setup's folder,
/// to the engine.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum SourceArgument {
    /// Earlier launchers don't pass `-x1`.
    #[default]
    None,
    /// InstallShield 5.0/5.1 (`\0 -x1\0`): `-x1D:\`.
    Unquoted,
    /// InstallShield 5.5 (`\0 -x1"\0`): `-x1"D:\"`.
    Quoted,
}

/// What a later launcher (5.00.212 on) adds to the engine's arguments,
/// each when its table of arguments has the entry. An earlier launcher's
/// is the default, which adds nothing.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct LaterArguments {
    /// `-x1`: the setup's folder.
    pub source: SourceArgument,
    /// `-q1`: the setup's language, when the setup names one.
    pub language: Option<u16>,
}

impl LaterArguments {
    /// What the launcher `bytes` in `setup_dir` adds.
    fn of(cpu: &mut Cpu, bytes: &[u8], setup_dir: &str) -> Self {
        let source = if has_argument(bytes, SOURCE_ARGUMENT) {
            SourceArgument::Unquoted
        } else if has_argument(bytes, QUOTED_SOURCE_ARGUMENT) {
            SourceArgument::Quoted
        } else {
            SourceArgument::None
        };
        LaterArguments {
            source,
            language: if has_argument(bytes, LANGUAGE_ARGUMENT) {
                language(cpu, setup_dir)
            } else {
                None
            },
        }
    }
}

/// The arguments the launcher gives the engine: the setup's script in
/// `setup_dir` and the temporary folder `temp`, both full DOS paths, and
/// what a later launcher adds (`later`).
pub fn engine_arguments(setup_dir: &str, temp: &str, later: LaterArguments) -> String {
    use std::fmt::Write;
    let setup_dir = setup_dir.trim_end_matches('\\');
    let temp = temp.trim_end_matches('\\');
    let mut arguments = format!("-f{}\\{}  -z1 -cx -x{}\\", setup_dir, SCRIPT, temp);
    match later.source {
        SourceArgument::None => {}
        SourceArgument::Unquoted => {
            let _ = write!(arguments, " -x1{}\\", setup_dir);
        }
        SourceArgument::Quoted => {
            let _ = write!(arguments, " -x1\"{}\\\"", setup_dir);
        }
    }
    if let Some(language) = later.language {
        let _ = write!(arguments, " -q1{:04x}", language);
    }
    arguments
}

/// Whether the table of arguments in the launcher `bytes` has `entry`.
fn has_argument(bytes: &[u8], entry: &[u8]) -> bool {
    bytes.windows(entry.len()).any(|w| w == entry)
}

/// The setup's language: `Default=` of the `[Languages]` of `SETUP.LID`
/// in `setup_dir`, a number in hex. None when the file isn't there or
/// doesn't name one.
fn language(cpu: &mut Cpu, setup_dir: &str) -> Option<u16> {
    let file = format!("{}\\{}", setup_dir, LANGUAGES);
    let value = super::kernel32::profile_value(cpu, file.as_bytes(), b"Languages", b"Default")?;
    u16::from_str_radix(std::str::from_utf8(&value).ok()?.trim(), 16).ok()
}

/// When the program `bytes`, at the DOS path `path`, is InstallShield's
/// setup launcher (`is_launcher`) with its engine archive beside it:
/// unpack the engine into the temporary folder, and return the engine's
/// DOS path and its arguments, which the built-in Windows starts it with
/// in the launcher's place. `own_arguments` are the launcher's own, which
/// go first.
pub fn engine(
    cpu: &mut Cpu,
    path: &str,
    bytes: &[u8],
    own_arguments: &str,
) -> Option<(String, String)> {
    if !is_launcher(bytes) {
        return None;
    }
    let setup_dir = path
        .rsplit_once('\\')
        .map_or("", |(dir, _)| dir)
        .to_string();
    let archive_path = format!("{}\\{}", setup_dir, ARCHIVE);
    if !cpu.bus.disk.is_file(&archive_path) {
        return None;
    }
    let data = cpu.bus.disk.file_data(&archive_path)?.read().ok()?;
    if !is_engine_archive(&data) {
        return None;
    }
    let say = |cpu: &mut Cpu, message: String| {
        cpu.bus.log_string(&format!("[W32] {}", message));
    };
    let archive = match EngineArchive::parse(&data) {
        Ok(archive) => archive,
        Err(e) => {
            say(cpu, format!("{}: {}", archive_path, e));
            return None;
        }
    };
    let engine = archive
        .files()
        .iter()
        .find(|f| f.name.eq_ignore_ascii_case(ENGINE))?;
    let temp = super::boot::temp_directory(cpu)?;
    for file in archive.files() {
        if file.name.eq_ignore_ascii_case(BOOT16) {
            continue;
        }
        let target = format!("{}\\{}", temp, file.extract_as.to_ascii_uppercase());
        let written = archive
            .read(&data, file)
            .map_err(|e| e.to_string())
            .and_then(|bytes| {
                let disk = &mut cpu.bus.disk;
                disk.write_whole_file(&target, &bytes, None)
                    .map_err(|code| format!("DOS error {:02X}h", code))
            });
        if let Err(e) = written {
            say(
                cpu,
                format!("can't unpack {} to {}: {}", file.name, target, e),
            );
            return None;
        }
    }
    say(
        cpu,
        format!(
            "{} is InstallShield's setup launcher: its engine runs",
            path
        ),
    );
    let engine = format!("{}\\{}", temp, engine.extract_as.to_ascii_uppercase());
    let later = LaterArguments::of(cpu, bytes, &setup_dir);
    // The launcher names the setup's folder by its 8.3 names, which have
    // no spaces to end unquoted `-f` (and unquoted `-x1`) values early.
    let source = super::kernel32::path::short_path(cpu, &setup_dir);
    let arguments = engine_arguments(&source, &temp, later);
    Some((engine, own_first(own_arguments, arguments)))
}

/// The engine's `arguments` with the launcher's own, `own`, before them,
/// as the launcher gives them. Blanks alone are no arguments.
pub fn own_first(own: &str, arguments: String) -> String {
    let own = own.trim();
    if own.is_empty() {
        arguments
    } else {
        format!("{} {}", own, arguments)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::win32::prepare;

    /// A Windows 3.1 program's headers, as small as `is_ne` reads.
    fn ne_program() -> Vec<u8> {
        let mut bytes = vec![0u8; 0x80];
        bytes[..2].copy_from_slice(b"MZ");
        bytes[0x3C] = 0x40;
        bytes[0x40..0x42].copy_from_slice(b"NE");
        bytes
    }

    /// A Windows 3.1 program, the module `module`, whose one segment
    /// holds `data`.
    fn module(module: &str, data: &[u8]) -> Vec<u8> {
        let mut b = rust_dos_ne::Builder::new(module, 0);
        b.segment(rust_dos_ne::SegmentSpec {
            data: data.to_vec(),
            ..Default::default()
        });
        b.build()
    }

    /// The smallest file `is_launcher` takes for a launcher.
    fn launcher() -> Vec<u8> {
        module("ISSET_SE", b"_INST32I.EX_\0")
    }

    /// A launcher marked as a program for OS/2.
    fn os2_launcher() -> Vec<u8> {
        let mut bytes = launcher();
        bytes[0x80 + 0x36] = rust_dos_ne::OS_OS2;
        bytes
    }

    /// A launcher whose file ends inside its segment, after the archive's
    /// name.
    fn cut_launcher() -> Vec<u8> {
        let mut data = b"_INST32I.EX_".to_vec();
        data.resize(80, 0);
        let mut bytes = module("ISSET_SE", &data);
        bytes.truncate(bytes.len() - 32);
        bytes
    }

    #[test]
    fn recognises_windows_3_programs() {
        assert!(is_ne(&ne_program()));
        let mut pe = ne_program();
        pe[0x40..0x42].copy_from_slice(b"PE");
        assert!(!is_ne(&pe));
        let mut far = ne_program();
        far[0x3C..0x40].copy_from_slice(&0xFFFF_FFFFu32.to_le_bytes());
        assert!(!is_ne(&far));
        assert!(!is_ne(b"MZ"));
    }

    #[test]
    fn unpacks_the_engine_beside_a_launcher() {
        let root = crate::test_dir::path("is-launcher");
        std::fs::create_dir_all(root.join("SETUP")).unwrap();
        let engine_bytes = b"MZ engine".repeat(50);
        let archive = rust_dos_installshield::write::engine_archive(&[
            ("INSTALL.EXE", "_INS0432._MP", &engine_bytes),
            ("zdata.dll", "zdata.dll", b"helper"),
            ("BOOT16.EXE", "_INJ0432._MP", b"MZ 16"),
        ]);
        std::fs::write(root.join("SETUP").join("_INST32I.EX_"), &archive).unwrap();
        let mut cpu = Cpu::new(root.clone());
        let (started, arguments) =
            engine(&mut cpu, "C:\\SETUP\\SETUP.EXE", &launcher(), "").unwrap();
        assert_eq!(started, "C:\\WINDOWS\\TEMP\\_INS0432._MP");
        assert_eq!(
            arguments,
            "-fC:\\SETUP\\SETUP.INS  -z1 -cx -xC:\\WINDOWS\\TEMP\\"
        );
        let temp = root.join("WINDOWS").join("TEMP");
        assert_eq!(
            std::fs::read(temp.join("_INS0432._MP")).unwrap(),
            engine_bytes
        );
        assert_eq!(std::fs::read(temp.join("ZDATA.DLL")).unwrap(), b"helper");
        assert!(!temp.join("_INJ0432._MP").exists());
        // A PE program, or a launcher without its archive, isn't one.
        let mut pe = launcher();
        pe[0x80..0x82].copy_from_slice(b"PE");
        assert_eq!(engine(&mut cpu, "C:\\SETUP\\SETUP.EXE", &pe, ""), None);
        assert_eq!(engine(&mut cpu, "C:\\SETUP.EXE", &launcher(), ""), None);
    }

    /// Another Windows 3.1 program beside the engine archive, such as the
    /// publisher's SETUP16.EXE of Carmen Sandiego USA (#2433), starts as
    /// a Win16 task from DOS. A file that is for OS/2 or can't be read
    /// runs its DOS stub, even with a launcher's module name and the
    /// archive's name in it. Nothing is unpacked for any of them. A
    /// launcher under another name, such as that game's _SETUP.EXE, is
    /// still one, and its engine starts.
    #[test]
    fn another_program_beside_the_archive_is_no_launcher() {
        let root = crate::test_dir::path("is-launcher-other");
        std::fs::create_dir_all(root.join("SETUP")).unwrap();
        let archive = rust_dos_installshield::write::engine_archive(&[(
            "INSTALL.EXE",
            "_INS0576._MP",
            &b"MZ engine".repeat(50),
        )]);
        std::fs::write(root.join("SETUP").join("_INST32I.EX_"), &archive).unwrap();
        let mut cpu = Cpu::new(root.clone());
        cpu.bus.win32.enabled = true;
        let other = "C:\\SETUP\\SETUP16.EXE";
        for windows in [
            module("SETUP16", b"\\_SETUP.EXE\0"),
            module("SETUP16", b"_INST32I.EX_\0"),
            module("ISSET_SE", b"_INST16.EX_\0"),
        ] {
            assert_eq!(engine(&mut cpu, other, &windows, ""), None);
            assert!(prepare(&mut cpu, other, &windows));
            let program = cpu.bus.win32.pending.take().unwrap();
            assert_eq!((program.path.as_str(), program.win16), (other, true));
        }
        for stub in [ne_program(), os2_launcher(), cut_launcher()] {
            assert_eq!(engine(&mut cpu, other, &stub, ""), None);
            assert!(!prepare(&mut cpu, other, &stub));
            assert!(cpu.bus.win32.pending.is_none());
        }
        let unpacked = root.join("WINDOWS").join("TEMP").join("_INS0576._MP");
        assert!(!unpacked.exists());
        let path = "C:\\SETUP\\_SETUP.EXE";
        assert!(prepare(&mut cpu, path, &launcher()));
        let program = cpu.bus.win32.pending.take().unwrap();
        let started = (program.path.as_str(), program.win16);
        assert_eq!(started, ("C:\\WINDOWS\\TEMP\\_INS0576._MP", false));
        assert!(unpacked.exists());
        // DOS opens the archive by its name in any case.
        let lower_case = module("ISSET_SE", b"_inst32i.ex_\0");
        assert!(engine(&mut cpu, path, &lower_case, "").is_some());
    }

    /// A launcher that a DOS program of a Windows program starts runs its
    /// DOS stub, and its engine isn't unpacked. Once that program has
    /// ended, the launcher's engine starts.
    #[test]
    fn a_launcher_in_a_dos_machine_runs_its_stub_and_unpacks_nothing() {
        let root = crate::test_dir::path("is-launcher-dos-machine");
        std::fs::create_dir_all(&root).unwrap();
        let archive = rust_dos_installshield::write::engine_archive(&[(
            "INSTALL.EXE",
            "_INS0576._MP",
            &b"MZ engine".repeat(50),
        )]);
        std::fs::write(root.join("_INST32I.EX_"), &archive).unwrap();
        let mut cpu = Cpu::new(root.clone());
        cpu.bus.win32.enabled = true;
        let unpacked = root.join("WINDOWS").join("TEMP").join("_INS0576._MP");
        *cpu.bus.win32.dosvm = crate::win32::dosvm::State::test_running();
        assert!(!prepare(&mut cpu, "C:\\SETUP.EXE", &launcher()));
        assert!(cpu.bus.win32.pending.is_none());
        assert!(!unpacked.exists());
        *cpu.bus.win32.dosvm = Default::default();
        assert!(prepare(&mut cpu, "C:\\SETUP.EXE", &launcher()));
        assert!(unpacked.exists());
    }

    /// A launcher that real-mode code starts while a Windows program runs,
    /// with no DOS machine, runs its DOS stub too, and its engine isn't
    /// unpacked. Once no Windows program runs, the launcher's engine
    /// starts.
    #[test]
    fn a_launcher_started_while_windows_runs_unpacks_nothing() {
        let root = crate::test_dir::path("is-launcher-real-mode");
        std::fs::create_dir_all(&root).unwrap();
        let archive = rust_dos_installshield::write::engine_archive(&[(
            "INSTALL.EXE",
            "_INS0576._MP",
            &b"MZ engine".repeat(50),
        )]);
        std::fs::write(root.join("_INST32I.EX_"), &archive).unwrap();
        let mut cpu = Cpu::new(root.clone());
        cpu.bus.win32.enabled = true;
        let unpacked = root.join("WINDOWS").join("TEMP").join("_INS0576._MP");
        cpu.bus.win32.processes.push(Default::default());
        assert!(!prepare(&mut cpu, "C:\\SETUP.EXE", &launcher()));
        assert!(cpu.bus.win32.pending.is_none());
        assert!(!unpacked.exists());
        cpu.bus.win32.processes.clear();
        assert!(prepare(&mut cpu, "C:\\SETUP.EXE", &launcher()));
        assert!(unpacked.exists());
    }

    /// The launcher's own command line goes to the engine before its
    /// arguments: The Sims' CD launcher starts `_s327.exe 1`, and the
    /// setup script stops unless its CMDLINE has the `1`.
    #[test]
    fn the_launchers_own_arguments_go_first() {
        let root = crate::test_dir::path("is-launcher-own-arguments");
        std::fs::create_dir_all(root.join("SETUP")).unwrap();
        let archive = rust_dos_installshield::write::engine_archive(&[(
            "INSTALL.EXE",
            "_INS5176._MP",
            &b"MZ engine".repeat(50),
        )]);
        std::fs::write(root.join("SETUP").join("_INST32I.EX_"), &archive).unwrap();
        let mut cpu = Cpu::new(root.clone());
        let path = "C:\\SETUP\\_S327.EXE";
        let (_, arguments) = engine(&mut cpu, path, &launcher(), " 1").unwrap();
        assert_eq!(
            arguments,
            "1 -fC:\\SETUP\\SETUP.INS  -z1 -cx -xC:\\WINDOWS\\TEMP\\"
        );
        // Blanks alone are no arguments.
        let (_, arguments) = engine(&mut cpu, path, &launcher(), "  ").unwrap();
        assert_eq!(
            arguments,
            "-fC:\\SETUP\\SETUP.INS  -z1 -cx -xC:\\WINDOWS\\TEMP\\"
        );
        // From DOS, the command tail is in the PSP only after `prepare`,
        // once the launcher has loaded: the engine gets it as it starts.
        cpu.bus.win32.enabled = true;
        cpu.current_psp = 0x1000;
        cpu.set_command_tail(0x1000, "");
        assert!(prepare(&mut cpu, path, &launcher()));
        let program = cpu.bus.win32.pending.take().unwrap();
        cpu.set_command_tail(0x1000, "1");
        let line = crate::win32::command_line(&mut cpu, &program);
        assert_eq!(line, format!("C:\\WINDOWS\\TEMP\\_INS5176._MP 1 {arguments}"));
        cpu.set_command_tail(0x1000, "");
        let line = crate::win32::command_line(&mut cpu, &program);
        assert_eq!(line, format!("C:\\WINDOWS\\TEMP\\_INS5176._MP {arguments}"));
    }

    /// A setup in folders whose long names have spaces is named by their
    /// 8.3 names, as Windows 98 SE's launcher names The Gungan Frontier's
    /// (`tests/win32/data/installshield-handoff.md`): here a host
    /// folder's.
    #[test]
    fn a_later_launcher_keeps_a_spaced_source_path_in_one_argument() {
        let root = crate::test_dir::path("is-launcher-spaced-source");
        let setup = root.join("Setup Files").join("Quick Time");
        std::fs::create_dir_all(&setup).unwrap();
        let archive = rust_dos_installshield::write::engine_archive(&[(
            "INSTALL.EXE",
            "_INS0432._MP",
            &b"MZ engine".repeat(50),
        )]);
        std::fs::write(setup.join("_INST32I.EX_"), archive).unwrap();
        let mut cpu = Cpu::new(root);
        let (_, arguments) = engine(
            &mut cpu,
            "C:\\Setup Files\\Quick Time\\SETUP.EXE",
            &launcher_with(&[" -x1"]),
            "",
        )
        .unwrap();
        assert_eq!(
            arguments,
            concat!(
                "-fC:\\SETUPF~1\\QUICKT~1\\SETUP.INS  -z1 -cx ",
                "-xC:\\WINDOWS\\TEMP\\ -x1C:\\SETUPF~1\\QUICKT~1\\"
            )
        );
    }

    /// On a CD, the 8.3 names are the disc's ISO 9660 names, and its
    /// Joliet names are the long ones, as The Gungan Frontier's CD has
    /// them.
    #[test]
    fn a_launcher_on_a_cd_names_the_setup_by_its_iso_names() {
        let root = crate::test_dir::path("is-launcher-cd-source");
        std::fs::create_dir_all(&root).unwrap();
        let archive = rust_dos_installshield::write::engine_archive(&[(
            "INSTALL.EXE",
            "_INS0432._MP",
            &b"MZ engine".repeat(50),
        )]);
        let mut files = crate::memfs::MemFs::new();
        files.insert("LUCASLEA\\THEGUNGA\\_INST32I.EX_", archive);
        files.set_long_name("LUCASLEA", "Lucas Learning Folder");
        files.set_long_name("LUCASLEA\\THEGUNGA", "The Gungan Frontier");
        let mut cpu = Cpu::new(root);
        cpu.bus.disk.mount_memory(3, files, "gungan").unwrap();
        let (_, arguments) = engine(
            &mut cpu,
            "D:\\Lucas Learning Folder\\The Gungan Frontier\\SETUP.EXE",
            &launcher_with(&[" -x1"]),
            "",
        )
        .unwrap();
        assert_eq!(
            arguments,
            concat!(
                "-fD:\\LUCASLEA\\THEGUNGA\\SETUP.INS  -z1 -cx ",
                "-xC:\\WINDOWS\\TEMP\\ -x1D:\\LUCASLEA\\THEGUNGA\\"
            )
        );
    }

    #[test]
    fn gives_the_engine_the_launchers_command_line() {
        assert_eq!(
            engine_arguments("E:", "C:\\WINDOWS\\TEMP", LaterArguments::default()),
            "-fE:\\SETUP.INS  -z1 -cx -xC:\\WINDOWS\\TEMP\\"
        );
        assert_eq!(
            engine_arguments("D:\\SETUP\\", "C:\\TEMP\\", LaterArguments::default()),
            "-fD:\\SETUP\\SETUP.INS  -z1 -cx -xC:\\TEMP\\"
        );
        // A later launcher's, as Xenocracy's gave it on Windows 98 SE.
        let later = LaterArguments {
            source: SourceArgument::Unquoted,
            language: Some(9),
        };
        assert_eq!(
            engine_arguments("D:", "C:\\WINDOWS\\TEMP", later),
            "-fD:\\SETUP.INS  -z1 -cx -xC:\\WINDOWS\\TEMP\\ -x1D:\\ -q10009"
        );
        // InstallShield 5.5's launcher quotes -x1, trimming any trailing
        // backslash before adding the single one inside the quotes.
        let quoted = LaterArguments {
            source: SourceArgument::Quoted,
            language: Some(9),
        };
        assert_eq!(
            engine_arguments("D:", "C:\\WINDOWS\\TEMP", quoted),
            "-fD:\\SETUP.INS  -z1 -cx -xC:\\WINDOWS\\TEMP\\ -x1\"D:\\\" -q10009"
        );
        let quoted_no_language = LaterArguments {
            language: None,
            ..quoted
        };
        assert_eq!(
            engine_arguments("D:\\SETUP\\", "C:\\TEMP\\", quoted_no_language),
            "-fD:\\SETUP\\SETUP.INS  -z1 -cx -xC:\\TEMP\\ -x1\"D:\\SETUP\\\""
        );
        let no_language = LaterArguments {
            language: None,
            ..later
        };
        assert_eq!(
            engine_arguments("D:\\SETUP", "C:\\TEMP", no_language),
            "-fD:\\SETUP\\SETUP.INS  -z1 -cx -xC:\\TEMP\\ -x1D:\\SETUP\\"
        );
        // Languages past 9 are hex, as the launcher's %04x writes them.
        let french = LaterArguments {
            language: Some(0x0C),
            ..later
        };
        assert_eq!(
            engine_arguments("D:", "C:\\TEMP", french),
            "-fD:\\SETUP.INS  -z1 -cx -xC:\\TEMP\\ -x1D:\\ -q1000c"
        );
    }

    /// A launcher whose table of arguments has `entries`, each ending in
    /// a zero, after the rest of the file.
    fn launcher_with(entries: &[&str]) -> Vec<u8> {
        let mut bytes = launcher();
        for entry in [" -f", " -z1", " -cx", " -x"].iter().chain(entries) {
            bytes.extend_from_slice(entry.as_bytes());
            bytes.push(0);
        }
        bytes
    }

    #[test]
    fn a_later_launcher_names_the_setups_folder_and_language() {
        let root = crate::test_dir::path("is-launcher-source");
        let setup = root.join("SETUP");
        std::fs::create_dir_all(&setup).unwrap();
        let archive = rust_dos_installshield::write::engine_archive(&[(
            "INSTALL.EXE",
            "_INS0566._MP",
            &b"MZ engine".repeat(50),
        )]);
        std::fs::write(setup.join("_INST32I.EX_"), &archive).unwrap();
        let mut cpu = Cpu::new(root.clone());
        let later = launcher_with(&[" -x1", " -q1%04x", " -m"]);
        let path = "C:\\SETUP\\SETUP.EXE";
        // Without SETUP.LID there is no language to give.
        let (_, arguments) = engine(&mut cpu, path, &later, "").unwrap();
        assert_eq!(
            arguments,
            "-fC:\\SETUP\\SETUP.INS  -z1 -cx -xC:\\WINDOWS\\TEMP\\ -x1C:\\SETUP\\"
        );
        std::fs::write(
            setup.join("SETUP.LID"),
            "[Languages]\r\nkey0=0007\r\nkey1=0009\r\nDefault=0009\r\ncount=2\r\n",
        )
        .unwrap();
        let (_, arguments) = engine(&mut cpu, path, &later, "").unwrap();
        assert_eq!(
            arguments,
            "-fC:\\SETUP\\SETUP.INS  -z1 -cx -xC:\\WINDOWS\\TEMP\\ -x1C:\\SETUP\\ -q10009"
        );
        // An earlier launcher gives neither, SETUP.LID or not, and only a
        // whole entry counts.
        for earlier in [&[" -m"][..], &[" -x10", " -x1\"0", " -q1%04xx"]] {
            let (_, arguments) = engine(&mut cpu, path, &launcher_with(earlier), "").unwrap();
            assert_eq!(
                arguments,
                "-fC:\\SETUP\\SETUP.INS  -z1 -cx -xC:\\WINDOWS\\TEMP\\"
            );
        }
        // A Default= that isn't a number in hex names no language.
        std::fs::write(
            setup.join("SETUP.LID"),
            "[Languages]\r\nkey0=0009\r\nDefault=English\r\ncount=1\r\n",
        )
        .unwrap();
        let (_, arguments) = engine(&mut cpu, path, &later, "").unwrap();
        assert_eq!(
            arguments,
            "-fC:\\SETUP\\SETUP.INS  -z1 -cx -xC:\\WINDOWS\\TEMP\\ -x1C:\\SETUP\\"
        );
    }

    /// InstallShield 5.5's launcher (such as Battleship: Surface Thunder's)
    /// stores ` -x1"` followed by `"` in its argument table instead of
    /// ` -x1`, and quotes the setup's folder in `-x1"<dir>\"`.
    #[test]
    fn an_installshield_55_launcher_quotes_the_source_folder() {
        let root = crate::test_dir::path("is-launcher-55-quoted-source");
        let setup = root.join("SETUP");
        std::fs::create_dir_all(&setup).unwrap();
        let archive = rust_dos_installshield::write::engine_archive(&[(
            "INSTALL.EXE",
            "_INS5576._MP",
            &b"MZ engine".repeat(50),
        )]);
        std::fs::write(setup.join("_INST32I.EX_"), &archive).unwrap();
        std::fs::write(
            setup.join("SETUP.LID"),
            "[Languages]\r\nkey0=0009\r\nDefault=0009\r\ncount=1\r\n",
        )
        .unwrap();
        let mut cpu = Cpu::new(root);
        let launcher_55 = launcher_with(&[" -x1\"", "\"", " -q1%04x", " -m"]);
        let (started, arguments) =
            engine(&mut cpu, "C:\\SETUP\\SETUP.EXE", &launcher_55, "").unwrap();
        assert_eq!(started, "C:\\WINDOWS\\TEMP\\_INS5576._MP");
        assert_eq!(
            arguments,
            "-fC:\\SETUP\\SETUP.INS  -z1 -cx -xC:\\WINDOWS\\TEMP\\ -x1\"C:\\SETUP\\\" -q10009"
        );
    }
}
