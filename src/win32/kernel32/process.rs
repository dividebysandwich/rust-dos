//! Processes: starting a program as a process of its own, finding one by
//! its id, and what a process learns of how it was started.

use super::threads::{process_of, thread_of};
use super::{ERROR_INVALID_HANDLE, ERROR_INVALID_PARAMETER, FALSE, TRUE, set_error, string_at};
use crate::cpu::Cpu;
use crate::win32::directories::{self, Directories};
use crate::win32::memory::{Memory, PAGE, PRIVATE, SYSTEM};
use crate::win32::object;
use crate::win32::task::{self, Next, Task};
use crate::win32::{ConsoleLaunch, create_process_from, dosvm, launcher, process};

const ERROR_FILE_NOT_FOUND: u32 = 2;
const ERROR_BAD_PATHNAME: u32 = 161;
const ERROR_NOT_ENOUGH_MEMORY: u32 = 8;
const ERROR_BAD_EXE_FORMAT: u32 = 193;
const ERROR_NOACCESS: u32 = 998;
const ERROR_DLL_NOT_FOUND: u32 = 1157;

const CREATE_SUSPENDED: u32 = 4;
pub(crate) const DETACHED_PROCESS: u32 = 8;
pub(crate) const CREATE_NEW_CONSOLE: u32 = 16;
const STARTF_USESHOWWINDOW: u32 = 1;
const STARTF_USESTDHANDLES: u32 = 0x100;
const SW_SHOWNORMAL: u16 = 1;

/// STARTUPINFOA's size and fields.
pub(crate) const STARTUPINFO_SIZE: u32 = 68;

/// Whether `startup`, what a process was started with, gives it standard
/// handles: STARTF_USESTDHANDLES.
pub(crate) fn gives_std_handles(startup: &[u8]) -> bool {
    startup
        .get(SI_FLAGS as usize..SI_FLAGS as usize + 4)
        .is_some_and(|f| u32::from_le_bytes(f.try_into().unwrap()) & STARTF_USESTDHANDLES != 0)
}
const SI_RESERVED: u32 = 4;
const SI_DESKTOP: u32 = 8;
const SI_TITLE: u32 = 12;
const SI_FLAGS: u32 = 44;
const SI_SHOW_WINDOW: u32 = 48;
const SI_CB_RESERVED2: u32 = 50;
const SI_RESERVED2: u32 = 52;
const SI_STD_INPUT: u32 = 56;

/// The handle number the parent supplied for the given stream.
pub(crate) fn startup_handle(startup: &[u8], stream: usize) -> u32 {
    let at = SI_STD_INPUT as usize + stream * 4;
    u32::from_le_bytes(startup[at..at + 4].try_into().unwrap())
}

/// The program a command line names first, as Windows finds it with no
/// application name (`program_in_line`).
pub struct ProgramInLine<'a> {
    /// Its DOS path, with ".EXE" added if the line gave no extension.
    pub path: String,
    /// The text of the line that names it, without quotes.
    pub name: &'a str,
    /// The rest of the line: after the closing quote of a quoted name
    /// (empty if it has none), else right after the name.
    pub args: &'a str,
    quoted: bool,
}

impl ProgramInLine<'_> {
    /// The command line the program gets for `line`, the line it was
    /// found in: with its name put in quotes if it was found past a space
    /// or tab, as Windows 98 SE does. WinExec of
    /// C:\Program Files\XENO\xeno3dfx.exe -ar3 gives the game
    /// "C:\Program Files\XENO\xeno3dfx.exe" -ar3 for GetCommandLineA.
    /// The C runtime skips an unquoted program name up to its first blank
    /// to find WinMain's command line, and would take the rest of the
    /// path for arguments. That line is built anew, so blanks before the
    /// name go; any other line is given as it is. CreateProcessA has
    /// already dropped the blanks before the name (`spawn_in`).
    pub fn command_line(&self, line: &str) -> String {
        if self.quoted || !self.name.contains([' ', '\t']) {
            return line.to_string();
        }
        format!("\"{}\"{}", self.name, self.args)
    }
}

/// The program a command line names first, as Windows finds it with no
/// application name. That is the quoted name, or for an unquoted one,
/// the line up to each space or tab in turn, the shortest first, until
/// one is a program (`find_program`). "C:\Program Files\Game\Game.exe -x"
/// tries C:\Program, C:\Program Files\Game\Game.exe and stops there.
/// Blanks before the name are skipped; CreateProcessA has a rule of its
/// own for a line that has them (`program_after_blanks`).
pub(super) fn program_in_line<'a>(cpu: &mut Cpu, line: &'a str) -> Option<ProgramInLine<'a>> {
    let line = line.trim_start();
    if let Some(rest) = line.strip_prefix('"') {
        let (name, args) = rest.split_once('"').unwrap_or((rest, ""));
        let path = find_program(cpu, name)?;
        return Some(ProgramInLine {
            path,
            name,
            args,
            quoted: true,
        });
    }
    let (path, end) = line
        .match_indices([' ', '\t'])
        .map(|(i, _)| i)
        .chain([line.len()])
        .filter(|&i| i > 0 && !line[..i].ends_with([' ', '\t']))
        .find_map(|end| Some((find_program(cpu, &line[..end])?, end)))?;
    let (name, args) = line.split_at(end);
    Some(ProgramInLine {
        path,
        name,
        args,
        quoted: false,
    })
}

