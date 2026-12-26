//! Starting up: the settings from the command line, the game to launch,
//! the machine with its drives and log, the debug server, and DOS.

use std::path::PathBuf;

use crate::args::Args;
use crate::config::{self, Settings};
use crate::config_file::{banner_notes, config_dir, config_warning, find_game, games_dir};
use crate::cpu::Cpu;
use crate::debug;
use crate::disk;
use crate::games;
use crate::timer::CpuSpeed;
use rust_dos::boot::{Startup, StartupItem};
use rust_dos::games::GameEntry;

/// Closes the console window Windows opens next to the program's own when
/// it is started from Explorer or a shortcut: a console program gets a
/// console of its own then, which only it is attached to. Started from a
/// terminal, it shares the terminal's and keeps it for its output. Windows
/// 11 24H2 and later don't open one at all (the manifest's
/// consoleAllocationPolicy, packaging/windows/rust-dos.manifest).
///
/// FreeConsole closes the console's handles but leaves their numbers as
/// the standard handles, and Windows gives a closed handle's number to
/// the next file opened. Output to stderr then went into that file: into
/// the run lock's file, whose shared lock refuses every write (error 33),
/// so the first `eprintln!` panicked (#1347). The C runtime's descriptors
/// 0 to 2 keep copies of the same numbers, and C and C++ code in the
/// process (SDL, OpenGL drivers, the OpenXR loader) writes through them.
///
/// So the standard handles and descriptors that were the console's are
/// moved to the null device, as in a program started with its output
/// sent to NUL. A launcher that started rust-dos in a console of its own
/// but gave it pipes or files for its output keeps getting the output
/// there: FreeConsole leaves those open.
#[cfg(windows)]
pub(crate) fn leave_explorer_console() {
    use std::os::windows::io::IntoRawHandle;
    use windows_sys::Win32::Foundation::HANDLE;
    use windows_sys::Win32::System::Console::{
        FreeConsole, GetConsoleMode, GetConsoleProcessList, GetStdHandle, STD_ERROR_HANDLE,
        STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, SetStdHandle,
    };
    let mut pids = [0u32; 2];
    // SAFETY: the list has room for the two entries it is given.
    if unsafe { GetConsoleProcessList(pids.as_mut_ptr(), pids.len() as u32) } != 1 {
        return;
    }
    // The standard handles that are the console's, which FreeConsole
    // closes.
    let console = [STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, STD_ERROR_HANDLE].map(|which| {
        // SAFETY: GetStdHandle takes no pointers, and GetConsoleMode fails
        // on a handle that isn't a console's.
        let handle = unsafe { GetStdHandle(which) };
        let mut mode = 0;
        (unsafe { GetConsoleMode(handle, &mut mode) } != 0).then_some((which, handle))
    });
    // The C runtime's descriptors that hold those handles.
    let fds: Vec<i32> = (0..3)
        .filter(|&fd| {
            console[fd as usize].is_some_and(|(_, handle)| {
                // SAFETY: descriptors 0 to 2 are open from the start, and
                // nothing has closed them.
                unsafe { libc::get_osfhandle(fd) == handle as isize }
            })
        })
        .collect();
    // The null device for them, opened while the console's handles still
    // hold their numbers, so that it gets another one.
    let nul = match fds.is_empty() {
        true => -1,
        false => std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open("NUL")
            // SAFETY: the C runtime takes the handle over.
            .map_or(-1, |nul| unsafe {
                libc::open_osfhandle(nul.into_raw_handle() as isize, 0)
            }),
    };
    // SAFETY: nothing holds on to the console's handles.
    unsafe { FreeConsole() };
    let mut on_nul = [false; 3];
    if nul >= 0 {
        // SAFETY: no file has been opened since FreeConsole, and no other
        // thread opens one: the only one that may run yet,
        // --exit-with-parent's, waits on a process handle opened before.
        // So the numbers the descriptors still hold are free, and closing
        // them closes nothing. All are closed before any gets the null
        // device, whose copies may take those numbers. Without the null
        // device the descriptors stay as they are: C code writing to a
        // closed descriptor ends the process.
        unsafe {
            for &fd in &fds {
                libc::close(fd);
            }
            for &fd in &fds {
                on_nul[fd as usize] = libc::dup2(nul, fd) == 0;
            }
            libc::close(nul);
        }
    }
    // Rust's output goes to the same null device, or nowhere: std skips a
    // missing standard handle.
    for (fd, stream) in console.into_iter().enumerate() {
        if let Some((which, _)) = stream {
            let handle = match on_nul[fd] {
                // SAFETY: the descriptor is open on the null device.
                true => unsafe { libc::get_osfhandle(fd as i32) as HANDLE },
                false => std::ptr::null_mut(),
            };
            // SAFETY: the other thread that may run reads no standard
            // handle.
            unsafe { SetStdHandle(which, handle) };
        }
    }
}

/// The speed in deterministic mode: the one asked for, which has to be a
/// number of cycles on the command line; from the configuration, auto and
/// max become `deterministic::DEFAULT_CYCLES`.
pub(crate) fn deterministic_speed(speed: CpuSpeed, from_args: Option<CpuSpeed>) -> Result<CpuSpeed, String> {
    match (speed, from_args) {
        (CpuSpeed::Fixed(_), _) => Ok(speed),
        (_, Some(asked)) => Err(format!("--deterministic needs a fixed speed: --cycles N, not {}", asked)),
        _ => Ok(CpuSpeed::Fixed(rust_dos::deterministic::DEFAULT_CYCLES)),
    }
}

/// Build the CPU with drive C: from `-d`, the config file or the working
/// directory (in that order), then mount the config's other drives. Opens
/// the log file.
///
/// The CPU is boxed: it is about 136 KB, and in a debug build every move of
/// it gets its own copy in the frame of `main` and here. Unboxed, `main`'s
/// frame was about 630 KB and startup overflowed Windows's 1 MB main thread stack.
pub(crate) fn create_cpu(
    args: &Args,
    config: &config::Config,
    memory: &config::Memory,
    drive_c: &DriveC,
) -> Result<Box<Cpu>, String> {
    let warnings: Vec<&String> = config.warnings.iter().chain(&drive_c.warnings).collect();

    let mut cpu = Cpu::with_memory(drive_c.root.clone(), memory.mb);
    cpu.bus.log_file = open_log_file(args.log.as_deref())?;
    if let Some(log) = &cpu.bus.log_file {
        log.report_crashes();
    }
    // The debug server's log takes the lines logged before it starts.
    if args.debug_server.is_some() {
        cpu.bus.log_backlog = Some(Vec::new());
    }
    cpu.shell_history.set_home(rust_dos::cmdline::default_history_file());
    rust_dos::cmdline::configure(&mut cpu, &config.shell);
    // The configuration of the folder that rust-dos is started in.
    let kept = config.kept_to.as_ref();
    let off = kept.map(|dir| {
        let c = drive_c.spec.iter().cloned();
        let drives: Vec<_> = config.drives.iter().cloned().chain(c).collect();
        rust_dos::games::off_other_shares(&drives, std::slice::from_ref(dir))
    });
    set_up_c(&mut cpu, drive_c)?;
    mount_other_drives(&mut cpu, config, args.dir.is_some())?;
    drop(off);
    // The log has it too, but a write that doesn't reach the image should
    // be told where the user sees it.
    for drive in 0..disk::DRIVE_SLOTS {
        let Some(image) = cpu.bus.disk.bios_image(drive) else {
            continue;
        };
        let beside = rust_dos::diskdelta::beside(image.path());
        if image.delta_path() == Some(beside.as_path()) {
            let note = disk::DiskController::default_delta_note(image.path(), &beside);
            eprintln!("[DISK] {}", note);
        }
    }

    if let Some(path) = &config.source {
        let action = if config.created { "Created default" } else { "Using" };
        cpu.bus
            .log_string(&format!("[CONFIG] {} configuration file {}", action, path.display()));
    }
    for warning in &warnings {
        cpu.bus.log_string(&format!("[CONFIG] Warning: {}", warning));
    }
    memory.tell(&mut cpu.bus);
    Ok(cpu)
}

