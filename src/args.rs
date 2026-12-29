//! The command line: the window's options, and the `run` subcommand.

use clap::Parser;

use crate::cpu::CoreMode;
use crate::timer;

#[derive(Parser, Debug)]
#[command(author, version = rust_dos::build_info::VERSION, about, long_about = None)]
pub(crate) struct Args {
    /// Window scale factor [default: 1, or the config file's scale]
    #[arg(short, long, value_parser = clap::value_parser!(u32).range(1..=16))]
    pub(crate) scale: Option<u32>,

    /// Start fullscreen, whatever the config file's or a game profile's
    /// fullscreen says. The files aren't changed
    #[arg(long, conflicts_with = "windowed")]
    pub(crate) fullscreen: bool,

    /// Start in a window, whatever the config file's or a game profile's
    /// fullscreen says. The files aren't changed
    #[arg(long)]
    pub(crate) windowed: bool,

    /// Show each frame when the machine's display draws it, for a display
    /// with a variable refresh rate (G-Sync, FreeSync) [default: the
    /// config file's vrr]
    #[arg(long)]
    pub(crate) vrr: bool,

    /// The most frames a second a program may show, on any card: auto
    /// (60, and a present that waits for the retrace at the display's
    /// rate), off, or 10 to 240 [default: auto, or the config file's
    /// fps_cap]
    #[arg(long, value_name = "FPS", value_parser = parse_fps_cap)]
    pub(crate) fps_cap: Option<FpsCap>,

    /// The card a ToadForce tells Windows programs it is: toadforce (its
    /// own identity) or geforce4_mx [default: the config file's
    /// toadforce_identity]
    #[arg(long, value_name = "NAME", value_parser = parse_toadforce_identity)]
    pub(crate) toadforce_identity: Option<rust_dos::win32::identity::ToadForceIdentity>,

    /// Keep the window hidden, for runs driven through the debug server:
    /// the 3dfx card is still drawn with OpenGL (renderer=opengl), on the
    /// host's GPU, where SDL_VIDEO_DRIVER=dummy has no OpenGL. A host
    /// without OpenGL 3 gets SDL's renderer and the software card
    #[arg(long)]
    pub(crate) hidden: bool,

    /// What plays the sound: auto, sdl (SDL's sound device) or null (the
    /// null output: nothing plays, and its queue empties at exactly the
    /// output's rate) [default: the config file's audio_output]
    #[arg(long, value_name = "OUTPUT", value_parser = parse_audio_output)]
    pub(crate) audio_output: Option<rust_dos::audio::OutputChoice>,

    /// Start with the sound off, as Ctrl+F8 does: the sound device gets
    /// silence, and the debug server's stream and recordings keep the sound
    #[arg(long)]
    pub(crate) mute: bool,

    /// Show the picture on a screen in a 3D scene in a VR headset, through
    /// OpenXR (SteamVR, Monado) [default: the config file's [vr] mode]
    #[arg(long, conflicts_with = "vr_desktop")]
    pub(crate) vr: bool,

    /// Show the picture on a screen in a 3D scene in the window, with a
    /// camera moved with the mouse while Ctrl+Shift is held
    #[arg(long)]
    pub(crate) vr_desktop: bool,

    /// The 3D scene: a glTF file (.glb or .gltf) exported from Blender, with
    /// the mesh the picture goes on named "screen" [default: the config
    /// file's, or the built-in room]
    #[arg(long, value_name = "FILE")]
    pub(crate) vr_scene: Option<std::path::PathBuf>,

    /// How the headset's pictures get to the OpenXR runtime: auto, gl
    /// (GLX/WGL), egl or vulkan [default: the config file's [vr] graphics]
    #[arg(long, value_name = "API", value_parser = parse_vr_graphics)]
    pub(crate) vr_graphics: Option<rust_dos::vr::VrGraphics>,