/// The program of a command line that began with blanks, which `line`
/// no longer has. Windows 98 SE drops them, so the program doesn't see
/// them in GetCommandLineA, and then takes the name only up to the next
/// blank: with a blank in front, C:\PRB\A B\CHILD.EXE starts C:\PRB\A.EXE
/// or nothing. It finds no name in quotes there, such as
/// "C:\PRB\CHILD.EXE". CreateProcessA, WinExec and ShellExecuteExA of a
/// file with a registered command do the same, and the first two start a
/// batch file so too (fixtures/probe-command-line). LEGO
/// Creator: Knights' Kingdom's setup starts DirectX Media's package with
/// " dxmedia -NQ -id:legocreator", whose parser takes the text up to the
/// first blank as its own name.
fn program_after_blanks<'a>(cpu: &mut Cpu, line: &'a str) -> Option<ProgramInLine<'a>> {
    let (name, args) = line.split_at(line.find([' ', '\t']).unwrap_or(line.len()));
    if name.is_empty() || name.contains('"') {
        return None;
    }
    let path = find_program(cpu, name)?;
    Some(ProgramInLine {
        path,
        name,
        args,
        quoted: false,
    })
}

/// The DOS path of the program `name`, with ".EXE" added if it has no
/// extension: there if it starts with a drive, a backslash, ".\" or
/// "..\", else where SearchPathA looks (the running program's directory,
/// the current one, the system and Windows directories, then PATH), also
/// for a relative path such as DISK1\SETUP.EXE. A directory isn't a
/// program, so a name that is one isn't found.
fn find_program(cpu: &mut Cpu, name: &str) -> Option<String> {
    let file = name.rsplit(['\\', '/']).next().unwrap_or(name);
    let name = if file.contains('.') {
        name.to_string()
    } else {
        format!("{}.EXE", name)
    };
    let found = super::path::search(cpu, None, &name)?;
    Some(cpu.program_path(&super::path::dos_path(&found)))
}

/// The DOS path of the program `name` that CreateProcessA's
/// lpApplicationName gives, or the error. Windows 98 SE completes the
/// name from the current directory alone and adds no extension: a program
/// of that name in the running program's directory, in the Windows
/// directories or on PATH isn't found, and nor is NAME for NAME.EXE, or
/// "C:NAME.EXE" without a path after the drive. A directory gives error 5
/// and a file without an extension 1157 (fixtures/probe-application-name).
/// The setup of Sydney 2000 is SETUP.EXE in the CD's root, which goes to
/// DISK1 and starts the "setup.exe" there.
fn program_given(cpu: &mut Cpu, name: &str) -> Result<String, u32> {
    const ERROR_ACCESS_DENIED: u32 = 5;
    let after_drive = name.as_bytes().get(1..).and_then(|n| n.strip_prefix(b":"));
    if name.is_empty() || after_drive.is_some_and(|n| !n.starts_with(b"\\") && !n.starts_with(b"/"))
    {
        return Err(ERROR_FILE_NOT_FOUND);
    }
    let full = super::path::full_path(cpu, name);
    let path = super::path::dos_path(&full);
    if !cpu.bus.disk.is_file(&path) {
        return Err(if crate::win32::kernel32::is_directory(cpu, &full) {
            ERROR_ACCESS_DENIED
        } else {
            ERROR_FILE_NOT_FOUND
        });
    }
    if !has_extension(&path) {
        return Err(ERROR_DLL_NOT_FOUND);
    }
    Ok(cpu.program_path(&path))
}

/// Whether the file at the DOS path `path` has an extension. CreateProcessA
/// starts none without one: PLAIN as the program and "PLAIN." in the
/// command line both give error 1157 for a program that is there
/// (fixtures/probe-application-name).
fn has_extension(path: &str) -> bool {
    let file = path.rsplit('\\').next().unwrap_or(path);
    file.split_once('.')
        .is_some_and(|(_, extension)| !extension.is_empty())
}

/// The environment block at `at`: "NAME=value" strings, each ended by a
/// zero, the last by two.
fn environment_at(cpu: &mut Cpu, mut at: u32) -> Option<Vec<String>> {
    let mut strings = Vec::new();
    loop {
        let s = string_at(cpu, at)?;
        if s.is_empty() {
            return Some(strings);
        }
        at += crate::dosstr::to_bytes(&s).len() as u32 + 1;
        strings.push(s);
    }
}

/// CreateProcessA(application, command line, process attributes, thread
/// attributes, inherit, flags, environment, directory, startup info,
/// process information): the program as a process of its own, which runs
/// beside its parent. The process information gets the handles of the
/// process and its main thread, and their ids.
pub(super) fn create_process_a(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[
        app_at,
        line_at,
        _,
        _,
        inherit,
        flags,
        env_at,
        directory_at,
        startup_at,
        info_at,
    ] = args
    else {
        unreachable!()
    };
    if flags & (DETACHED_PROCESS | CREATE_NEW_CONSOLE) == DETACHED_PROCESS | CREATE_NEW_CONSOLE {
        set_error(cpu, ERROR_INVALID_PARAMETER);
        return Some(FALSE);
    }
    let app = match app_at {
        0 => None,
        at => Some(string_at(cpu, at)?),
    };
    let line = match line_at {
        0 => None,
        at => Some(string_at(cpu, at)?),
    };
    let mut startup = vec![0u8; STARTUPINFO_SIZE as usize];
    if startup_at != 0 {
        cpu.bus.guest_read_bytes(startup_at, &mut startup);
    }
    // The C runtime's block (lpReserved2) goes to the child after it.
    let field = |i: u32| u32::from_le_bytes(startup[i as usize..][..4].try_into().unwrap());
    let size = u16::from_le_bytes([startup[50], startup[51]]) as usize;
    if field(SI_RESERVED2) != 0 && size != 0 {
        let mut block = vec![0u8; size];
        cpu.bus.guest_read_bytes(field(SI_RESERVED2), &mut block);
        startup.extend_from_slice(&block);
    }
    if cpu.bus.guest_faulted() {
        return None;
    }
    let environment = match env_at {
        0 => None,
        at => Some(environment_at(cpu, at)?),
    };
    let directory = match directory_at {
        0 => None,
        at => Some(string_at(cpu, at)?),
    };
    if !cpu.bus.guest_probe(info_at, 16, true) {
        return None;
    }
    let (app, line, directory) = (app.as_deref(), line.as_deref(), directory.as_deref());
    let inherit = inherit != 0;
    let spawned = spawn_in(cpu, app, line, environment, inherit, flags, startup, directory);
    match spawned {
        Ok(info) => {
            for (i, value) in info.into_iter().enumerate() {
                cpu.bus.guest_write_32(info_at + 4 * i as u32, value);
            }
            set_error(cpu, 0);
            Some(TRUE)
        }
        Err(code) => {
            // The call's own line shows only the strings' addresses. The
            // directory is the cause of ERROR_DIRECTORY, so it goes in too.
            let quoted = |s: Option<&str>| s.map_or("none".into(), |s| format!("\"{s}\""));
            cpu.bus.log_string(&format!(
                "[W32] CreateProcessA failed with error {code}: application {}, \
                 command line {}, directory {}",
                quoted(app),
                quoted(line),
                quoted(directory),
            ));
            set_error(cpu, code);
            Some(FALSE)
        }
    }
}