/// Mount C: again where its folder alone doesn't say how it is: to apply
/// the configuration's drive type, label and -ro, or with its disk image.
/// One that can't be is the start's error, as a C: that isn't there is
/// (`drive_c`): the machine would otherwise run with the current folder as
/// C:. An empty C: loses that folder.
fn set_up_c(cpu: &mut Cpu, drive_c: &DriveC) -> Result<(), String> {
    use crate::disk::DRIVE_C;
    if let Some(spec) = &drive_c.spec {
        cpu.bus
            .mount_drive(DRIVE_C, &spec.path, spec.opts.clone(), true)
            .map_err(|e| format!("Drive C: can't be set up from {}: {}", spec.path.display(), e))?;
    }
    if drive_c.empty {
        cpu.bus.shell_unmount(DRIVE_C)?;
        let why = "C= in [drives] names no folder or image";
        cpu.bus.log_string(&format!("[CONFIG] Drive C: is empty: {why}"));
    }
    Ok(())
}

/// Mount the configuration's drives other than C:. One that can't be
/// set up is the start's error, as C: is: a game whose CD image path is
/// wrong would otherwise start without the drive and end at once (Lands
/// of Lore's LOLCD.EXE with exit code 1), with a line in the log alone
/// to say why. A path that isn't there is told with the line to change.
/// With C: from -d (`given_c`), the line of a drive that has the same image
/// is left out: F2 writes one where the player gave that C: another letter.
fn mount_other_drives(
    cpu: &mut Cpu,
    config: &config::Config,
    given_c: bool,
) -> Result<(), String> {
    let others: Vec<_> =
        config.drives.iter().filter(|s| s.drive != disk::DRIVE_C).cloned().collect();
    let file = config.source.clone().unwrap_or_else(|| PathBuf::from("the configuration"));
    crate::path_errors::check_profile_drives(&file, &others).map_err(|e| e.text)?;
    for spec in &others {
        let key = disk::drive_key(spec.drive);
        let path = spec.path.display();
        if given_c && cpu.bus.disk.others_with(spec).contains(&disk::DRIVE_C) {
            let warning = format!("drive {key}: is left out, as -d has {path} as C:");
            cpu.bus.log_string(&format!("[CONFIG] Warning: {warning}"));
            continue;
        }
        cpu.bus
            .mount_drive(spec.drive, &spec.path, spec.opts.clone(), false)
            .map_err(|e| format!("Drive {}: can't be set up from {}: {}", key, path, e))?;
    }
    Ok(())
}

/// Drive C: as the command line or the configuration file gives it, to
/// make the machine with (`create_cpu`).
pub(crate) struct DriveC {
    /// The folder the machine is made with: C:'s own, or the current one
    /// where C: is a disk image that `spec` mounts over it.
    root: PathBuf,
    /// The mount that sets C: up once the machine is made: a disk image,
    /// or the configuration's folder with its options (type, label, -ro).
    spec: Option<rust_dos::mount::MountSpec>,
    /// The configuration has it empty (`config::Config::empty_c`).
    empty: bool,
    /// What the start warns about.
    warnings: Vec<String>,
}

/// What was dropped onto the program's icon, besides a folder taken as C:.
#[derive(Debug, Default, PartialEq)]
pub(crate) struct Dropped {
    /// Disc, floppy and disk images, the other folders and whatever else
    /// starts nothing: dropped onto the window without waiting for the
    /// prompt, as such a drop needs none, once the startup commands have
    /// run their own lines (`startup_media_waits`).
    pub(crate) media: Vec<PathBuf>,
    /// What starts a program or a game, dropped one at a time once the
    /// DOS prompt waits.
    pub(crate) starters: Vec<PathBuf>,
}

/// The arguments, from `argv` as the host gives it, with the paths dropped
/// onto the program kept from optional values
/// (`paths_before_optional_values`). A mistake in a command line that
/// gives a path, such as a path dropped onto a shortcut that has --game,
/// is shown in a message box too where nobody would read clap's error
/// (`show_start_error`): started from Explorer, the program would
/// otherwise seem not to start at all. Not for a command line without
/// one, or a subcommand's, such as a script's `run` with its output in a
/// pipe, which a box would keep waiting where main exits at once.
pub(crate) fn parse_args(argv: Vec<std::ffi::OsString>) -> Args {
    use clap::{CommandFactory, Parser};
    let argv = paths_before_optional_values(argv);
    match Args::try_parse_from(&argv) {
        Ok(args) => args,
        Err(error) => {
            let command = Args::command();
            let gives_path = argv
                .iter()
                .skip(1)
                .take_while(|arg| *arg != "--" && command.find_subcommand(arg).is_none())
                .map(std::path::Path::new)
                .any(|path| path.is_absolute() && path.exists());
            // Not --help or --version, which print on stdout.
            if error.use_stderr() && gives_path {
                #[cfg(windows)]
                leave_explorer_console();
                let given = |option: &str| {
                    argv.iter().filter_map(|arg| arg.to_str()).any(|arg| {
                        arg == option
                            || arg.strip_prefix(option).is_some_and(|rest| rest.starts_with('='))
                    })
                };
                let text = error.to_string();
                show_error_box(given("--hidden"), given("--debug-server"), text.trim_end());
            }
            error.exit()
        }
    }
}

/// The command line with the paths dropped onto the program that follow
/// an option whose value may be left out, such as `--debug-server` or
/// `--exit-with-parent`, moved before that option, which would otherwise
/// take the first of them as its value. Explorer adds the paths dropped
/// onto a shortcut after the shortcut's own arguments. A dropped path is
/// told from a value by being whole (absolute) and there. Moving them,
/// rather than ending the options with `--`, keeps the options after them
/// options. A subcommand's arguments, and those after `--`, are left as
/// they are: `run`'s command line is the DOS program's.
fn paths_before_optional_values(
    argv: Vec<std::ffi::OsString>,
) -> Vec<std::ffi::OsString> {
    use clap::CommandFactory;
    let command = Args::command();
    let optional: Vec<String> = command
        .get_arguments()
        .filter(|arg| !arg.is_positional())
        .filter(|arg| {
            arg.get_num_args().is_some_and(|n| n.min_values() == 0 && n.max_values() > 0)
        })
        .flat_map(|arg| {
            let long = arg.get_long().map(|l| format!("--{l}"));
            let short = arg.get_short().map(|s| format!("-{s}"));
            long.into_iter().chain(short)
        })
        .collect();
    let dropped = |arg: &std::ffi::OsString| {
        let path = std::path::Path::new(arg);
        path.is_absolute() && path.exists()
    };
    let mut out = Vec::with_capacity(argv.len());
    let mut argv = argv.into_iter().peekable();
    // The program's own name.
    out.extend(argv.next());
    while let Some(arg) = argv.next() {
        if arg == "--" || command.find_subcommand(&arg).is_some() {
            out.push(arg);
            out.extend(argv);
            break;
        }
        if arg.to_str().is_some_and(|a| optional.iter().any(|o| o == a)) {
            while let Some(path) = argv.next_if(dropped) {
                out.push(path);
            }
        }
        out.push(arg);
    }
    out
}