    /// The headset's eye images, in percent of the size its runtime
    /// recommends (30 to 150) [default: the config file's [vr] resolution]
    #[arg(long, value_name = "PERCENT", value_parser = clap::value_parser!(u32).range(30..=150))]
    pub(crate) vr_resolution: Option<u32>,

    /// Write what the OpenXR runtime and OpenGL offer the headset to
    /// vr-probe.log in Rust-DOS's folder and the console, then quit
    #[arg(long)]
    pub(crate) vr_probe: bool,

    /// The folder or disk image that is drive C:; one that isn't there is
    /// an error [default: the config file's C:, or "."]
    #[arg(short, long, value_hint = clap::ValueHint::AnyPath)]
    pub(crate) dir: Option<String>,

    /// Whether `dir` is a folder dropped onto the program's icon
    /// (`startup::take_dropped`), which the messages about drive C: name
    /// in place of -d.
    #[arg(skip)]
    pub(crate) dir_dropped: bool,

    /// Configuration file to use instead of ./rust-dos.conf, the one next
    /// to the executable or the per-user default
    #[arg(short, long, value_name = "FILE", conflicts_with = "no_config")]
    pub(crate) config: Option<std::path::PathBuf>,

    /// Don't read or create any configuration file
    #[arg(long)]
    pub(crate) no_config: bool,

    /// Keep emulator data and the shared game library beside the executable
    #[arg(long, global = true)]
    pub(crate) portable: bool,

    /// Write the log to FILE, replacing it, instead of rust-dos.log in the
    /// configuration directory, so instances running at the same time keep
    /// separate logs
    #[arg(long, value_name = "FILE")]
    pub(crate) log: Option<std::path::PathBuf>,

    /// Start at the DOS prompt, without booting the disk image that boots
    /// at startup (`-boot` in [drives])
    #[arg(long)]
    pub(crate) no_boot: bool,

    /// Start the HTTP/WebSocket debug server (local-only, unauthenticated).
    /// Optionally takes the listen address. With port 0 the system picks a
    /// free port, and the "Debug server listening on" line gives it.
    #[arg(long, value_name = "ADDR", num_args = 0..=1, default_missing_value = "127.0.0.1:8086")]
    pub(crate) debug_server: Option<std::net::SocketAddr>,