/// Start the program `app`, or the one the command line `line` names
/// first, as CreateProcessA does, with `environment` or the running
/// process's, all its handles if `inherit`, and `startup`: a STARTUPINFOA
/// and after it the C runtime's block that lpReserved2 points to, if
/// there is one. The handles of the process and its main thread, and
/// their ids; or the error. A Win32 program that starts a DOS program
/// goes on, and the DOS program starts later. A Win16 task's starts once
/// the service that called this has returned, and the task goes on when
/// it has ended (dosvm.rs).
pub(crate) fn spawn(
    cpu: &mut Cpu,
    app: Option<&str>,
    line: Option<&str>,
    environment: Option<Vec<String>>,
    inherit: bool,
    flags: u32,
    startup: Vec<u8>,
) -> Result<[u32; 4], u32> {
    spawn_in(cpu, app, line, environment, inherit, flags, startup, None)
}

/// `spawn` with CreateProcessA's lpCurrentDirectory, `directory`: the
/// folder the program starts in, or ERROR_DIRECTORY when it isn't one.
/// The program is looked for from the caller's current directory, and
/// starts in `directory` with the caller's current directories on the
/// other drives (win32/directories.rs), as on Windows.
#[allow(clippy::too_many_arguments)]
fn spawn_in(
    cpu: &mut Cpu,
    app: Option<&str>,
    line: Option<&str>,
    environment: Option<Vec<String>>,
    inherit: bool,
    flags: u32,
    startup: Vec<u8>,
    directory: Option<&str>,
) -> Result<[u32; 4], u32> {
    const ERROR_DIRECTORY: u32 = 267;
    match directory {
        // tests/win32/data/win98-path-more.txt.
        Some("") => return Err(super::path::ERROR_BAD_PATHNAME),
        Some(directory) if !crate::win32::kernel32::is_directory(cpu, directory) => {
            return Err(ERROR_DIRECTORY);
        }
        _ => {}
    }
    let given = match app {
        Some(app) => Some((program_given(cpu, app)?, app)),
        None => None,
    };
    let line_decides = given.as_ref().is_some_and(|(path, _)| {
        let com = path.ends_with(".COM");
        path.ends_with(".BAT")
            || com
                && cpu
                    .peek_program_file(path)
                    .is_some_and(|file| dosvm::is_program(path, &file))
    });
    // The program, its command line and the arguments in that.
    let (path, line, arguments, launch_name) = match (given, line) {
        // With a batch file or a DOS .COM, what the line names runs: BAT.BAT
        // with "ONLY.BAT a" runs ONLY.BAT. "BAT a", "argv0 a" and a line
        // that begins with a blank give error 2
        // (fixtures/probe-application-name, lines.c).
        (Some(_), Some(line)) if line_decides => {
            let found = if line.starts_with([' ', '\t']) {
                None
            } else {
                program_in_line(cpu, line)
            };
            let found = found.ok_or(ERROR_FILE_NOT_FOUND)?;
            let command_line = found.command_line(line);
            (found.path, command_line, found.args, found.name)
        }
        // Given the program, Windows passes the line on as it is.
        (Some((path, app)), line) => {
            let arguments = line.map_or("", arguments_in);
            let line = match line {
                Some(line) => line.to_string(),
                // Without a line, the program gets its path, in quotes
                // if it has a blank (fixtures/probe-command-line).
                None if path.contains([' ', '\t']) => format!("\"{path}\""),
                None => path.clone(),
            };
            (path, line, arguments, app)
        }
        (None, Some(line)) => {
            let name_on = line.trim_start_matches([' ', '\t']);
            if name_on.is_empty() {
                // A line of blanks only (fixtures/probe-command-line).
                return Err(ERROR_BAD_PATHNAME);
            }
            let found = if name_on.len() == line.len() {
                program_in_line(cpu, line)
            } else {
                program_after_blanks(cpu, name_on)
            };
            let found = found.ok_or(ERROR_FILE_NOT_FOUND)?;
            if !has_extension(&found.path) {
                return Err(ERROR_DLL_NOT_FOUND);
            }
            let command_line = found.command_line(name_on);
            (found.path, command_line, found.args, found.name)
        }
        (None, None) => return Err(ERROR_INVALID_PARAMETER),
    };
    let environment = environment.unwrap_or_else(|| process(cpu).environment.clone());
    // A Windows program's loader reads its image; a DOS program's
    // headers show what it is, and the DOS machine's EXEC reads the rest.
    let file = cpu.peek_program_file(&path).ok_or(ERROR_FILE_NOT_FOUND)?;
    let read = if dosvm::is_program(&path, &file) {
        crate::diskio::headers_len(&file)
    } else {
        crate::diskio::program_image_len(&file, true)
    };
    cpu.charge_program_read(&path, read as u32);
    if dosvm::is_program(&path, &file) {
        // A DOS program runs in a DOS machine (dosvm.rs): a Win16 task's
        // once the caller's call has returned, a Win32 program's later.
        let own_console = flags & (DETACHED_PROCESS | CREATE_NEW_CONSOLE) != 0;
        let shares = !own_console && crate::win16::current_task(cpu).is_none();
        let console = process(cpu).console.0.filter(|_| shares);
        let given = &environment;
        // Those of STARTUPINFO, or else the caller's own, but not in a
        // console of its own (cases c1 to c8 of
        // fixtures/probe-dos-starts-windows); none for a Win16 task's DOS
        // program.
        let std = if gives_std_handles(&startup) {
            [0, 1, 2].map(|i| startup_handle(&startup, i))
        } else if own_console || crate::win16::in_win16(cpu) {
            [0; 3]
        } else {
            process(cpu).std
        };
        let std = std.map(|handle| object::resolve(cpu, handle));
        let spawned = dosvm::spawn(cpu, &path, arguments, given, directory, console, std)?;
        cpu.almanac.last_program = Some(path);
        return Ok(handles(cpu, spawned.process, spawned.thread));
    }
    // A Windows program takes the directories DOS has as it is made:
    // its parent's, or those with `directory` current.
    let Some(directory) = directory else {
        return spawn_windows(
            cpu,
            &path,
            &line,
            arguments,
            launch_name,
            &file,
            environment,
            inherit,
            flags,
            startup,
        );
    };
    let own = Directories::with_directory(cpu, directory).map_err(|_| ERROR_DIRECTORY)?;
    let parent = Directories::now(cpu);
    directories::put_back(cpu, own);
    let spawned = spawn_windows(
        cpu,
        &path,
        &line,
        arguments,
        launch_name,
        &file,
        environment,
        inherit,
        flags,
        startup,
    );
    directories::put_back(cpu, parent);
    spawned
}