/// The paths given on the command line, as dropping files or folders onto
/// the program's icon gives them. The first plain folder is drive C:, as
/// DOSBox makes it, unless -d gives C:, or the configuration's C: is a
/// disk image or a disk boots without --no-boot (`config_c_stays`); like
/// -d, it takes the place of a configured folder C:, and the messages
/// about C: name it. The others are returned to be dropped onto the
/// window once the machine runs (`Host::dropped`): the disc, floppy and
/// disk images and the other folders without waiting for the prompt
/// (`startup_media_waits`), then what starts a program or a game one at
/// a time, each in the order given. Explorer orders several dropped files
/// by its own rules, and a program that starts first would look for its
/// CD before the CD is in, and keep the drive busy until it ends.
pub(crate) fn take_dropped(args: &mut Args, config: &config::Config) -> Dropped {
    use rust_dos::import::drop::{DropAction, drop_action};
    let mut c_given = args.dir.is_some() || config_c_stays(config, args.no_boot);
    let mut dropped = Dropped::default();
    for path in std::mem::take(&mut args.paths) {
        match drop_action(&path) {
            DropAction::MountFolder(_) if !c_given => {
                c_given = true;
                // -d's value is text: a folder whose name isn't Unicode is
                // mounted as a drop onto the window mounts it, which keeps
                // the host's name, and no later folder is C: in its place.
                match path.to_str() {
                    Some(dir) => {
                        args.dir = Some(dir.to_owned());
                        args.dir_dropped = true;
                    }
                    None => dropped.media.push(path),
                }
            }
            DropAction::ImportGame(_) | DropAction::Run(_) | DropAction::Package(_) => {
                dropped.starters.push(path)
            }
            _ => dropped.media.push(path),
        }
    }
    dropped
}

/// Whether the configuration's C: stays when a folder is dropped onto the
/// program: a disk image, or any drive that boots, unless `no_boot`
/// (--no-boot) keeps it from booting. Someone who drops a game folder
/// onto a setup that boots Windows asks for the folder to be opened
/// there, not for the system to be replaced.
fn config_c_stays(config: &config::Config, no_boot: bool) -> bool {
    let image_c = config.drive(crate::disk::DRIVE_C).is_some_and(|c| c.path.is_file());
    image_c || (!no_boot && config.drives.iter().any(|drive| drive.opts.boot))
}

/// Whether the images and folders dropped onto the program's icon wait to
/// go in: while the startup commands run their own lines, such as the
/// MOUNTs of `[autoexec]`, which would otherwise find the drive letter a
/// dropped folder took. A program they start (a menu that asks for the
/// CD, a game) or a system that boots doesn't hold them back.
pub(crate) fn startup_media_waits(cpu: &Cpu) -> bool {
    let commands = cpu.batch.is_active() || cpu.pending_command.is_some();
    // The shell runs them, or waits (the POST before them, a PAUSE).
    let shell = cpu.shell_idle() || cpu.shell_wait.is_some();
    commands && shell && cpu.bus.boot.is_none()
}

/// Drive C:: `-d/--dir`'s folder or disk image, else `[drives] C=`'s, else
/// the current folder, or nothing where the configuration has `C=` without
/// a path. A path that is neither a folder nor a file stops
/// the start, as a missing `--config` file does, naming the path: a
/// typing error would otherwise give an empty C: or the current folder,
/// with nothing on the emulated screen to say why. Nothing is created.
pub(crate) fn drive_c(args: &Args, config: &config::Config) -> Result<DriveC, String> {
    use crate::disk::DRIVE_C;
    use rust_dos::disk::MountOptions;
    use rust_dos::mount::MountSpec;

    let mut warnings = Vec::new();
    let (path, from, spec) = match (&args.dir, config.drive(DRIVE_C)) {
        (Some(dir), config_c) => {
            let from = match args.dir_dropped {
                true => "the folder dropped onto the program",
                false => "-d on the command line",
            };
            if config_c.is_some() {
                let what = match args.dir_dropped {
                    true => "The folder dropped onto the program",
                    false => "-d/--dir",
                };
                warnings.push(format!("{what} overrides drive C: from the config file"));
            }
            let path = PathBuf::from(dir);
            let spec =
                MountSpec { drive: DRIVE_C, path: path.clone(), opts: MountOptions::default() };
            (path, from.to_string(), spec)
        }
        (None, Some(spec)) => {
            let from = match &config.source {
                Some(file) => format!("C= in [drives] of {}", file.display()),
                None => "C= in [drives]".to_string(),
            };
            (spec.path.clone(), from, spec.clone())
        }
        (None, None) => {
            let root = PathBuf::from(".");
            return Ok(DriveC { root, spec: None, empty: config.empty_c, warnings });
        }
    };
    if path.is_dir() {
        // -d's folder needs no remount; the configuration's may have
        // options.
        let spec = config.drive(DRIVE_C).filter(|_| args.dir.is_none()).map(|_| spec);
        Ok(DriveC { root: path, spec, empty: false, warnings })
    } else if path.is_file() && crate::path_errors::is_cd_image_name(&path) {
        // C: can't be a CD-ROM drive: said here, with what to do instead,
        // rather than as the mount's bare refusal.
        Err(crate::path_errors::cd_image_as_c(&path, &from))
    } else if path.is_file() {
        Ok(DriveC { root: PathBuf::from("."), spec: Some(spec), empty: false, warnings })
    } else {
        Err(missing_c(&path, &from))
    }
}

/// The error for a C: that is neither a folder nor a file
/// (`path_errors::missing_path`).
fn missing_c(path: &std::path::Path, from: &str) -> String {
    crate::path_errors::missing_path(path, "Drive C:", from)
}

/// End the start with `error`: print it on stderr as it is written, show
/// it in a box where nobody would read that (`show_start_error`), and
/// give the exit code of a failed start. An `Err` returned from `main`
/// prints Rust's debug form instead, which doubles every backslash of a
/// path, escapes the quotes around it and puts the lines on one.
pub(crate) fn start_failed(args: &Args, error: &str) -> std::process::ExitCode {
    eprintln!("{}", error);
    show_start_error(args, error);
    std::process::ExitCode::FAILURE
}

/// Show an error that stops the start where a user would otherwise not
/// see it: in a message box, when rust-dos has no console to print it in
/// (started from Explorer, a shortcut or a desktop's menu). Not in runs
/// nobody watches (`crash_dialog::wanted`), where a box would keep the
/// process waiting.
fn show_start_error(args: &Args, error: &str) {
    show_error_box(args.hidden, args.debug_server.is_some(), error);
}

/// `show_start_error` for a run with or without --hidden and
/// --debug-server, as known before the arguments are parsed.
fn show_error_box(hidden: bool, debug_server: bool, error: &str) {
    let driver = std::env::var("SDL_VIDEO_DRIVER").unwrap_or_default();
    let watched = crate::crash_dialog::wanted(hidden, &driver, debug_server);
    if !watched || has_console() {
        return;
    }
    let _ = sdl3::messagebox::show_simple_message_box(
        sdl3::messagebox::MessageBoxFlag::ERROR,
        "rust-dos can't start",
        error,
        None::<&sdl3::video::Window>,
    );
}

/// Whether the error printed on stderr has somewhere to be read: on
/// Windows a console (`leave_explorer_console` let go of the one Explorer
/// opened), elsewhere a terminal.
fn has_console() -> bool {
    #[cfg(windows)]
    {
        // SAFETY: GetConsoleWindow takes nothing and only returns a handle.
        !unsafe { windows_sys::Win32::System::Console::GetConsoleWindow() }.is_null()
    }
    #[cfg(not(windows))]
    {
        use std::io::IsTerminal;
        std::io::stderr().is_terminal()
    }
}