    /// Quit when the process that started rust-dos ends, or the process
    /// PID: as POST /api/control/quit does, with exit code 4. If the
    /// process has ended already, rust-dos exits at once
    #[arg(
        long,
        value_name = "PID",
        num_args = 0..=1,
        value_parser = clap::value_parser!(u32).range(1..=i32::MAX as i64),
        conflicts_with = "relay"
    )]
    pub(crate) exit_with_parent: Option<Option<u32>>,

    /// Instruction trace ring buffer capacity (entries, ~64 bytes each).
    /// Allocated only once tracing is enabled via the debug server.
    #[arg(long, default_value_t = 1_000_000)]
    pub(crate) trace_capacity: usize,

    /// Profile the emulator from startup, and write where its time went to
    /// FILE as JSON when it exits, with a table (FILE.txt) and folded
    /// stacks for flame graphs (FILE.folded) beside it (docs/profiling.md)
    #[arg(long, value_name = "FILE")]
    pub(crate) profile: Option<std::path::PathBuf>,

    /// Write what Windows programs ask of DirectDraw, Direct3D and OpenGL
    /// to FILE, each call or state the first time it comes, and all of
    /// them with their counts to FILE.counts (docs/llm-debugging.md)
    #[arg(long, value_name = "FILE")]
    pub(crate) trace_3d: Option<std::path::PathBuf>,

    /// Samples a second for --profile (10 to 20000)
    #[arg(long, value_name = "HZ", default_value_t = rust_dos::profile::session::DEFAULT_HZ,
          value_parser = clap::value_parser!(u32).range(rust_dos::profile::session::MIN_HZ as i64..=rust_dos::profile::session::MAX_HZ as i64))]
    pub(crate) profile_hz: u32,

    /// Emulated CPU speed in instructions per millisecond, "max" for as
    /// fast as the host keeps up with, or "auto" for the speed the running
    /// program's frames show it needs (optionally with the least speed,
    /// "auto 5000") [default: auto, or the config file's cycles]
    #[arg(long, value_name = "N|max|auto", value_parser = timer::CpuSpeed::parse)]
    pub(crate) cycles: Option<timer::CpuSpeed>,

    /// Run on emulated time alone: the clock starts at --start-time, the
    /// speed is fixed (--cycles N, or 3000 when it would be auto or max),
    /// and the debug server's input arrives at emulated times. With
    /// --debug-server the machine starts paused
    #[arg(long)]
    pub(crate) deterministic: bool,

    /// With --deterministic, run as fast as the host can rather than at
    /// real time: each host frame runs one input tick (10 ms) of emulated
    /// time, or a sixtieth of a second while OpenGL draws a 3D card, and
    /// doesn't wait for the next. The run is the same; the sound is muted
    #[arg(long, requires = "deterministic")]
    pub(crate) unpaced: bool,

    /// The date and time the clock starts at with --deterministic
    /// [default: 1995-04-11 12:34:56]
    #[arg(long, value_name = "YYYY-MM-DD HH:MM:SS", requires = "deterministic", value_parser = rust_dos::deterministic::parse_start)]
    pub(crate) start_time: Option<chrono::NaiveDateTime>,

    /// Play an input script from the first input point: a JSON array of
    /// the events POST /api/input/batch takes, waits for the machine
    /// included (docs/llm-debugging.md)
    #[arg(long, value_name = "FILE")]
    pub(crate) input_script: Option<std::path::PathBuf>,

    /// Record the keyboard and mouse input given in the window to FILE as
    /// an input script, written when rust-dos exits. With --deterministic
    /// a replay of it with --input-script gives the same run
    #[arg(long, value_name = "FILE")]
    pub(crate) record_input: Option<std::path::PathBuf>,

    /// What runs the programs' instructions: auto (the interpreter, and the
    /// dynamic recompiler for protected-mode programs), dynamic or normal
    /// [default: auto, or the config file's core]
    #[arg(long, value_name = "auto|dynamic|normal", value_parser = CoreMode::parse)]
    pub(crate) core: Option<CoreMode>,

    /// Launch a game at startup: a profile in the games folder beside the
    /// configuration file, by its file name or its name
    #[arg(long, value_name = "NAME", conflicts_with = "import")]
    pub(crate) game: Option<String>,

    /// Import a game as a game profile, and launch it: its package (a zip
    /// or 7z archive, or a folder with a rust-dos.conf), or a game set up
    /// for DOSBox (a GOG install's folder, a folder with DOSBox
    /// configuration files, or one of them)
    #[arg(long, value_name = "PATH")]
    pub(crate) import: Option<std::path::PathBuf>,

    /// Let the game of --import use the drives of its configuration that
    /// are outside its own folder, which are left out otherwise
    #[arg(long, requires = "import")]
    pub(crate) allow_outside_drives: bool,

    /// Relay LAN rooms for other rust-dos instances on this UDP port,
    /// without starting the emulator
    #[arg(long, value_name = "PORT", num_args = 0..=1, default_missing_value = "21213")]
    pub(crate) relay: Option<u16>,

    /// One password for all the rooms of --relay
    #[arg(long, value_name = "PASSWORD", requires = "relay")]
    pub(crate) relay_password: Option<String>,

    /// Take no machine-wide run lock. Every emulator run takes it shared
    /// unless told not to (`run_lock=off` in the config file)
    #[arg(long, conflicts_with_all = ["run_lock", "run_lock_exclusive", "run_lock_wait"])]
    pub(crate) no_run_lock: bool,

    /// The machine-wide run lock's directory, and fail instead of running
    /// without the lock when it can't be taken [default: the config
    /// file's run_lock, $RUST_DOS_RUN_LOCK_DIR, or run-lock in the profile
    /// directory]
    #[arg(long, value_name = "DIR")]
    pub(crate) run_lock: Option<std::path::PathBuf>,

    /// Take the run lock exclusive, for a measurement: wait for every
    /// other run to end, and keep new ones out until this one ends
    #[arg(long)]
    pub(crate) run_lock_exclusive: bool,

    /// Wait at most this long for the run lock, then exit with code 3
    /// before opening a window [default: 0, no limit]
    #[arg(long, value_name = "SECONDS")]
    pub(crate) run_lock_wait: Option<u64>,

    /// Files or folders to open as if dropped onto the window, as dropping
    /// them onto the program's icon gives: a folder is drive C: (unless -d
    /// gives one), and a game set up for DOSBox, a package, a CD, floppy
    /// or hard disk image or a program does what a drop onto the window
    /// does (images and folders first)
    #[arg(
        value_name = "PATH",
        value_hint = clap::ValueHint::AnyPath,
        value_parser = clap::builder::TypedValueParser::try_map(
            clap::builder::PathBufValueParser::new(),
            existing_path
        ),
        conflicts_with_all = ["game", "import", "relay", "vr_probe"]
    )]
    pub(crate) paths: Vec<std::path::PathBuf>,

    #[command(subcommand)]
    pub(crate) command: Option<Command>,
}