/// `spawn_in` for the Windows program at `path`, its file `file`, with
/// the command line `line` and the `arguments` in it.
#[allow(clippy::too_many_arguments)]
fn spawn_windows(
    cpu: &mut Cpu,
    path: &str,
    line: &str,
    arguments: &str,
    launch_name: &str,
    file: &[u8],
    environment: Vec<String>,
    inherit: bool,
    flags: u32,
    mut startup: Vec<u8>,
) -> Result<[u32; 4], u32> {
    let path = path.to_string();
    if launcher::is_ne(file) {
        // InstallShield's setup launcher starts its 32-bit engine in its
        // place, as from the DOS prompt (`launcher`). Windows 98's waits
        // for the engine before it ends, so what waits for the launcher
        // waits for the engine here.
        if let Some((engine, engine_arguments)) = launcher::engine(cpu, &path, file, arguments) {
            let line = format!("{} {}", engine, engine_arguments);
            let environment = Some(environment);
            let spawned = spawn(
                cpu,
                Some(&engine),
                Some(&line),
                environment,
                inherit,
                flags,
                startup,
            );
            // The almanac knows the setup by its launcher, which stays on
            // the disc, not by the engine it unpacks to a temporary folder.
            if spawned.is_ok() {
                cpu.almanac.last_program = Some(path);
            }
            return spawned;
        }
        let spawned = spawn_win16(cpu, &path, file, arguments, environment, &startup);
        if spawned.is_ok() {
            cpu.almanac.last_program = Some(path);
        }
        return spawned;
    }
    let fields = startup.clone();
    let field = |i: u32| u32::from_le_bytes(fields[i as usize..][..4].try_into().unwrap());
    // The child's own copy: no strings or data of the parent's, and the
    // C runtime's block where GetStartupInfoA puts it.
    for i in [SI_RESERVED, SI_DESKTOP, SI_TITLE, SI_RESERVED2] {
        startup[i as usize..i as usize + 4].fill(0);
    }
    startup[..4].copy_from_slice(&STARTUPINFO_SIZE.to_le_bytes());
    let block = (startup.len() - STARTUPINFO_SIZE as usize) as u16;
    startup[SI_CB_RESERVED2 as usize..][..2].copy_from_slice(&block.to_le_bytes());
    let mut inherited: Vec<(u32, u32)> = if inherit {
        process(cpu).handles.inheritable().collect()
    } else {
        Vec::new()
    };
    // The objects of the child's standard handles: with
    // STARTF_USESTDHANDLES, those STARTUPINFO names, and none for one that
    // isn't open. Without it the parent offers its own. A GUI child
    // can take pipes but no console handles (`create_process_from`).
    // Windows 98 SE gives a GUI child none for a NULL handle,
    // INVALID_HANDLE_VALUE or an unknown handle with the flag
    // (fixtures/probe-gui-std-handles). A console child falls back
    // to DOS's handles.
    // Object 0 is an object like any other, the first program's process,
    // so it can't stand for none. The Win16 process passes none, though it
    // has DOS's handles: a Win32 GUI program that a Windows 3.1 task
    // starts has none on Windows 98 SE (the probe's `win16` run).
    let separate_console = flags & (DETACHED_PROCESS | CREATE_NEW_CONSOLE) != 0
        && rust_dos_pe::Headers::parse(file)
            .is_ok_and(|h| h.subsystem == rust_dos_pe::SUBSYSTEM_CONSOLE);
    if separate_console {
        inherited.retain(|&(handle, _)| super::console::console_of(cpu, handle).is_none());
    }
    let standards = if field(SI_FLAGS) & STARTF_USESTDHANDLES != 0 {
        [0, 1, 2].map(|i: u32| field(SI_STD_INPUT + 4 * i))
    } else if crate::win16::in_win16(cpu) {
        [0; 3]
    } else {
        process(cpu).std
    };
    // A separate or detached child keeps redirected streams. Only an
    // inherited console passes down its console standard handles.
    let std = standards.map(|handle| {
        if separate_console && super::console::console_of(cpu, handle).is_some() {
            None
        } else {
            object::resolve(cpu, handle)
        }
    });
    let suspended = flags & CREATE_SUSPENDED != 0;
    let console = if flags & DETACHED_PROCESS != 0 {
        ConsoleLaunch::Detached(field(SI_TITLE))
    } else if flags & CREATE_NEW_CONSOLE != 0 {
        ConsoleLaunch::Allocate(field(SI_TITLE), launch_name)
    } else {
        ConsoleLaunch::Inherit(field(SI_TITLE), Some(launch_name))
    };
    let created = create_process_from(
        cpu,
        &path,
        line,
        file,
        environment,
        inherited,
        std,
        startup,
        suspended,
        false,
        console,
    )
    .map_err(|message| {
        cpu.bus.log_string(&format!("[W32] {}", message));
        ERROR_BAD_EXE_FORMAT
    })?;
    // The program Explorer, a game's launcher or its autorun started is
    // the one the settings window asks the almanac about, as one started
    // from the DOS prompt is (exec.rs's `load_program`). The built-in
    // Windows's own programs (dll_files.rs), such as the Explorer or the
    // Notepad a setup starts as it ends, leave the program before them:
    // the almanac knows nothing of them.
    if !cpu.bus.disk.is_system_entry(&path) {
        cpu.almanac.last_program = Some(path);
    }
    let parent = process(cpu).id;
    set_parent(cpu, created.process.1, parent);
    let pid = created.process.1;
    let mut processes = cpu.bus.win32.processes.iter();
    let child = processes.find(|p| p.id == pid);
    let (shows, gui) = child.map_or((false, false), |p| {
        (
            crate::win32::shows_console(&cpu.bus.win32, p),
            p.console.0.is_none(),
        )
    });
    if shows {
        crate::win32::console_attached(cpu);
    } else if gui {
        crate::win32::show_desktop_for(cpu, pid);
    }
    cpu.bus.win32.user.input.launched.push(created.process.1);
    Ok(handles(cpu, created.process, created.thread))
}