/// Create the log file at `path` (`--log`), or in rust-dos's own directory
/// (`config::user_dir`), replacing the previous run's. Without `--log` the
/// emulator runs without a log file if it cannot create one. A `--log` file
/// that cannot be created stops it, as a missing `--config` file does: a
/// harness that asked for the log at that path would otherwise find none
/// there, with only a warning on stderr to say why.
pub(crate) fn open_log_file(path: Option<&std::path::Path>) -> Result<Option<rust_dos::log::LogFile>, String> {
    if let Some(path) = path {
        return rust_dos::log::LogFile::create(path)
            .map(Some)
            .map_err(|e| format!("cannot create the log file {} (--log): {}", path.display(), e));
    }
    let Some(path) = rust_dos::log::default_path() else {
        return Ok(None);
    };
    match rust_dos::log::LogFile::create(&path) {
        Ok(log) => Ok(Some(log)),
        Err(e) => {
            eprintln!("Warning: cannot create the log file {}: {}", path.display(), e);
            Ok(None)
        }
    }
}

/// A game to launch: its entry, its text and its folder.
type Launch = (GameEntry, String, PathBuf);

/// Apply command-line settings to whichever file supplies the base.
pub(crate) fn prepare_game(
    args: &Args,
    id: &str,
    base: &Settings,
    text: &str,
    dir: &std::path::Path,
) -> Result<games::Prepared, String> {
    let home = rust_dos::hostdirs::home_dir();
    if rust_dos::hostdirs::portable().is_none() {
        return games::prepare(id, base, text, dir, home.as_deref());
    }
    let configure = |s: &mut Settings| apply_args(s, args);
    games::prepare_with_launcher(id, base, text, dir, home.as_deref(), Some(&configure))
}

/// The game to launch at startup (`--game`, or the one `--import` made a
/// profile of): its entry, its text and its folder, the memory of the
/// machine, which is the game's, and instead of the game its id if the
/// window has to ask about its drives first.
pub(crate) fn game_to_launch(
    args: &Args,
    config: &config::Config,
    settings: &Settings,
) -> Result<(Option<Launch>, config::Memory, Option<String>), String> {
    let imported = match &args.import {
        Some(source) => {
            let dir = games_dir(config.source.as_deref()).ok_or("--import needs a configuration file, beside which the games folder is")?;
            let (id, name, warnings) = games::import(&dir, source, rust_dos::hostdirs::home_dir().as_deref())?;
            // What came with the game goes to the terminal, where an escape
            // sequence in it could hide the drives told of next.
            let shown = rust_dos::outside_drives::shown;
            println!(
                "Imported {} as the game profile {}",
                shown(&name),
                dir.join(format!("{}.conf", id)).display()
            );
            let asked = outside_drives_of(&dir, &id)?;
            // Those that the command line allows aren't left out.
            let allowed = asked.as_ref().filter(|_| args.allow_outside_drives);
            let is_allowed = |warning: &str| {
                let mut drives = allowed.iter().flat_map(|asked| &asked.drives);
                drives.any(|drive| drive.is_told_by(warning))
            };
            for warning in warnings.iter().filter(|warning| !is_allowed(warning)) {
                println!("  {}", shown(warning));
            }
            if let Some(asked) = asked {
                drives_of_import(args, &dir, &asked)?;
            }
            Some(id)
        }
        None => None,
    };
    let startup_game = match args.game.as_ref().or(imported.as_ref()) {
        Some(query) => Some(find_game(config.source.as_deref(), query)?),
        None => None,
    };
    let memory = match &startup_game {
        Some((entry, text, dir)) => {
            if !args.hidden && must_ask(&entry.id, text, dir, args.import.is_some()) {
                return Ok((None, settings.memory(), Some(entry.id.clone())));
            }
            let prepared = prepare_game(args, &entry.id, settings, text, dir)?;
            // A missing folder or image stops the start here, before the
            // window opens, naming the line to change.
            let file = dir.join(format!("{}.conf", entry.id));
            crate::path_errors::check_profile_drives(&file, &prepared.drives).map_err(|e| e.text)?;
            prepared.settings.memory()
        }
        None => settings.memory(),
    };
    Ok((startup_game, memory, None))
}

/// Whether the player is asked about the game's drives outside its folder
/// before it starts: as it is `new`, or as it can't start without them.
fn must_ask(id: &str, text: &str, dir: &std::path::Path, new: bool) -> bool {
    let home = rust_dos::hostdirs::home_dir();
    let asked = rust_dos::outside_drives::find(id, text, dir, home.as_deref());
    asked.is_some_and(|asked| new || asked.needed().is_some())
}

/// Write the profile `text` in `dir` with the drives of `asked` allowed.
pub(crate) fn allow_drives(
    text: &str,
    dir: &std::path::Path,
    asked: &rust_dos::outside_drives::OutsideDrives,
) -> Result<(), String> {
    let home = rust_dos::hostdirs::home_dir();
    let text = rust_dos::outside_drives::allow(text, dir, home.as_deref(), asked);
    config::replace_file(&dir.join(format!("{}.conf", asked.id)), text.as_bytes())
}

/// Tell of the drives of the game just imported that are outside its
/// folder, and allow them if the command line does.
fn drives_of_import(
    args: &Args,
    dir: &std::path::Path,
    asked: &rust_dos::outside_drives::OutsideDrives,
) -> Result<(), String> {
    if !args.allow_outside_drives {
        tell_left_out(asked);
        return Ok(());
    }
    println!("  These drives outside the game's folder are allowed:");
    asked.lines().for_each(|line| println!("    {line}"));
    allow_drives(&profile_text(dir, &asked.id)?, dir, asked)
}

fn profile_text(dir: &std::path::Path, id: &str) -> Result<String, String> {
    let file = dir.join(format!("{}.conf", id));
    std::fs::read_to_string(&file).map_err(|e| format!("{}: {}", file.display(), e))
}

/// The drives left out of the profile `id` in `dir`.
fn outside_drives_of(
    dir: &std::path::Path,
    id: &str,
) -> Result<Option<rust_dos::outside_drives::OutsideDrives>, String> {
    let home = rust_dos::hostdirs::home_dir();
    let text = profile_text(dir, id)?;
    Ok(rust_dos::outside_drives::find(id, &text, dir, home.as_deref()))
}

/// Tell the terminal which drives of a game stay left out, where no window
/// can ask about them.
pub(crate) fn tell_left_out(asked: &rust_dos::outside_drives::OutsideDrives) {
    println!(
        "  These drives outside the game's folder are left out \
         (--import with --allow-outside-drives allows them):"
    );
    asked.lines().for_each(|line| println!("    {line}"));
}

/// The command line's options over the configuration's settings.
pub(crate) fn apply_args(settings: &mut Settings, args: &Args) -> Result<(), String> {
    if let Some(scale) = args.scale {
        settings.scale = scale;
    }
    if let Some(on) = args.fullscreen_choice() {
        settings.fullscreen = on;
    }
    if args.vrr {
        settings.vrr = true;
    }
    if let Some(fps) = args.fps_cap {
        settings.fps_cap = fps.0;
    }
    if let Some(output) = args.audio_output {
        settings.audio_output = output;
    }
    if args.vr {
        settings.vr.mode = rust_dos::vr::VrMode::Headset;
    } else if args.vr_desktop {
        settings.vr.mode = rust_dos::vr::VrMode::Desktop;
    }
    if let Some(graphics) = args.vr_graphics {
        settings.vr.graphics = graphics;
    }
    if let Some(resolution) = args.vr_resolution {
        settings.vr.resolution = Some(resolution);
    }
    if let Some(scene) = &args.vr_scene {
        settings.vr.scene = Some(scene.clone());
        if settings.vr.mode == rust_dos::vr::VrMode::Off {
            settings.vr.mode = rust_dos::vr::VrMode::Desktop;
        }
    }
    if let Some(cycles) = args.cycles {
        settings.cycles = cycles;
    }
    if args.deterministic {
        settings.cycles = deterministic_speed(settings.cycles, args.cycles)?;
    }
    if let Some(core) = args.core {
        settings.core = core;
    }
    if let Some(identity) = args.toadforce_identity {
        settings.toadforce_identity = identity;
    }
    // Chosen also where they equal the default (`--cycles auto`), which a
    // report to the almanac says.
    let given = [
        (args.cycles.is_some(), ("emulator", "cycles")),
        (args.core.is_some(), ("emulator", "core")),
        (args.fps_cap.is_some(), ("emulator", "fps_cap")),
    ];
    let given = given.into_iter().filter_map(|(is, key)| is.then_some(key));
    settings.choose(&given.collect::<Vec<_>>());
    Ok(())
}