impl Args {
    /// `--fullscreen` (true) or `--windowed` (false): the run's choice,
    /// over the configuration file's `fullscreen` and a game profile's.
    pub(crate) fn fullscreen_choice(&self) -> Option<bool> {
        if self.fullscreen {
            Some(true)
        } else if self.windowed {
            Some(false)
        } else {
            None
        }
    }
}

#[derive(clap::Subcommand, Debug)]
pub(crate) enum Command {
    /// Run a DOS program, batch file or command without a window, as a
    /// tool of the host: what it prints goes to standard output, standard
    /// input is typed at its keyboard, and its exit code is rust-dos's
    Run(RunArgs),
    /// List or extract an InstallShield archive or selected Inno 5.5/5.6
    /// GOG installer without running its setup executable
    Unpack(UnpackArgs),
    /// Write a disk image's changes into the image: the delta file beside
    /// it (IMAGE.rdelta), or the one --delta names, which is deleted after
    Commit(CommitArgs),
    /// Report to almanac.rust-dos.com how a game plays with the settings
    /// rust-dos starts with: the configuration file's (or --config's),
    /// the machine options given before `report`, and the profile --game
    /// names. The program's file tells the almanac which game and version
    /// it is
    Report(ReportArgs),
    /// Write a configuration for a game from its folder: the disc images
    /// and installer found there, and the settings almanac.rust-dos.com
    /// has for the game, where a way of keeping games wants it
    /// (exo-layout, rust-dos or package)
    MakeConfig(MakeConfigArgs),
    /// Record a configuration's settings as the ones a game was validated
    /// with, in the metadata file beside it (`config_hash` and
    /// `[known_good]`); with --check, compare the configuration with
    /// them, and with --restore, put them back
    KnownGood(KnownGoodArgs),
    /// Hold the machine-wide run lock around a command, or list who holds
    /// it: `lock shared|exclusive -- CMD`, `lock status`, as rust-dos-lock
    /// does (`lock --help`)
    #[command(disable_help_flag = true)]
    Lock(LockArgs),
}

#[derive(clap::Args, Debug)]
pub(crate) struct KnownGoodArgs {
    /// The configuration file, such as a game's rust-dos.conf or its
    /// profile; the metadata is the .meta file beside it
    pub(crate) config: std::path::PathBuf,

    /// Compare the configuration with its known-good settings and list
    /// the differences, writing nothing. Exits with 0 when it has them,
    /// 1 when it doesn't, and 2 when there are none to compare with or
    /// they were edited
    #[arg(long, conflicts_with = "restore")]
    pub(crate) check: bool,