/// Who started the process `pid`: a program the foreground one, or the
/// one that took the last input, starts may bring its windows to the
/// foreground (user32::input).
fn set_parent(cpu: &mut Cpu, pid: u32, parent: u32) {
    if let Some(p) = cpu.bus.win32.processes.iter_mut().find(|p| p.id == pid) {
        p.parent = parent;
    }
}

/// The caller's handles of the process and the thread whose objects and
/// ids `process` and `thread` are, and the ids: what CreateProcessA
/// gives.
fn handles(cpu: &mut Cpu, process: (u32, u32), thread: (u32, u32)) -> [u32; 4] {
    let objects = object::objects(cpu);
    objects.hold(process.0);
    objects.hold(thread.0);
    let process_handle = object::new_handle(cpu, process.0);
    let thread_handle = object::new_handle(cpu, thread.0);
    [process_handle, thread_handle, process.1, thread.1]
}

/// The arguments in the command line `line`: what follows the program's
/// name, which comes first, in quotes or up to a space or tab.
fn arguments_in(line: &str) -> &str {
    let line = line.trim_start();
    match line.strip_prefix('"') {
        Some(rest) => rest.split_once('"').map_or("", |(_, args)| args),
        None => line.find([' ', '\t']).map_or("", |at| &line[at..]),
    }
}

/// `spawn` for the Windows 3.1 program at `path`, its file `file`, with
/// the command line's `arguments`. Windows 98 runs it as a task of the
/// shared 16-bit system, and CreateProcessA gives handles of the task's
/// own process and thread: the process is signaled when the task ends,
/// and GetExitCodeProcess gives the task's exit code. The task's window
/// is shown as `startup` says, or SW_SHOWNORMAL. `spawn_in` starts an
/// OS/2 program, or an NE file that can't be read, as a DOS program
/// (`dosvm::is_program`), so neither gets here.
fn spawn_win16(
    cpu: &mut Cpu,
    path: &str,
    file: &[u8],
    arguments: &str,
    environment: Vec<String>,
    startup: &[u8],
) -> Result<[u32; 4], u32> {
    if !launcher::is_win16(file) {
        cpu.bus
            .log_string(&format!("[W32] {} isn't a Windows program", path));
        return Err(ERROR_BAD_EXE_FORMAT);
    }
    let show = startup_show(startup).unwrap_or(SW_SHOWNORMAL);
    let arguments = arguments.trim_start();
    let parent = process(cpu).id;
    let spawned = match crate::win16::task::spawn(cpu, path, arguments, show, 0, environment) {
        Ok(spawned) => spawned,
        Err(message) => {
            let line = format!("[W16] {} can't start: {}", path, message);
            cpu.bus.log_string(&line);
            return Err(if message.contains("memory") {
                ERROR_NOT_ENOUGH_MEMORY
            } else {
                ERROR_BAD_EXE_FORMAT
            });
        }
    };
    // The task runs in the Win16 process, whose windows the foreground
    // program may then bring to the foreground, as it started the task.
    let win16 = cpu.bus.win32.win16.pid;
    set_parent(cpu, win16, parent);
    crate::win32::show_desktop_for(cpu, win16);
    Ok(handles(cpu, spawned.process, spawned.thread))
}

/// A STARTUPINFOA that says how the program's first window is shown
/// (STARTF_USESHOWWINDOW), as WinExec gives one.
pub(crate) fn startup_showing(show: u16) -> Vec<u8> {
    let mut startup = vec![0u8; STARTUPINFO_SIZE as usize];
    startup[SI_FLAGS as usize..][..4].copy_from_slice(&STARTF_USESHOWWINDOW.to_le_bytes());
    startup[SI_SHOW_WINDOW as usize..][..2].copy_from_slice(&show.to_le_bytes());
    startup
}

/// Give `startup` the flag of a program that was started from a DOS box,
/// with START too, on Windows 98 SE (fixtures/probe-dos-starts-windows). Its
/// meaning isn't documented.
pub(crate) fn mark_from_dos(startup: &mut [u8]) {
    startup[SI_FLAGS as usize + 1] |= (FROM_DOS >> 8) as u8;
}

const FROM_DOS: u32 = 0x400;