/// Start DOS with its startup commands, and the notes and the newer
/// version for the box above the first prompt.
pub(crate) fn start_dos(
    cpu: &mut Cpu,
    config: &config::Config,
    args: &Args,
    startup_game: &Option<(GameEntry, String, PathBuf)>,
    update_check: &mut Option<rust_dos::version_check::Check>,
) {
    // Startup commands: the config's [autoexec] lines, then AUTOEXEC.BAT
    // from the C: root if there is one, like the startup sequence a real PC
    // would run. Each line runs as if typed at the prompt. A reboot runs
    // them again.
    cpu.bus.config_dir = config_dir(config.source.as_deref());
    // The registry keys in the .reg file beside the configuration file,
    // with its drives mounted, as a game profile's go in when it starts.
    // They go into the C: that [drives] or -d gives: a C: that [autoexec]
    // mounts comes after them.
    if let (Some(source), Some(registry)) = (&config.source, &config.registry) {
        let file = config::registry_path(source);
        for warning in games::start(cpu, &[], Some(registry)) {
            config_warning(cpu, &format!("{}: {}", file.display(), warning));
        }
    }
    let lines = config.autoexec.clone();
    let mut commands = vec![match config.kept_to.is_some() {
        true => StartupItem::Lines(lines),
        false => StartupItem::HostLines(lines),
    }];
    // A disk image that boots at startup boots after the [autoexec] lines,
    // which may mount more for it, in place of AUTOEXEC.BAT: the system on
    // the disk has its own.
    let (item, warning) = rust_dos::boot::after_autoexec(cpu, args.no_boot || startup_game.is_some());
    if let Some(warning) = warning {
        config_warning(cpu, &warning);
    }
    commands.push(item);
    // A newer version under the box: the answer if it comes in a moment,
    // else what the last check found.
    let update = update_check.as_mut().and_then(|check| {
        check.wait(std::time::Duration::from_secs(1));
        check.banner()
    });
    let update = update.as_deref().map(rust_dos::version_check::console_line);
    let hotkeys = config.hotkeys.table();
    let settings_key = hotkeys.key_text(rust_dos::hotkeys::Action::SettingsWindow);
    let help_key = hotkeys.key_text(rust_dos::hotkeys::Action::HotkeyHelp);
    let mut notes = banner_notes(config, args.no_config);
    if let Some((entry, _, dir)) = startup_game {
        let profile = dir.join(format!("{}.conf", entry.id));
        notes.push(("Requested profile: ".into(), rust_dos::mount::display_host_path(&profile)));
    }
    if rust_dos::hostdirs::portable().is_some() || startup_game.is_some() || args.config.is_some() {
        notes.push(("Settings: ".into(), "Games > C shows active files and F2 target".into()));
    }
    notes.extend(rust_dos::boot::drive_c_note(&cpu.bus.disk));
    cpu.startup = Startup {
        notes,
        update,
        commands,
        settings_key,
        refused: Vec::new(),
        help_key,
    };
    cpu.start_dos();
}

/// The debug server (`--debug-server`), and the profiler started with the
/// machine (`--profile`); in deterministic mode, paused before anything runs.
pub(crate) fn start_debug_hub(
    cpu: &mut Cpu,
    args: &Args,
    det: &Option<rust_dos::deterministic::Deterministic>,
    settings: &Settings,
) -> Result<debug::DebugHub, String> {
    let mut dbg = match args.debug_server {
        Some(addr) => debug::DebugHub::start(cpu, addr, args.trace_capacity, det.as_ref().map(|mode| mode.start))?,
        None => debug::DebugHub::disabled(),
    };
    if args.profile.is_some() {
        dbg.profile_at_start(cpu, args.profile_hz).map_err(|e| format!("The profiler's thread can't start: {}", e))?;
    }
    if let Some(path) = &args.input_script {
        let text = std::fs::read_to_string(path)
            .map_err(|e| format!("Can't read the input script {}: {}", path.display(), e))?;
        let wrong = |e| format!("The input script {}: {}", path.display(), e);
        let events = debug::parse_script(&text).map_err(wrong)?;
        dbg.queue_script(cpu, &events).map_err(wrong)?;
    }
    if let Some(path) = &args.record_input {
        dbg.record_input(path.clone());
    }
    if let Some(mode) = det {
        dbg.deterministic = Some(mode.start);
        // A client sends its input before anything runs.
        if args.debug_server.is_some() {
            dbg.pause_at_start(cpu);
        }
        cpu.bus.log_string(&format!(
            "[DETERMINISTIC] Clock from {}, {} cycles",
            mode.start.format("%Y-%m-%d %H:%M:%S"),
            settings.cycles.initial_cycles()
        ));
    }
    Ok(dbg)
}

#[cfg(test)]
mod tests {
    use super::{
        Args, Dropped, Settings, apply_args, drive_c, paths_before_optional_values, take_dropped,
    };
    use clap::Parser;
    use std::path::{Path, PathBuf};