    /// Put the known-good settings back into the configuration file
    #[arg(long)]
    pub(crate) restore: bool,
}

#[derive(clap::Args, Debug)]
pub(crate) struct MakeConfigArgs {
    /// Where the configuration goes: exo-layout, or exo (a collection
    /// that follows the eXo layout, a popular convention: the .conf and
    /// .bat in <collection>\!<name>\<year>\<game>, such as
    /// eXoWin9x\!win9x\1998\<game>, or beside the dosbox.conf of a game
    /// in a collection's ! folder, such as eXoDOS\!dos\<game>), rust-dos
    /// (a profile in the games folder beside rust-dos's configuration
    /// file) or package (rust-dos.conf in the game's folder, which
    /// RetroArch's core, Batocera and ROCKNIX load as a game)
    #[arg(value_parser = parse_profile)]
    pub(crate) profile: rust_dos::make_config::Profile,

    /// The game's folder, with its disc images; for exo-layout, the one
    /// in <collection>\<year>, or the one with the game's dosbox.conf in
    /// a collection's ! folder. Its name gives the game's name and year
    /// when it is written as `Name (Year)`. With --all, the collection's
    /// ! folder
    pub(crate) dir: std::path::PathBuf,

    /// The game's name [default: from the folder's name]
    #[arg(long)]
    pub(crate) name: Option<String>,

    /// The year it came out, which picks among games of one name
    /// [default: from the folder's name]
    #[arg(long, value_parser = clap::value_parser!(i32).range(1970..=2100))]
    pub(crate) year: Option<i32>,

    /// The almanac's game, by its slug (the last part of its page's
    /// address), when the name finds several
    #[arg(long)]
    pub(crate) slug: Option<String>,

    /// The game's program on the host, installed already: the almanac
    /// finds the game and version by its checksums
    #[arg(long, value_name = "FILE")]
    pub(crate) program: Option<std::path::PathBuf>,

    /// Ask the almanac nothing: the profile's own settings alone
    #[arg(long)]
    pub(crate) offline: bool,

    /// The disc images, in order, for D: [default: those in the folder]
    #[arg(long = "disc", value_name = "IMAGE")]
    pub(crate) discs: Vec<std::path::PathBuf>,

    /// The folder that is C:, where the installer puts the game
    /// [default: Game in the folder for exo-layout, installed for
    /// rust-dos; the folder itself for package]
    #[arg(long, value_name = "DIR")]
    pub(crate) installed: Option<std::path::PathBuf>,

    /// The game's program once installed, as the emulated machine sees
    /// it: a full DOS path from an emulated drive's root, such as
    /// "C:\Program Files\Game\GAME.EXE" (not a path on this computer,
    /// nor one from the current folder): [launch]'s game=
    #[arg(long = "game-program", value_name = "DOS_PROGRAM")]
    pub(crate) game_program: Option<String>,

    /// The folder that is current while the game runs, as the emulated
    /// machine sees it: a full DOS path from an emulated drive's root,
    /// such as C:\PREH (not a path on this computer, nor one from the
    /// current folder): [launch]'s folder=. The game looks for its files
    /// there; empty means the program's own folder
    #[arg(long = "game-folder", value_name = "DOS_DIRECTORY")]
    pub(crate) game_folder: Option<String>,

    /// The installer, as the emulated machine sees it: a full DOS path
    /// from an emulated drive's root, such as D:\SETUP.EXE (not a path
    /// on this computer, nor one from the current folder) [default: the
    /// program the first disc's AUTORUN.INF opens, or its SETUP.EXE]
    #[arg(long, value_name = "DOS_PROGRAM")]
    pub(crate) installer: Option<String>,

    /// What follows the game's program on its command line
    #[arg(long = "args", value_name = "ARGS", allow_hyphen_values = true)]
    pub(crate) game_args: Option<String>,