/// The STARTUPINFOA of a program that a DOS program started, as Windows 98
/// SE gives it (fixtures/probe-dos-starts-windows). One with windows has
/// 401h for its flags (`mark_from_dos`) and
/// SW_SHOWNORMAL. Its hStdOutput had 11A2h there, whether or not its output
/// went to a file, which is no handle of it (fixtures/probe-gui-std-handles),
/// and is left 0 here. A console program (`console`) has no flags, or
/// STARTF_USESTDHANDLES if DOS gave it a handle that isn't the console's
/// (`redirected`), and then its standard handles `std` in the fields for
/// them, which the probe didn't read.
pub(crate) fn startup_for_dos_child(console: bool, redirected: bool, std: [u32; 3]) -> Vec<u8> {
    let mut startup = vec![0u8; STARTUPINFO_SIZE as usize];
    let mut put = |at: u32, value: u32| {
        startup[at as usize..][..4].copy_from_slice(&value.to_le_bytes());
    };
    put(0, STARTUPINFO_SIZE);
    if !console {
        put(SI_FLAGS, STARTF_USESHOWWINDOW | FROM_DOS);
        put(SI_SHOW_WINDOW, SW_SHOWNORMAL as u32);
    } else if redirected {
        put(SI_FLAGS, STARTF_USESTDHANDLES);
        for (at, handle) in (SI_STD_INPUT..).step_by(4).zip(std) {
            put(at, handle);
        }
    }
    startup
}

/// The show command the STARTUPINFOA `startup` gives the program's first
/// window, if it gives one (STARTF_USESHOWWINDOW).
pub(crate) fn startup_show(startup: &[u8]) -> Option<u16> {
    let field = |at: u32, len: usize| startup.get(at as usize..)?.get(..len);
    let flags = u32::from_le_bytes(field(SI_FLAGS, 4)?.try_into().unwrap());
    let show = u16::from_le_bytes(field(SI_SHOW_WINDOW, 2)?.try_into().unwrap());
    (flags & STARTF_USESHOWWINDOW != 0).then_some(show)
}

/// How long WinExec waits for the program it started to be idle, in
/// milliseconds: Wine's 30 seconds.
const WIN_EXEC_IDLE_MS: u32 = 30_000;

/// WinExec(command line, show): the program the command line names
/// first, started by CreateProcessA with `show` for its first window.
/// As on Windows 95, 33 once it started, or the error: 2 for a program
/// not found, 11 for one that isn't a program.
///
/// Like Windows, it returns once the program waits for input (or after
/// a time-out), so that what the program does first is done: a launcher
/// may read the file it writes. As in Wine, it waits with USER32's
/// WaitForInputIdle, and only when the caller has USER32.
pub(super) fn win_exec(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [line_at, show] = args[..] else {
        unreachable!()
    };
    let line = string_at(cpu, line_at)?;
    let startup = startup_showing(show as u16);
    let spawned = spawn(cpu, None, Some(&line), None, false, 0, startup);
    exec_result(cpu, spawned)
}

/// What WinExec and LoadModule return for `spawned`, CreateProcessA's
/// result: 33 once the program started, after it waits for input when
/// the caller has USER32 (`win_exec_step`); else the error, 2 for a
/// program not found, 11 for one that isn't a program and 0 for out of
/// memory.
fn exec_result(cpu: &mut Cpu, spawned: Result<[u32; 4], u32>) -> Option<u32> {
    const ERROR_BAD_FORMAT: u32 = 11;
    match spawned {
        Ok([process, thread, _, _]) => {
            if self::process(cpu).module("USER32.DLL").is_some() {
                return task::start(cpu, task::WIN_EXEC, vec![process, thread], 0);
            }
            object::close(cpu, process);
            object::close(cpu, thread);
            Some(33)
        }
        Err(ERROR_FILE_NOT_FOUND | ERROR_INVALID_PARAMETER) => Some(ERROR_FILE_NOT_FOUND),
        Err(ERROR_BAD_PATHNAME) => Some(0),
        // WinExec's 0: the system is out of memory or resources.
        Err(ERROR_NOT_ENOUGH_MEMORY) => Some(0),
        Err(_) => Some(ERROR_BAD_FORMAT),
    }
}

/// LoadModule(name, parameters): the program `name` (with ".EXE" when it
/// has no extension), started as WinExec starts one. The LOADPARMS32 at
/// `parameters` has the environment (or 0 for the caller's), the
/// arguments as a Pascal string (a length byte, then the text) and a
/// pointer to two WORDs, 2 and the show command for the first window
/// (or 0 for none). The command line is the program's path, a space and
/// the arguments, as in Wine. Over 31 once it started; else the error:
/// 2 for a program not found, 11 for one that isn't a program, 0 for
/// out of memory. DISPDIB.DLL, a 16-bit DLL, loads and gives its
/// instance handle.
pub(super) fn load_module(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [name_at, parameters] = args[..] else {
        unreachable!()
    };
    if name_at == 0 {
        return Some(ERROR_FILE_NOT_FOUND);
    }
    let name = string_at(cpu, name_at)?;
    // Windows 9x loads a 16-bit DLL this way too. DISPDIB.DLL, in
    // SYSTEM, registers the "DisplayDibWindow" class, which the built-in
    // Windows has from the start (`user32::dispdib`). A library takes no
    // parameters, so the block isn't read for it: it may be -1, as Win16's
    // LoadLibrary passes it, or 0.
    let file = name.rsplit(['\\', '/']).next().unwrap_or(&name);
    if file.eq_ignore_ascii_case(crate::win32::user32::dispdib::DLL) {
        return Some(crate::win32::user32::dispdib::INSTANCE);
    }
    let env_at = cpu.bus.guest_read_32(parameters);
    let arguments_at = cpu.bus.guest_read_32(parameters + 4);
    let show_at = cpu.bus.guest_read_32(parameters + 8);
    let mut arguments = Vec::new();
    if arguments_at != 0 {
        let len = cpu.bus.guest_read_8(arguments_at);
        arguments.resize(len as usize, 0);
        cpu.bus.guest_read_bytes(arguments_at + 1, &mut arguments);
    }
    let show = (show_at != 0).then(|| cpu.bus.guest_read_16(show_at + 2));
    if cpu.bus.guest_faulted() {
        return None;
    }
    let environment = match env_at {
        0 => None,
        at => Some(environment_at(cpu, at)?),
    };
    let Some(path) = find_program(cpu, &name) else {
        return Some(ERROR_FILE_NOT_FOUND);
    };
    // Wine gives CreateProcessA the path it found as the program and this
    // line, unquoted even when the path has a blank in it. With the
    // program given, the child gets the line as it is.
    let line = format!("{} {}", path, crate::dosstr::from_bytes(&arguments));
    // `spawn` fills in the STARTUPINFOA's size.
    let startup = show.map_or_else(|| vec![0u8; STARTUPINFO_SIZE as usize], startup_showing);
    let spawned = spawn(
        cpu,
        Some(&path),
        Some(&line),
        environment,
        false,
        0,
        startup,
    );
    exec_result(cpu, spawned)
}