    fn scratch(name: &str) -> PathBuf {
        let dir = crate::test_dir::path(&format!("drive-c-{}", name));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn args(extra: &[&str]) -> Args {
        let mut argv = vec!["rust-dos", "--no-config"];
        argv.extend_from_slice(extra);
        Args::try_parse_from(argv).unwrap()
    }

    #[test]
    fn unpaced_needs_deterministic() {
        let alone = Args::try_parse_from(["rust-dos", "--no-config", "--unpaced"]);
        assert_eq!(alone.unwrap_err().kind(), clap::error::ErrorKind::MissingRequiredArgument);
        assert!(args(&["--deterministic", "--unpaced"]).unpaced);
        assert!(!args(&["--deterministic"]).unpaced);
    }

    fn config_with_c(base: &Path, c: &Path) -> crate::config::Config {
        crate::config::parse(&format!("[drives]\nC=\"{}\"\n", c.display()), base, None)
    }

    #[test]
    fn a_folder_dropped_onto_the_program_is_drive_c() {
        let base = scratch("dropped-folder");
        let game = base.join("GAME");
        std::fs::create_dir_all(&game).unwrap();
        let mut args = args(&[game.to_str().unwrap()]);
        assert_eq!(take_dropped(&mut args, &Default::default()), Dropped::default());
        assert_eq!(args.dir.as_deref(), game.to_str());
        std::fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn with_dir_given_a_dropped_folder_is_dropped_as_onto_the_window() {
        let base = scratch("dropped-folder-dir");
        let (c, game) = (base.join("C"), base.join("GAME"));
        std::fs::create_dir_all(&c).unwrap();
        std::fs::create_dir_all(&game).unwrap();
        let mut args = args(&["-d", c.to_str().unwrap(), game.to_str().unwrap()]);
        let dropped = take_dropped(&mut args, &Default::default());
        assert_eq!(dropped, Dropped { media: vec![game], starters: vec![] });
        assert_eq!(args.dir.as_deref(), c.to_str());
        std::fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn a_dropped_folder_is_c_over_the_config_and_the_warning_names_it() {
        // As -d does, the folder takes the place of the configuration's
        // C:, and the warning names the drop, not a -d that wasn't given.
        let base = scratch("dropped-folder-config-c");
        let (c, game) = (base.join("C"), base.join("GAME"));
        std::fs::create_dir_all(&c).unwrap();
        std::fs::create_dir_all(&game).unwrap();
        let config = config_with_c(&base, &c);
        let mut args = args(&[game.to_str().unwrap()]);
        assert_eq!(take_dropped(&mut args, &config), Dropped::default());
        let drive_c = drive_c(&args, &config).unwrap();
        assert_eq!(drive_c.root, game);
        assert_eq!(
            drive_c.warnings,
            ["The folder dropped onto the program overrides drive C: from the config file"]
        );
        std::fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn other_dropped_things_wait_images_and_folders_first() {
        let base = scratch("dropped-others");
        let (game, more) = (base.join("GAME"), base.join("MORE"));
        let (zip, bat) = (base.join("PACK.ZIP"), base.join("GO.BAT"));
        std::fs::create_dir_all(&game).unwrap();
        std::fs::create_dir_all(&more).unwrap();
        std::fs::write(&zip, b"").unwrap();
        std::fs::write(&bat, b"").unwrap();
        // The first folder is C:. The second is mounted at once; the
        // package and the program wait for the prompt, in their order.
        let paths = [&zip, &game, &bat, &more].map(|p| p.to_str().unwrap());
        let mut args = args(&paths);
        let dropped = take_dropped(&mut args, &Default::default());
        assert_eq!(dropped, Dropped { media: vec![more], starters: vec![zip, bat] });
        assert_eq!(args.dir.as_deref(), game.to_str());
        std::fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn a_folder_set_up_for_dosbox_is_imported_not_drive_c() {
        let base = scratch("dropped-dosbox");
        let game = base.join("GAME");
        std::fs::create_dir_all(&game).unwrap();
        std::fs::write(game.join("dosbox.conf"), b"[autoexec]\n").unwrap();
        let mut args = args(&[game.to_str().unwrap()]);
        let dropped = take_dropped(&mut args, &Default::default());
        assert_eq!(dropped, Dropped { media: vec![], starters: vec![game] });
        assert_eq!(args.dir, None);
        std::fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn a_configured_disk_image_or_boot_keeps_c_and_the_folder_is_mounted() {
        // A system that boots from a disk keeps its C:: the dropped folder
        // is mounted on a free drive, as a drop onto the window mounts it.
        let base = scratch("dropped-folder-image-c");
        let game = base.join("GAME");
        std::fs::create_dir_all(&game).unwrap();
        let image = base.join("win98.img");
        std::fs::write(&image, b"").unwrap();
        for options in ["", " -boot"] {
            let text = format!("[drives]\nC=\"{}\"{options}\n", image.display());
            let config = crate::config::parse(&text, &base, None);
            let mut args = args(&[game.to_str().unwrap()]);
            let dropped = take_dropped(&mut args, &config);
            assert_eq!(dropped, Dropped { media: vec![game.clone()], starters: vec![] });
            assert_eq!(args.dir, None, "{options:?}");
        }
        // A folder C: gives way, but not when another drive boots.
        let c = base.join("C");
        std::fs::create_dir_all(&c).unwrap();
        let text = format!(
            "[drives]\nC=\"{}\"\nA=\"{}\" -boot\n",
            c.display(),
            image.display()
        );
        let config = crate::config::parse(&text, &base, None);
        let mut args = args(&[game.to_str().unwrap()]);
        take_dropped(&mut args, &config);
        assert_eq!(args.dir, None);
        // With --no-boot nothing boots, and the folder is C: again.
        let mut args = self::args(&["--no-boot", game.to_str().unwrap()]);
        assert_eq!(take_dropped(&mut args, &config), Dropped::default());
        assert_eq!(args.dir.as_deref(), game.to_str());
        std::fs::remove_dir_all(&base).unwrap();
    }

    #[cfg(windows)]
    #[test]
    fn a_first_folder_with_a_name_that_isnt_unicode_is_mounted_not_the_next_as_c() {
        use std::os::windows::ffi::OsStringExt;
        let base = scratch("dropped-folder-non-unicode");
        let mut name = base.as_os_str().to_owned();
        name.push("\\");
        name.push(std::ffi::OsString::from_wide(&[0x47, 0xD800]));
        let odd = PathBuf::from(name);
        let plain = base.join("PLAIN");
        std::fs::create_dir_all(&odd).unwrap();
        std::fs::create_dir_all(&plain).unwrap();
        let argv = [
            Path::new("rust-dos").as_os_str(),
            "--no-config".as_ref(),
            odd.as_os_str(),
            plain.as_os_str(),
        ];
        let mut args = Args::try_parse_from(argv).unwrap();
        let dropped = take_dropped(&mut args, &Default::default());
        assert_eq!(dropped, Dropped { media: vec![odd, plain], starters: vec![] });
        assert_eq!(args.dir, None);
        std::fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn a_path_after_an_option_whose_value_may_be_left_out_is_dropped() {
        // Explorer adds the paths dropped onto a shortcut after its own
        // arguments.
        let base = scratch("dropped-after-optional");
        let game = base.join("GAME");
        std::fs::create_dir_all(&game).unwrap();
        let more = base.join("MORE");
        std::fs::create_dir_all(&more).unwrap();
        for option in ["--exit-with-parent", "--debug-server"] {
            let argv = ["rust-dos".into(), option.into(), game.clone().into_os_string()];
            let args = Args::try_parse_from(paths_before_optional_values(argv.to_vec())).unwrap();
            assert_eq!(args.paths, std::slice::from_ref(&game), "{option}");
        }
        // Several paths, and an option after them that stays an option.
        let argv = [
            "rust-dos".into(),
            "--exit-with-parent".into(),
            game.clone().into_os_string(),
            more.clone().into_os_string(),
            "--mute".into(),
        ];
        let args = Args::try_parse_from(paths_before_optional_values(argv.to_vec())).unwrap();
        assert_eq!(args.paths, [game.clone(), more.clone()]);
        assert_eq!(args.exit_with_parent, Some(None));
        assert!(args.mute);
        let args = Args::try_parse_from(paths_before_optional_values(
            ["rust-dos", "--exit-with-parent"].map(Into::into).to_vec(),
        ))
        .unwrap();
        assert!(args.paths.is_empty());
        // A value is still a value.
        let argv = ["rust-dos", "--debug-server", "127.0.0.1:0", "--exit-with-parent", "12"];
        let args =
            Args::try_parse_from(paths_before_optional_values(argv.map(Into::into).to_vec()))
                .unwrap();
        assert_eq!(args.debug_server, Some("127.0.0.1:0".parse().unwrap()));
        assert_eq!(args.exit_with_parent, Some(Some(12)));
        // A subcommand's arguments are its own: `run`'s are the DOS
        // program's command line, passed on as given.
        let argv: Vec<std::ffi::OsString> = vec![
            "rust-dos".into(),
            "run".into(),
            "PROG.EXE".into(),
            "--exit-with-parent".into(),
            game.clone().into_os_string(),
        ];
        assert_eq!(paths_before_optional_values(argv.clone()), argv);
        std::fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn subcommands_still_come_before_dropped_paths() {
        let args = Args::try_parse_from(["rust-dos", "run", "DIR"]).unwrap();
        assert!(matches!(args.command, Some(crate::args::Command::Run(_))));
        assert!(args.paths.is_empty());
        // A path that is there, with --game, --import or --relay, is
        // refused for the conflict, not as a missing path: one game at a
        // time, and the relay starts no emulator.
        let base = scratch("dropped-conflicts");
        let game = base.join("GAME");
        std::fs::create_dir_all(&game).unwrap();
        let game = game.to_str().unwrap();
        for options in [&["--game", "doom"][..], &["--import", game], &["--relay", "21213"]] {
            let mut argv = vec!["rust-dos"];
            argv.extend_from_slice(options);
            argv.push(game);
            let error = Args::try_parse_from(&argv).expect_err("an error");
            assert_eq!(error.kind(), clap::error::ErrorKind::ArgumentConflict, "{argv:?}");
        }
        std::fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn a_mistyped_subcommand_or_missing_path_stops_the_start() {
        // As on main: a word that is neither a subcommand nor there is an
        // error, not an emulator started with a message.
        let error = Args::try_parse_from(["rust-dos", "rnu", "game"]).expect_err("an error");
        assert_eq!(error.kind(), clap::error::ErrorKind::ValueValidation);
        assert!(error.to_string().contains("rnu"), "{error}");
        // With clap's tip, for the words clap names subcommands for on
        // main, as it names them there.
        for (word, tip) in [
            ("reprot", "a similar subcommand exists: 'report'"),
            ("repo", "a similar subcommand exists: 'report'"),
            ("re", "a similar subcommand exists: 'report'"),
            ("rep", "some similar subcommands exist: 'help', 'report'"),
            ("ru", "a similar subcommand exists: 'run'"),
        ] {
            let error = Args::try_parse_from(["rust-dos", word]).expect_err("an error");
            assert!(error.to_string().contains(tip), "{error}");
        }
        // clap's own help subcommand included, as clap's tip names it.
        let error = Args::try_parse_from(["rust-dos", "hlep"]).expect_err("an error");
        assert!(error.to_string().contains("a similar subcommand exists: 'help'"), "{error}");
        let error = Args::try_parse_from(["rust-dos", "xyzzy"]).expect_err("an error");
        assert!(!error.to_string().contains("similar"), "{error}");
        let base = scratch("missing-path");
        let missing = base.join("nope.zip");
        assert!(Args::try_parse_from(["rust-dos".as_ref(), missing.as_os_str()]).is_err());
        std::fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn a_missing_dir_folder_stops_the_start_and_is_not_made() {
        let base = scratch("missing-dir");
        let missing = base.join("drives").join("c");
        let error = drive_c(&args(&["-d", missing.to_str().unwrap()]), &Default::default())
            .err()
            .expect("an error");
        assert!(error.contains(&format!("\"{}\"", missing.display())), "{error}");
        assert!(error.contains("-d on the command line"), "{error}");
        // Its folder isn't there either; the scratch folder is.
        let nearest = format!("on its path that is there is {}.", base.display());
        assert!(error.contains(&nearest), "{error}");
        assert!(!base.join("drives").exists(), "nothing is created");
        std::fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn the_error_shows_the_path_as_received() {
        let base = scratch("shown");
        // A quote and options that Windows' rules put into the path, a
        // tab and a space at the end: all show between the quotes. The
        // host's own separator before them, so that the scratch folder is
        // the path's parent on every host.
        let typed = base.join("c\" --no-config \t ");
        let error = super::missing_c(&typed, "-d on the command line");
        let sep = std::path::MAIN_SEPARATOR;
        let shown = format!(r#""{}{}c\" --no-config \u{{9}} ""#, base.display(), sep);
        assert!(error.contains(&format!("gives {}, which", shown)), "{error}");
        let parent = format!("The folder it would be in, {}, is there", base.display());
        assert!(error.contains(&parent), "{error}");
        // A relative path shows in full too.
        let error = super::missing_c(Path::new("no-such-folder-2789"), "-d on the command line");
        let full = std::path::absolute("no-such-folder-2789").unwrap();
        assert!(error.contains(&format!("\"{}\" in full", full.display())), "{error}");
        std::fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn a_cd_image_as_c_stops_the_start_and_says_what_to_do() {
        let base = scratch("cd-as-c");
        let iso = base.join("Sorry.iso");
        std::fs::write(&iso, b"").unwrap();
        let error = drive_c(&args(&["-d", iso.to_str().unwrap()]), &Default::default())
            .err()
            .expect("an error");
        assert!(error.contains("-d on the command line"), "{error}");
        assert!(error.contains("cdrom") && error.contains("--game"), "{error}");
        let config = config_with_c(&base, &iso);
        let error = drive_c(&args(&[]), &config).err().expect("an error");
        assert!(error.contains("C= in [drives]"), "{error}");
        // A hard disk image is no CD.
        let image = base.join("c.img");
        std::fs::write(&image, [0u8; 512]).unwrap();
        let c = drive_c(&args(&["-d", image.to_str().unwrap()]), &Default::default()).unwrap();
        assert!(c.warnings.is_empty(), "{:?}", c.warnings);
        std::fs::remove_dir_all(&base).unwrap();
    }

    /// `C=` without a path: DOS starts on Z:, with C: empty and nothing of
    /// the current folder. -d still gives C:.
    #[test]
    fn a_config_can_have_c_empty() {
        use crate::disk::{DRIVE_C, DRIVE_Z, DriveKind};
        let base = scratch("empty-config-c");
        let text = "[drives]\nC=\nD=.\n";
        let config = crate::config::parse(text, &base, None);
        let nothing = drive_c(&args(&[]), &config).unwrap();
        let mut cpu = crate::cpu::Cpu::new(nothing.root.clone());
        super::set_up_c(&mut cpu, &nothing).unwrap();
        super::mount_other_drives(&mut cpu, &config, false).unwrap();
        let disk = &cpu.bus.disk;
        assert_eq!(disk.drive_kind(DRIVE_C), Some(DriveKind::Virtual));
        assert_eq!(disk.get_current_drive(), DRIVE_Z);
        assert!(disk.drive_info(3).unwrap().root.is_some());
        // The box above the prompt says so.
        let (_, note) = rust_dos::boot::drive_c_note(disk).unwrap();
        assert!(note.starts_with("empty (C= in [drives])"), "{note}");
        // A reboot starts DOS there again.
        rust_dos::boot::reboot_dos(&mut cpu);
        assert_eq!(cpu.bus.disk.get_current_drive(), DRIVE_Z);
        let c = drive_c(&args(&["-d", base.to_str().unwrap()]), &config).unwrap();
        assert!(!c.empty && c.root == base);
        std::fs::remove_dir_all(&base).unwrap();
    }

    /// -d's disk image as C:, moved to D: and saved there: the next start
    /// with the same -d has it as C:, and doesn't stop at the line for D:.
    #[test]
    fn a_disk_from_the_command_line_can_be_saved_on_another_letter() {
        use crate::disk::DRIVE_C;
        let base = scratch("moved-disk");
        let spec = rust_dos::makeimg::ImageSpec { size_mb: Some(4), ..Default::default() };
        let plan = rust_dos::makeimg::plan(&spec).unwrap();
        let image = base.join("dos.img");
        rust_dos::makeimg::write(&image, &plan, false).unwrap();
        let config = crate::config::parse("[drives]\nC=\nD=dos.img\n", &base, None);
        let given = drive_c(&args(&["-d", image.to_str().unwrap()]), &config).unwrap();
        let mut cpu = crate::cpu::Cpu::new(given.root.clone());
        super::set_up_c(&mut cpu, &given).unwrap();
        super::mount_other_drives(&mut cpu, &config, true).unwrap();
        assert!(!cpu.bus.disk.is_free(DRIVE_C) && cpu.bus.disk.is_free(3));
        // Two lines of the file for one image are a mistake.
        assert!(super::mount_other_drives(&mut cpu, &config, false).is_err());
        drop(cpu);
        std::fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn a_missing_config_c_stops_the_start() {
        let base = scratch("missing-config-c");
        let missing = base.join("nowhere");
        let config = config_with_c(&base, &missing);
        let error = drive_c(&args(&[]), &config).err().expect("an error");
        assert!(error.contains(&missing.display().to_string()), "{error}");
        assert!(error.contains("C= in [drives]"), "{error}");
        assert!(!missing.exists());
        std::fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn a_dir_folder_or_image_is_c() {
        let base = scratch("dir-folder");
        let folder = base.join("c");
        std::fs::create_dir_all(&folder).unwrap();
        let c = drive_c(&args(&["-d", folder.to_str().unwrap()]), &Default::default()).unwrap();
        assert_eq!(c.root, folder);
        assert!(c.spec.is_none());
        // A disk image is mounted over the current folder.
        let image = base.join("c.img");
        std::fs::write(&image, [0u8; 512]).unwrap();
        let c = drive_c(&args(&["-d", image.to_str().unwrap()]), &Default::default()).unwrap();
        assert_eq!(c.root, PathBuf::from("."));
        assert_eq!(c.spec.map(|s| s.path), Some(image));
        // -d wins over the configuration's C:, with a warning.
        let config = config_with_c(&base, &base.join("nowhere"));
        let c = drive_c(&args(&["-d", folder.to_str().unwrap()]), &config).unwrap();
        assert_eq!(c.root, folder);
        assert_eq!(c.warnings.len(), 1, "{:?}", c.warnings);
        std::fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn without_a_c_the_current_folder_is_c() {
        let c = drive_c(&args(&[]), &Default::default()).unwrap();
        assert_eq!(c.root, PathBuf::from("."));
        assert!(c.spec.is_none());
    }

    /// A machine running `lines` as its startup commands, on C: `c`, and
    /// whether the images and folders dropped onto the program's icon go
    /// in (`startup_media_waits`) before `done` holds.
    fn media_go_before(
        c: &Path,
        post: rust_dos::post::PostMode,
        lines: &[String],
        done: impl Fn(&crate::cpu::Cpu) -> bool,
    ) -> bool {
        use rust_dos::boot::{Startup, StartupItem};
        use rust_dos::exec::{self, NoHook};
        let mut cpu = crate::cpu::Cpu::new(c.to_path_buf());
        cpu.bus.set_cycles_per_ms(1000);
        cpu.post_mode = post;
        let commands = vec![StartupItem::HostLines(lines.to_vec())];
        cpu.startup = Startup { commands, ..Default::default() };
        cpu.start_dos();
        for _ in 0..20_000 {
            if done(&cpu) {
                return false;
            }
            if !super::startup_media_waits(&cpu) {
                return true;
            }
            let end = cpu.bus.clock.icount + 1000;
            cpu.bus.start_batch(end);
            exec::run_batch(&mut cpu, &mut NoHook, false);
        }
        panic!("the startup commands didn't end");
    }

    #[test]
    fn dropped_media_wait_for_the_mounts_of_the_startup_commands() {
        // A folder dropped onto the icon would take D: from [autoexec]'s
        // MOUNT D, which then fails with "Drive D: is already mounted".
        let base = scratch("media-after-autoexec");
        let (c, cd) = (base.join("C"), base.join("CD"));
        std::fs::create_dir_all(&c).unwrap();
        std::fs::create_dir_all(&cd).unwrap();
        let mut lines = vec!["MEM".to_string(); 3];
        lines.push(format!("MOUNT D \"{}\"", cd.display()));
        let mounted = |cpu: &crate::cpu::Cpu| cpu.bus.disk.is_mounted(3);
        // With the POST's screen before the startup commands too.
        for post in [rust_dos::post::PostMode::Off, rust_dos::post::PostMode::Quick] {
            assert!(!media_go_before(&c, post, &lines, mounted), "before MOUNT D, {post:?}");
        }
        std::fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn dropped_media_go_in_while_a_program_of_the_startup_commands_runs() {
        // A menu that [autoexec] starts and that asks for the CD gets it.
        let base = scratch("media-for-a-menu");
        let c = base.join("C");
        std::fs::create_dir_all(&c).unwrap();
        // JMP $: a program that never ends.
        std::fs::write(c.join("MENU.COM"), [0xEB, 0xFE]).unwrap();
        let lines = ["MENU".to_string(), "MOUNT D C:\\".to_string()];
        assert!(media_go_before(&c, Default::default(), &lines, |_| false));
        std::fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn fullscreen_and_windowed_override_the_file_for_the_run() {
        let dir = scratch("fullscreen-flags");
        let file = crate::config::parse("[emulator]\nfullscreen=true\n", &dir, None);
        let start = |extra: &[&str]| {
            let mut settings = Settings::from_config(&file);
            apply_args(&mut settings, &args(extra)).unwrap();
            settings.fullscreen
        };
        assert!(start(&[]), "the file's fullscreen=true");
        assert!(!start(&["--windowed"]));
        assert!(start(&["--fullscreen"]));
        let windowed = crate::config::parse("[emulator]\nfullscreen=false\n", &dir, None);
        let mut settings = Settings::from_config(&windowed);
        apply_args(&mut settings, &args(&["--fullscreen"])).unwrap();
        assert!(settings.fullscreen);
        assert!(Args::try_parse_from(["rust-dos", "--fullscreen", "--windowed"]).is_err());
        // What a game's start puts over its profile's `fullscreen`.
        assert_eq!(args(&[]).fullscreen_choice(), None);
        assert_eq!(args(&["--fullscreen"]).fullscreen_choice(), Some(true));
        assert_eq!(args(&["--windowed"]).fullscreen_choice(), Some(false));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// `--cycles auto` over a file's `cycles=3000`: a report has it, though
    /// it is the default.
    #[test]
    fn an_option_that_equals_the_default_is_chosen() {
        let file = crate::config::parse("[emulator]\ncycles=3000\n", Path::new(""), None);
        let mut settings = Settings::from_config(&file);
        apply_args(&mut settings, &args(&["--cycles", "auto"])).unwrap();
        let sent = rust_dos::almanac::report_settings(&settings, None);
        assert_eq!(sent["emulator"]["cycles"], "auto");
        assert_eq!(sent["emulator"].len(), 1);
    }

    #[test]
    fn a_cd_image_that_is_not_there_stops_the_start() {
        // Lands of Lore's package with its CD's path written wrong: the
        // machine would start without D:, and LOLCD.EXE end at once.
        let base = scratch("missing-cd");
        let game = base.join("game");
        std::fs::create_dir_all(&game).unwrap();
        let disc = base.join("disc").join("LOLCD.iso");
        let text = format!("[drives]\nC=\"{}\"\nD=\"{}\" cdrom\n", game.display(), disc.display());
        let config = crate::config::parse(&text, &base, None);
        // The mounts alone: `create_cpu` would also open the log file,
        // the user's own rust-dos.log where no --log is given, and set
        // the process's crash hooks.
        let mut cpu = crate::cpu::Cpu::with_memory(game.clone(), 4);
        let error = super::mount_other_drives(&mut cpu, &config, false).expect_err("an error");
        assert!(error.contains("The CD-ROM drive D:"), "{error}");
        assert!(error.contains("LOLCD.iso"), "{error}");
        std::fs::remove_dir_all(&base).unwrap();
    }
}