    /// Close rust-dos when the game ends [default: yes for exo-layout]
    #[arg(long, value_name = "BOOL", value_parser = clap::builder::BoolishValueParser::new())]
    pub(crate) exit: Option<bool>,

    /// The folder of rust-dos's configuration file, for the rust-dos
    /// profile [default: --config's, else the usual one for this system]
    #[arg(long, value_name = "DIR")]
    pub(crate) config_dir: Option<std::path::PathBuf>,

    /// Replace files that are there
    #[arg(long)]
    pub(crate) force: bool,

    /// Make the configuration of every game in a collection's ! folder,
    /// such as <collection>\!dos. Asks the almanac nothing, and prints
    /// what became of each game. It takes none of the options that say
    /// one game's name, files or programs
    #[arg(
        long,
        conflicts_with_all = [
            "name", "year", "slug", "program", "discs", "installed", "game_program", "game_folder",
            "installer", "game_args",
        ]
    )]
    pub(crate) all: bool,

    /// Print the files, and write nothing
    #[arg(long)]
    pub(crate) dry_run: bool,
}

fn parse_profile(value: &str) -> Result<rust_dos::make_config::Profile, String> {
    rust_dos::make_config::Profile::parse(value)
        .ok_or_else(|| "exo-layout (or exo), rust-dos or package (retroarch)".to_string())
}

#[derive(clap::Args, Debug)]
pub(crate) struct ReportArgs {
    /// The game's program: the file its players start, whose name, size
    /// and checksums the almanac knows it by. A file on the host, else a
    /// full DOS path on a drive the game starts with (D:\GAME.EXE on a CD
    /// image) [default: the program [launch] starts]
    pub(crate) program: Option<std::path::PathBuf>,

    /// How it plays: green (runs great), yellow (playable, some problems)
    /// or red (not playable)
    #[arg(long, default_value = "green", value_parser = parse_rating)]
    pub(crate) rating: rust_dos::almanac::Rating,

    /// The game's name, which finds it in the almanac when its file isn't
    /// known there, and names a new game [default: --game's profile's]
    #[arg(long)]
    pub(crate) name: Option<String>,

    /// The year the game came out, for a game the almanac hasn't one of
    /// [default: --game's profile's]
    #[arg(long, value_parser = clap::value_parser!(i32).range(1970..=2100))]
    pub(crate) year: Option<i32>,

    /// Its publisher, for a game the almanac hasn't one of [default:
    /// --game's profile's]
    #[arg(long)]
    pub(crate) publisher: Option<String>,

    /// What players should know: what the game needs, a problem left
    /// [default: --game's profile's]
    #[arg(long)]
    pub(crate) notes: Option<String>,

    /// The report's key, a UUID: a later report with the same key on the
    /// same game replaces this one. [default: --game's profile's, which
    /// gets one if it has none; else a new one, printed]
    #[arg(long, value_name = "UUID")]
    pub(crate) key: Option<String>,

    /// Leave out the gamepad mapping of --game's profile, which is sent
    /// if you made it: one of a profile that came with its game never is
    #[arg(long)]
    pub(crate) no_gamepad: bool,

    /// Leave out how --game's profile has the game played on a touchscreen
    /// (`[touch]`), which is sent as the gamepad mapping is
    #[arg(long)]
    pub(crate) no_touch: bool,

    /// Send the two speeds of `cycles=auto 10000-60000`: you played the
    /// game at both, it was worth playing at the first and ran as it
    /// should at the second
    #[arg(long)]
    pub(crate) speed_range: bool,

    /// Print the game the report would go to, its settings, its gamepad
    /// mapping, its touch settings and its speed range, and send nothing
    #[arg(long)]
    pub(crate) dry_run: bool,
}