/// WinExec's steps: WaitForInputIdle for the program it started, then
/// its handles close.
pub(crate) fn win_exec_step(cpu: &mut Cpu, t: &mut Task, _: u32) -> Next {
    let (process, thread) = (t.var(0), t.var(1));
    if t.step == 0 {
        let wait = crate::win32::user32::address_of(cpu, "WaitForInputIdle");
        return Next::call(wait, &[process, WIN_EXEC_IDLE_MS], 1);
    }
    object::close(cpu, process);
    object::close(cpu, thread);
    Next::Done(33)
}

/// OpenProcess(access, inherit, id): a handle of the process with the id
/// `id`, while it runs.
pub(super) fn open_process(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let id = args[2];
    let found = cpu
        .bus
        .win32
        .processes
        .iter()
        .find(|p| p.id == id)
        .map(|p| p.object);
    let Some(object) = found else {
        set_error(cpu, ERROR_INVALID_PARAMETER);
        return Some(0);
    };
    object::objects(cpu).hold(object);
    Some(object::new_handle(cpu, object))
}

/// GetStartupInfoA(info): what the parent gave CreateProcessA, or zeros
/// for the process DOS started. The standard handles' fields are those
/// the parent passed, whatever the process's standard handles are, as on
/// Windows 98 SE, where a GUI program that made a console still reads 0
/// there (fixtures/probe-gui-std-handles). The C runtime's block the
/// parent passed is copied to the process heap the first time.
pub(super) fn get_startup_info(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let at = args[0];
    let size = STARTUPINFO_SIZE as usize;
    let process = process(cpu);
    if process.startup.len() > size && process.startup[SI_RESERVED2 as usize..][..4] == [0; 4] {
        let block = process.startup[size..].to_vec();
        let placed = crate::win32::with_process(cpu, |p, bus| {
            let to = p.heap.alloc(&mut p.memory, bus, block.len() as u32)?;
            p.memory.write(bus, to, &block)?;
            Some(to)
        });
        if let Some(to) = placed {
            let field = &mut crate::win32::process(cpu).startup[SI_RESERVED2 as usize..][..4];
            field.copy_from_slice(&to.to_le_bytes());
        }
    }
    let process = crate::win32::process(cpu);
    let mut info = process.startup.clone();
    if info.is_empty() {
        info = vec![0; size];
        info[..4].copy_from_slice(&STARTUPINFO_SIZE.to_le_bytes());
    }
    info.truncate(size);
    cpu.bus.guest_write_bytes(at, &info);
    if cpu.bus.guest_faulted() {
        return None;
    }
    Some(0)
}

/// GetProcessAffinityMask(process, process mask, system mask): one
/// processor.
pub(super) fn get_process_affinity_mask(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if process_of(cpu, args[0]).is_none() {
        set_error(cpu, ERROR_INVALID_HANDLE);
        return Some(FALSE);
    }
    if !cpu.bus.guest_probe(args[1], 4, true) || !cpu.bus.guest_probe(args[2], 4, true) {
        return None;
    }
    cpu.bus.guest_write_32(args[1], 1);
    cpu.bus.guest_write_32(args[2], 1);
    Some(TRUE)
}

/// SetThreadAffinityMask(thread, mask): the mask before, 1, when `mask`
/// names the one processor and no other; else 0.
pub(super) fn set_thread_affinity_mask(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if thread_of(cpu, args[0]).is_none() {
        return Some(0);
    }
    if args[1] != 1 {
        set_error(cpu, ERROR_INVALID_PARAMETER);
        return Some(0);
    }
    Some(1)
}

/// The priority classes.
const NORMAL_PRIORITY_CLASS: u32 = 0x20;
const IDLE_PRIORITY_CLASS: u32 = 0x40;
const HIGH_PRIORITY_CLASS: u32 = 0x80;
const REALTIME_PRIORITY_CLASS: u32 = 0x100;

/// GetPriorityClass(process).
pub(super) fn get_priority_class(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    match process_of(cpu, args[0]) {
        Some(p) => Some(cpu.bus.win32.processes[p].priority_class),
        None => {
            set_error(cpu, ERROR_INVALID_HANDLE);
            Some(0)
        }
    }
}

/// SetPriorityClass(process, class): kept; threads take turns whatever
/// their priority.
pub(super) fn set_priority_class(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(p) = process_of(cpu, args[0]) else {
        set_error(cpu, ERROR_INVALID_HANDLE);
        return Some(FALSE);
    };
    let classes = [
        NORMAL_PRIORITY_CLASS,
        IDLE_PRIORITY_CLASS,
        HIGH_PRIORITY_CLASS,
        REALTIME_PRIORITY_CLASS,
    ];
    if !classes.contains(&args[1]) {
        set_error(cpu, ERROR_INVALID_PARAMETER);
        return Some(FALSE);
    }
    cpu.bus.win32.processes[p].priority_class = args[1];
    Some(TRUE)
}