/// `report --rating`'s value.
fn parse_rating(value: &str) -> Result<rust_dos::almanac::Rating, String> {
    match value.to_ascii_lowercase().as_str() {
        "green" => Ok(rust_dos::almanac::Rating::Green),
        "yellow" => Ok(rust_dos::almanac::Rating::Yellow),
        "red" => Ok(rust_dos::almanac::Rating::Red),
        _ => Err("green, yellow or red".to_string()),
    }
}

#[derive(clap::Args, Debug)]
pub(crate) struct LockArgs {
    /// shared|exclusive [--dir DIR] [--wait SECONDS] [--name NAME] -- CMD,
    /// or status [--dir DIR] [--json]
    #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
    pub(crate) args: Vec<std::ffi::OsString>,
}

#[derive(clap::Args, Debug)]
pub(crate) struct CommitArgs {
    /// The disk image
    pub(crate) image: std::path::PathBuf,

    /// The delta file [default: IMAGE.rdelta beside the image]
    #[arg(long, value_name = "FILE")]
    pub(crate) delta: Option<std::path::PathBuf>,
}

#[derive(clap::Args, Debug)]
pub(crate) struct UnpackArgs {
    /// The cabinet set's header, InstallShield 3 archive, or Inno setup EXE
    /// (with any -1.bin, -2.bin slices of it beside it)
    pub(crate) archive: std::path::PathBuf,

    /// List the files, the file groups and the entries that can't be read,
    /// instead of extracting
    #[arg(short, long)]
    pub(crate) list: bool,

    /// The folder to extract into [default: the current one; Inno requires
    /// an explicitly named, new folder]
    #[arg(short, long, value_name = "DIR")]
    pub(crate) to: Option<std::path::PathBuf>,

    /// Extract only the files of this file group (several may be given)
    #[arg(short, long, value_name = "NAME")]
    pub(crate) group: Vec<String>,

    /// The cabinet's compressed files are raw deflate ending each chunk
    /// with 00 00 FF FF, as in some early sets (Unshield's -O)
    #[arg(short = 'O', long)]
    pub(crate) old_compression: bool,
}

#[derive(clap::Args, Debug)]
pub(crate) struct RunArgs {
    /// The folder that is drive C: [default: the current one]
    #[arg(short, long)]
    pub(crate) dir: Option<std::path::PathBuf>,

    /// Instructions per emulated millisecond
    #[arg(long, default_value_t = 100_000)]
    pub(crate) cycles: u32,

    /// The machine's memory in MB [default: 16, the 486's, or 64 with
    /// --builtin-windows]
    #[arg(long, value_parser = clap::value_parser!(u32).range(1..=256))]
    pub(crate) mem: Option<u32>,

    /// Print the text screen at the end when nothing was printed through
    /// DOS, for programs that write to the screen's memory
    #[arg(long)]
    pub(crate) screen: bool,

    /// Have the built-in Windows on from the start (the config file's
    /// builtin_windows=true); without it, it starts for the first Windows
    /// program (builtin_windows=auto)
    // `--win32` is its name from before 1.11.0, kept hidden.
    #[arg(long = "builtin-windows", alias = "win32")]
    pub(crate) win32: bool,

    /// The command line, as typed at the DOS prompt
    #[arg(required = true, trailing_var_arg = true, allow_hyphen_values = true)]
    pub(crate) command: Vec<String>,
}

/// `--audio-output`'s value.
fn parse_audio_output(value: &str) -> Result<rust_dos::audio::OutputChoice, String> {
    rust_dos::audio::OutputChoice::parse(value).ok_or_else(|| "auto, sdl or null".to_string())
}

/// `--fps-cap`'s value.
#[derive(Clone, Copy, Debug)]
pub(crate) struct FpsCap(pub(crate) rust_dos::frame_cap::Cap);

fn parse_fps_cap(value: &str) -> Result<FpsCap, String> {
    rust_dos::frame_cap::parse(value)
        .map(FpsCap)
        .ok_or_else(|| "auto, off, or 10 to 240".to_string())
}