/// The page tables of the process `p`, if the program may reach `lin`
/// there: its page is mapped, or in the page file with a protection that
/// lets the program touch it.
fn user_page(cpu: &Cpu, p: usize, lin: u32) -> Option<Memory> {
    if !(PRIVATE..SYSTEM).contains(&lin) {
        return None;
    }
    let memory = &cpu.bus.win32.processes[p].memory;
    memory
        .reachable(&cpu.bus, lin)
        .then(|| Memory::tables(memory.cr3))
}

/// ReadProcessMemory(process, address, buffer, size, read) and
/// WriteProcessMemory: `size` bytes between another process's memory
/// and the caller's. Fails with ERROR_NOACCESS, having copied the bytes
/// before, where the other process has no page.
fn process_memory(cpu: &mut Cpu, args: &[u32], write: bool) -> Option<u32> {
    let &[handle, address, buffer, size, done_at] = args else {
        unreachable!()
    };
    let Some(p) = process_of(cpu, handle) else {
        set_error(cpu, ERROR_INVALID_HANDLE);
        return Some(FALSE);
    };
    copy_process_memory(cpu, p, [address, buffer, size, done_at], write)
}

/// The copy of `process_memory`, with the process `p` (its index in
/// `Win32::processes`) and [address, buffer, size, done_at]: also
/// Toolhelp32ReadProcessMemory's.
pub(super) fn copy_process_memory(
    cpu: &mut Cpu,
    p: usize,
    [address, buffer, size, done_at]: [u32; 4],
    write: bool,
) -> Option<u32> {
    if !cpu.bus.guest_probe(buffer, size as usize, !write) {
        return None;
    }
    if done_at != 0 && !cpu.bus.guest_probe(done_at, 4, true) {
        return None;
    }
    let mut done = 0;
    while done < size {
        let lin = address.wrapping_add(done);
        // A page of a view of a file the other process hasn't read yet is
        // read from the file, as its own touch would. One in the page file
        // is read or written there.
        crate::win32::mapping::fault_in_process(cpu, p, lin);
        let Some(memory) = user_page(cpu, p, lin) else {
            break;
        };
        let len = (PAGE - (lin & (PAGE - 1))).min(size - done);
        let mut bytes = vec![0; len as usize];
        if write {
            cpu.bus.guest_read_bytes(buffer + done, &mut bytes);
            let _ = memory.write(&mut cpu.bus, lin, &bytes);
        } else {
            let _ = memory.read(&cpu.bus, lin, &mut bytes);
            cpu.bus.guest_write_bytes(buffer + done, &bytes);
        }
        done += len;
    }
    if done_at != 0 {
        cpu.bus.guest_write_32(done_at, done);
    }
    if done < size {
        set_error(cpu, ERROR_NOACCESS);
        return Some(FALSE);
    }
    Some(TRUE)
}

pub(super) fn read_process_memory(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    process_memory(cpu, args, false)
}

pub(super) fn write_process_memory(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    process_memory(cpu, args, true)
}

/// FlushInstructionCache(process, address, size): nothing to do, as the
/// processor sees code written as it runs.
pub(super) fn flush_instruction_cache(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(TRUE)
}

/// SetErrorMode(mode): the mode before. There are no dialogs for errors
/// to turn off.
pub(super) fn set_error_mode(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let process = process(cpu);
    Some(std::mem::replace(&mut process.error_mode, args[0]))
}

/// GetProcessVersion(id): the Windows version the program was made for,
/// from its header, as major << 16 | minor. 0 for no such process.
pub(super) fn get_process_version(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let id = match args[0] {
        0 => process(cpu).id,
        id => id,
    };
    match cpu.bus.win32.processes.iter().find(|p| p.id == id) {
        Some(p) => Some(p.subsystem_version),
        None => {
            set_error(cpu, ERROR_INVALID_PARAMETER);
            Some(0)
        }
    }
}

/// FatalAppExitA(flags, message): the program ends with the message on
/// standard error, as no message box can show it.
pub(super) fn fatal_app_exit(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let message = string_at(cpu, args[1]).unwrap_or_default();
    crate::win32::fatal(cpu, &format!("FatalAppExit: {}", message), None);
    None
}

/// FatalExit(code): the program ends.
pub(super) fn fatal_exit(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    crate::win32::fatal(cpu, &format!("FatalExit({})", args[0]), None);
    None
}

#[cfg(test)]
mod tests {
    use super::ProgramInLine;

    fn found<'a>(name: &'a str, args: &'a str, quoted: bool) -> ProgramInLine<'a> {
        let path = String::new();
        ProgramInLine {
            path,
            name,
            args,
            quoted,
        }
    }

    #[test]
    fn a_program_found_past_a_blank_gets_quotes() {
        let line = r"C:\Program Files\X.EXE -ar3";
        let program = found(r"C:\Program Files\X.EXE", " -ar3", false);
        assert_eq!(
            program.command_line(line),
            r#""C:\Program Files\X.EXE" -ar3"#
        );
        // A tab is a blank too, and blanks before the name go.
        let line = " C:\\A\tB\\X.EXE";
        let program = found("C:\\A\tB\\X.EXE", "", false);
        assert_eq!(program.command_line(line), "\"C:\\A\tB\\X.EXE\"");
    }

    #[test]
    fn other_lines_are_given_as_they_are() {
        let line = " X.EXE  -a";
        assert_eq!(found("X.EXE", "  -a", false).command_line(line), line);
        let line = r#""C:\Program Files\X.EXE" -a"#;
        let program = found(r"C:\Program Files\X.EXE", " -a", true);
        assert_eq!(program.command_line(line), line);
        // No closing quote.
        let line = r#""C:\Program Files\X.EXE"#;
        let program = found(r"C:\Program Files\X.EXE", "", true);
        assert_eq!(program.command_line(line), line);
    }
}