/// `--toadforce-identity`'s value.
fn parse_toadforce_identity(
    value: &str,
) -> Result<rust_dos::win32::identity::ToadForceIdentity, String> {
    use rust_dos::win32::identity::ToadForceIdentity;
    ToadForceIdentity::parse(value)
        .ok_or_else(|| ToadForceIdentity::ALL.map(|i| i.name()).join(" or "))
}

/// `--vr-graphics`'s value.
fn parse_vr_graphics(value: &str) -> Result<rust_dos::vr::VrGraphics, String> {
    rust_dos::vr::VrGraphics::parse(value).ok_or_else(|| "auto, gl, egl or vulkan".to_string())
}

/// A path given without an option: refused unless it is there, so a
/// mistyped subcommand stops the start with an error, as it did before
/// paths could be given, rather than being opened as a missing file. The
/// path is taken as the host gives it, so a name that isn't Unicode is
/// accepted as the window's drop accepts it.
fn existing_path(path: std::path::PathBuf) -> Result<std::path::PathBuf, String> {
    if path.exists() {
        return Ok(path);
    }
    let names = path.to_str().map(similar_subcommands).unwrap_or_default();
    let quoted: Vec<String> = names.iter().map(|name| format!("'{name}'")).collect();
    match quoted.as_slice() {
        [] => Err("no such file or folder, and no subcommand of that name (see --help)".into()),
        [name] => Err(format!("no such file or folder; a similar subcommand exists: {name}")),
        _ => Err(format!(
            "no such file or folder; some similar subcommands exist: {}",
            quoted.join(", ")
        )),
    }
}

/// The subcommands `word` may be a slip of, the closest last, as clap's
/// tip for a mistyped one names them: those whose Jaro similarity to it
/// is over 0.7, as clap's `did_you_mean` finds them, in either case. None
/// for what looks like a path. Built, the command has clap's `help`
/// subcommand too.
fn similar_subcommands(word: &str) -> Vec<String> {
    use clap::CommandFactory;
    if word.contains(['/', '\\', ':', '.']) {
        return Vec::new();
    }
    let word = word.to_ascii_lowercase();
    let mut command = Args::command();
    command.build();
    let mut similar: Vec<(f64, String)> = command
        .get_subcommands()
        .map(|sub| sub.get_name().to_string())
        .map(|name| (jaro(&word, &name), name))
        .filter(|(similarity, _)| *similarity > 0.7)
        .collect();
    similar.sort_by(|a, b| a.0.total_cmp(&b.0));
    similar.into_iter().map(|(_, name)| name).collect()
}

/// The Jaro similarity of `a` and `b`, from 0 to 1, as the strsim crate
/// that clap's tips use works it out.
fn jaro(a: &str, b: &str) -> f64 {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    if a.is_empty() || b.is_empty() {
        return if a.is_empty() && b.is_empty() { 1.0 } else { 0.0 };
    }
    let range = (a.len().max(b.len()) / 2).saturating_sub(1);
    let (mut a_matched, mut b_matched) = (vec![false; a.len()], vec![false; b.len()]);
    let mut matches = 0;
    for (i, ca) in a.iter().enumerate() {
        let window = i.saturating_sub(range)..b.len().min(i + range + 1);
        if let Some(j) = window.into_iter().find(|&j| !b_matched[j] && b[j] == *ca) {
            a_matched[i] = true;
            b_matched[j] = true;
            matches += 1;
        }
    }
    if matches == 0 {
        return 0.0;
    }
    let in_a = a.iter().zip(&a_matched).filter(|(_, m)| **m).map(|(c, _)| c);
    let in_b = b.iter().zip(&b_matched).filter(|(_, m)| **m).map(|(c, _)| c);
    let transpositions = in_a.zip(in_b).filter(|(x, y)| x != y).count() / 2;
    let m = matches as f64;
    (m / a.len() as f64 + m / b.len() as f64 + (m - transpositions as f64) / m) / 3.0
}
