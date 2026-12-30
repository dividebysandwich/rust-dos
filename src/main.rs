// mimalloc on Windows, where Rust's allocator takes each block from the
// process heap: a game that draws through the built-in OPENGL32 makes
// tens of thousands of draws a second, each with a few dozen small
// blocks, and the heap's calls took 7.7 % of the host's time in Soldier
// of Fortune II's fights (#2363). Also on musl (Alpine Linux), whose
// malloc takes one lock for every block: in a GLQuake demo it took about
// 6 % of the emulator's own time, and mimalloc about 3 %. The other
// systems' allocators are left as they are, and a build without the
// `mimalloc` feature keeps Rust's.
#[cfg(all(any(windows, target_env = "musl"), feature = "mimalloc"))]
#[global_allocator]
static ALLOCATOR: mimalloc::MiMalloc = mimalloc::MiMalloc;

use sdl3::event::{Event, WindowEvent};
use sdl3::keyboard::{Keycode, Mod, Scancode};
use sdl3::mouse::{MouseButton, MouseWheelDirection};
use std::collections::HashMap;
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Duration;

use crate::audio::pump_audio;
use crate::config::Settings;
use crate::config_ui::osd::Osd;
use crate::config_ui::hotkey_help::HelpPause;
use crate::config_ui::{ConfigUi, Host};
use crate::cpu::Cpu;
use crate::display::Display;
use crate::capture::avi::VideoRecorder;
use crate::clipboard::Clipboard;
use crate::capture::wav::WavWriter;
use crate::recorder::ScreenRecorder;
use rust_dos::speedrange::{Front, GameSpeed};
use crate::timer::CpuSpeed;

mod args;
mod clipboard;
mod command_line;
mod config_file;
mod crash_dialog;
mod debug;
mod display;
mod input;
mod main_almanac;
mod main_host;
mod main_make_config;
mod main_report;
mod monitor_power;
mod parent_watch;
mod path_errors;
mod run_lock;
mod sdl_audio;
mod sdl_keys;
mod startup;
#[cfg(test)]
mod test_dir;

// The emulator itself is the library crate; the debug server and the
// window's display are private to the binary. These re-exports let the
// binary's modules refer to the library modules as `crate::...`.
use rust_dos::{
    audio, capture, config, config_ui, cpu, disk, exec, games, joystick, keyboard, mount, recorder, shell, timer,
    video,
};
use rust_dos::achievements::{Achievements, http::HttpTransport};
use rust_dos::consent::{self, Consent};
use rust_dos::games::ActiveGame;
use rust_dos::hardware::Hardware;
use rust_dos::hostframes::Phase;
use rust_dos::hotkeys::Action;
use rust_dos::profile::{self, Zone};
use rust_dos::soundwatch::Helper;
use rust_dos::savestate::{self, slots};
use rust_dos::voodoo::overlay::Tell;
use rust_dos::win32::installed::Request;

use crate::args::{Args, Command};
use crate::config_file::{Saved, config_warning, games_dir, load_config, mounted_drives};
use crate::input::{
    CAPTURED, apply_keyboard_layout, chord_key, forget_hotkey_mods, match_host_input, pad_snapshot, pad_state, play_remote_pad, release_hotkey_mods, release_input, sdl_button_to_index, step_autoinput,
    sync_locks, ui_key,
};
use crate::main_host::MainHost;
use crate::monitor_power::{power_off, power_on, resync};
use crate::startup::{apply_args, create_cpu, game_to_launch, start_debug_hub, start_dos};
#[cfg(windows)]
use crate::startup::leave_explorer_console;
#[cfg(test)]
use crate::startup::open_log_file;

// On a laptop with two graphics chips, NVIDIA's (Optimus) and AMD's
// (PowerXpress) drivers put a program on the discrete one when its .exe
// exports these as 1; otherwise OpenGL runs on the integrated chip. The
// exports are made by the linker (build.rs passes /EXPORT for them).
#[cfg(all(windows, target_env = "msvc"))]
#[unsafe(no_mangle)]
#[used]
#[allow(non_upper_case_globals)]
pub static NvOptimusEnablement: u32 = 1;
#[cfg(all(windows, target_env = "msvc"))]
#[unsafe(no_mangle)]
#[used]
#[allow(non_upper_case_globals)]
pub static AmdPowerXpressRequestHighPerformance: u32 = 1;

/// Deletes the overlays state loads put in new folders of this run's, when
/// dropped at the end of `main`.
struct FreshOverlays;

impl Drop for FreshOverlays {
    fn drop(&mut self) {
        rust_dos::savestate::overlays::remove_fresh();
    }
}

/// The window's title, after the game's where its metadata gives one.
const WINDOW_TITLE: &str = "Rust DOS Emulator";

/// `rust-dos known-good CONFIG [--check | --restore]`: the exit code.
fn known_good_command(args: args::KnownGoodArgs) -> i32 {
    use rust_dos::known_good::{self, Check};
    let conf = &args.config;
    if args.check || args.restore {
        let Some((_, check)) = known_good::check_file(conf) else {
            eprintln!("{}: no metadata beside it, or it can't be read", conf.display());
            return 2;
        };
        match check {
            Check::Unrecorded => {
                eprintln!("{}: no known-good settings recorded", conf.display());
                return 2;
            }
            Check::Edited => {
                eprintln!(
                    "{}: the known-good settings were edited: they don't match config_hash",
                    conf.display()
                );
                return 2;
            }
            Check::Matches => {
                println!("{}: has its known-good settings", conf.display());
                return 0;
            }
            Check::Differs(list) if args.check => {
                println!(
                    "{}: differs from its known-good settings in {}:",
                    conf.display(),
                    list.len()
                );
                for difference in &list {
                    println!("  {}", difference.describe());
                }
                return 1;
            }
            Check::Differs(_) => {}
        }
        return match known_good::restore(conf) {
            Ok(restored) => {
                let list = &restored.differences;
                println!("{}: restored {} settings", conf.display(), list.len());
                let by_hand = known_good::by_hand(list);
                if !by_hand.is_empty() {
                    println!("Change these by hand:");
                    for difference in by_hand {
                        println!("  {}", difference.describe());
                    }
                    return 1;
                }
                0
            }
            Err(e) => {
                eprintln!("{}", e);
                2
            }
        };
    }
    match known_good::record(conf) {
        Ok(hash) => {
            let meta = rust_dos::metadata::path_of(conf);
            println!("{}: known-good settings recorded ({})", meta.display(), hash);
            0
        }
        Err(e) => {
            eprintln!("{}", e);
            2
        }
    }
}

fn main() -> Result<ExitCode, String> {
    // Libraries loaded by name come from the program's folder, Windows'
    // and PATH, and not from the current folder, which can be a game's.
    #[cfg(windows)]
    // SAFETY: an empty wide string, which Windows copies.
    unsafe {
        windows_sys::Win32::System::LibraryLoader::SetDllDirectoryW([0u16].as_ptr());
    }
    let mut args = startup::parse_args(command_line::args());
    rust_dos::hostdirs::init_portable(args.portable)?;
    match args.command.take() {
        Some(Command::Run(run)) => {
            // An emulator run like any other, under the run lock; it reads
            // no configuration file.
            let run_lock = match run_lock::take(&args, None, None) {
                Ok(taken) => taken,
                Err(code) => std::process::exit(code),
            };
            config_file::keep_from_machine(None);
            let code = rust_dos::cli::run(rust_dos::cli::RunOptions {
                command: run.command,
                dir: run.dir.unwrap_or_else(|| std::path::PathBuf::from(".")),
                cycles: run.cycles,
                memory_mb: run.mem.map(|mb| mb as usize),
                screen: run.screen,
                win32: run.win32,
            });
            drop(run_lock);
            std::process::exit(code)
        }
        Some(Command::Lock(lock)) => {
            std::process::exit(rust_dos_runlock::cli::main("rust-dos lock", lock.args))
        }
        Some(Command::Unpack(unpack)) => {
            std::process::exit(rust_dos::unpack::run(rust_dos::unpack::UnpackOptions {
                archive: unpack.archive,
                list: unpack.list,
                to: unpack.to.unwrap_or_else(|| std::path::PathBuf::from(".")),
                groups: unpack.group,
                compression: match unpack.old_compression {
                    true => rust_dos_installshield::Compression::Markers,
                    false => rust_dos_installshield::Compression::Chunks,
                },
            }))
        }
        Some(Command::Commit(commit)) => {
            let delta = commit.delta.unwrap_or_else(|| rust_dos::diskdelta::beside(&commit.image));
            match rust_dos::diskdelta::commit(&commit.image, &delta) {
                Ok(blocks) => {
                    println!("{}: {} blocks of changes written in from {}", commit.image.display(), blocks, delta.display());
                    std::process::exit(0)
                }
                Err(e) => {
                    eprintln!("{}", e);
                    std::process::exit(1)
                }
            }
        }
        Some(Command::Report(report)) => std::process::exit(main_report::report(&args, report)),
        Some(Command::MakeConfig(make)) => {
            std::process::exit(main_make_config::make_config(&args, make))
        }
        Some(Command::KnownGood(known)) => std::process::exit(known_good_command(known)),
        None => {}
    }
    if let Some(port) = args.relay {
        let bind = std::net::SocketAddr::from(([0, 0, 0, 0], port));
        let name = "rust-dos relay".to_string();
        return rust_dos::net::tunnel::relay::serve(bind, rust_dos::net::tunnel::relay::RelayConfig {
            name,
            password: args.relay_password,
            port,
        })
        .map(|()| ExitCode::SUCCESS);
    }
    // The overlays that state loads put in new folders of this run's go
    // when it ends (savestate/overlays.rs).
    let _fresh_overlays = FreshOverlays;
    // The process whose end ends rust-dos, watched from before the window
    // opens: one gone already ends it at once.
    let parent_watch = match args.exit_with_parent {
        None => None,
        Some(pid) => {
            let target = pid.map_or(parent_watch::Target::Parent, parent_watch::Target::Pid);
            match parent_watch::ParentWatch::start(target) {
                Ok(watch) => Some(watch),
                Err(parent_watch::StartError::Gone(pid)) => {
                    eprintln!(
                        "[EXIT] Process {} has ended already (--exit-with-parent): quitting",
                        pid
                    );
                    return Ok(ExitCode::from(parent_watch::EXIT_CODE));
                }
                Err(parent_watch::StartError::Failed(e)) => {
                    return Err(format!("--exit-with-parent: {}", e));
                }
            }
        }
    };
    #[cfg(windows)]
    leave_explorer_console();
    let config = load_config(&args)?;
    // Files or folders dropped onto the program's icon: a folder is C:,
    // the rest are dropped onto the window once the machine runs.
    let mut dropped_at_start = startup::take_dropped(&mut args, &config);
    let mut starter_wait_told = false;
    let mut settings = Settings::from_config(&config);
    apply_args(&mut settings, &args)?;
    // What the player lets Rust-DOS send by itself. A test's own almanac
    // is asked without a question that nobody would answer.
    let watched = main_almanac::watched(&args);
    let uses_own = config.source.is_some() && !config.foreign;
    let own_file = config::own_file(config::exe_dir().as_deref(), config::default_path())
        .filter(|_| !args.no_config);
    let asked = consent::asked_file();
    let mut consent = Consent::new(&mut settings, own_file, uses_own, asked, watched);
    if main_almanac::own_almanac() && !watched && !consent::shipped(&settings) {
        consent.allow_lookups();
    }
    // Drive C: is checked before the window opens: one that isn't there
    // stops the start, told in a message box too where there is no
    // console to read it in.
    let drive_c = match startup::drive_c(&args, &config) {
        Ok(drive_c) => drive_c,
        Err(e) => return Ok(startup::start_failed(&args, &e)),
    };
    sdl_audio::quiet_pipewire();
    // The machine-wide run lock, held until rust-dos ends; a run that
    // gives up waiting, or whose watched parent ends meanwhile, exits
    // before any window or device opens.
    let parent_gone = parent_watch.as_ref().map(parent_watch::ParentWatch::flag);
    let mut run_lock = match run_lock::take(&args, config.run_lock.as_ref(), parent_gone) {
        Ok(taken) => taken,
        Err(code) => return Ok(ExitCode::from(code as u8)),
    };
    // A game to launch: its profile, read now so its memory size is the
    // machine's.
    let (startup_game, memory, mut outside) = match game_to_launch(&args, &config, &settings) {
        Ok(found) => found,
        Err(e) => return Ok(startup::start_failed(&args, &e)),
    };
    // Ask rust-dos.com whether there is a newer version while the window
    // opens, if the player agreed to that; not in runs whose screens must
    // come out the same, and never in a copy that a game's installer keeps
    // at one version. The game's own profile can turn the check off too,
    // also that of a game that waits for its drives to be allowed.
    let turned_off = |(_, text, dir): &(games::GameEntry, String, PathBuf)| {
        let _off = rust_dos::hostfs::keep_off_shares(&[dir]);
        let own = config::parse(text, dir, None).version_check;
        own.is_some_and(|setting| !setting.is_on())
    };
    let waiting_game = outside
        .as_deref()
        .and_then(|id| crate::config_file::find_game(config.source.as_deref(), id).ok());
    let checks = !args.deterministic
        && args.debug_server.is_none()
        && !startup_game
            .as_ref()
            .or(waiting_game.as_ref())
            .is_some_and(turned_off);
    let mut update_check = (checks && consent.given(&settings, consent::Request::Versions))
        .then(rust_dos::version_check::Check::start);
    // Whether that is still to be asked.
    let mut ask_at_start = checks;

    let mut cursor_visible = true;
    let mut last_blink = std::time::Instant::now();
    let blink_interval = Duration::from_millis(500);

    // Initialize Recorder
    // TODO: Make configurable
    let mut recorder = ScreenRecorder::new(15);

    // SDL3 Setup
    // SDL is told what the headset's session needs of the window's OpenGL
    // context (GLX's under X11, or EGL's), and Xlib is made ready for the
    // headset's thread either way, for a headset turned on in the settings
    // later.
    // (A probe of the headset asks SDL for what a headset would.)
    let mut headset = settings.vr.clone();
    if args.vr_probe {
        headset.mode = rust_dos::vr::VrMode::Headset;
    }
    display::before_headset(&headset);
    // Before anything of OpenGL's is loaded (`soundwatch::Helper`).
    let sound_helper = if args.deterministic { None } else { Helper::start() };
    let sdl_context = sdl3::init().map_err(|e| e.to_string())?;
    let video_subsystem = sdl_context.video().map_err(|e| e.to_string())?;
    // Without a desktop session (started over SSH, say) SDL draws on the
    // display itself: a standalone headset's own, taken from its
    // compositor, which doesn't get it back when Rust-DOS quits.
    if headset.mode == rust_dos::vr::VrMode::Headset && video_subsystem.current_video_driver().eq_ignore_ascii_case("kmsdrm") {
        return Err("A VR headset needs a desktop session, and there is none here (no WAYLAND_DISPLAY or DISPLAY, \
                    as over SSH): SDL would take the display itself, a standalone headset's own away from its \
                    compositor. Start Rust-DOS in the desktop or as a Steam shortcut, or set WAYLAND_DISPLAY \
                    (desktop mode, often wayland-0) or DISPLAY (Steam's gaming mode, :0) to the session's."
            .into());
    }
    if args.vr_probe {
        display::vr_probe(&video_subsystem, &settings.vr);
        if !args.vr {
            return Ok(ExitCode::SUCCESS);
        }
    }
    let headless = args.hidden
        || video_subsystem
            .current_video_driver()
            .eq_ignore_ascii_case("dummy");
    // A crash from here on shows a dialog too, in a run a user watches.
    let driver = video_subsystem.current_video_driver();
    if crash_dialog::wanted(args.hidden, driver, args.debug_server.is_some()) {
        crash_dialog::enable();
    }
    let audio_output = sdl_audio::open_output(&sdl_context, &settings, headless);
    // Game controllers for the game port; the emulator does without them.
    let controller_subsystem = match sdl_context.gamepad() {
        Ok(subsystem) => Some(subsystem),
        Err(e) => {
            eprintln!("[INPUT] No game controllers: {}", e);
            None
        }
    };
    // The controllers plugged in, in the order they came.
    let mut controllers: Vec<sdl3::gamepad::Gamepad> = Vec::new();

    // The picture has the size the video mode gives it; the display scales
    // it to the window. The textures are for SDL's renderer, which draws
    // where there is no OpenGL 3.
    let textures = std::cell::OnceCell::new();
    let mut display = Display::open(
        &video_subsystem,
        WINDOW_TITLE,
        &settings,
        &textures,
        args.hidden,
    )?;
    // The picture on a screen in a 3D scene, in a headset or the window.
    let stage_notes = if settings.vr.mode == rust_dos::vr::VrMode::Off {
        Vec::new()
    } else {
        display.open_stage(&settings.vr)
    };
    // Typed text is only wanted in the settings window.
    let text_input = video_subsystem.text_input();
    text_input.stop(display.window());
    let host_clipboard = video_subsystem.clipboard();

    // Deterministic mode sets the clock before the machine's BIOS reads it.
    let mut det = args
        .deterministic
        .then(|| rust_dos::deterministic::Deterministic::new(args.start_time.unwrap_or_else(rust_dos::deterministic::default_start)));
    // A drive that can't be mounted (a C: that is no disk image, another
    // drive's damaged image) or a --log file that can't be made stops the
    // start as a missing C: does.
    let mut cpu = match create_cpu(&args, &config, &memory, &drive_c) {
        Ok(cpu) => cpu,
        Err(e) => return Ok(startup::start_failed(&args, &e)),
    };
    if let Some(helper) = &sound_helper {
        helper.serve(&mut cpu.bus.audio_feed.looks);
    }
    if let Some(path) = &args.trace_3d {
        rust_dos::win32::trace3d::start(&mut cpu, path)
            .map_err(|e| format!("The 3D trace can't be written to {}: {}", path.display(), e))?;
    }
    apply_keyboard_layout(&mut cpu, settings.keyboard_layout);
    for warning in rust_dos::hardware::configure(&mut cpu, &settings, sdl_keys::detect_layout()) {
        config_warning(&mut cpu, &warning);
    }
    sync_locks(&mut cpu, sdl_context.keyboard().mod_state());
    for warning in cpu.bus.start_lan() {
        config_warning(&mut cpu, &warning);
    }
    // How the sound's channels mix for the viewer in the 3D scene.
    let audio_mix = std::rc::Rc::new(std::cell::Cell::new(display::audio_mix::IDENTITY));
    // The 3D scene's own sounds, on a device of their own, where SDL has one.
    let room_audio = audio_output.subsystem();
    let mut room_sound = sdl_audio::RoomDevice::new();
    sdl_audio::attach(&mut cpu, audio_output, &settings, &audio_mix, &room_sound);
    // The sources' last seconds, which the settings window's Mixer page
    // plays over again while the program waits.
    cpu.bus.mixer.keep_history(true);
    cpu.bus.mixer.muted = args.mute;
    cpu.bus.log_string(&format!("[DISPLAY] {}", display.renderer()));
    if let Some(warning) = display.shader_warning() {
        config_warning(&mut cpu, warning);
    }
    for note in &stage_notes {
        eprintln!("{}", note);
        cpu.bus.log_string(note);
    }
    let mut machine = Hardware::of(&settings);
    let mut saved = Saved {
        file: config.source.clone(),
        launcher: None,
        own_title: None,
        title: None,
        known_good: None,
        autoexec: config.autoexec.clone(),
        foreign: config.kept_to.is_some(),
        settings: settings.clone(),
        drives: mounted_drives(&cpu),
        almanac: None,
        fetched_range: None,
    };
    saved.report_sources(&mut cpu, None);
    config_file::tell_left_out(&mut cpu, &config.left_out);
    if let Some(source) = config.source.as_ref().filter(|_| config.kept_to.is_some()) {
        config_file::tell_unused_library(&mut cpu, source);
    }
    if let Some(source) = &config.source {
        // A game started with --game has metadata of its own.
        let show = settings.known_good_notice && startup_game.is_none();
        let key = settings.hotkeys.table().key_text(rust_dos::hotkeys::Action::SettingsWindow);
        let meta = rust_dos::metadata::started(&mut cpu, source, show, key.as_deref());
        saved.show_metadata(meta, show);
        saved.own_title = saved.title.clone();
    }
    let mut shown_title = None;
    let mut dbg = start_debug_hub(&mut cpu, &args, &det, &settings)?;
    run_lock::record_server(&mut run_lock, dbg.server());
    let server = dbg.server().map(|(_, addr)| addr);
    run_lock::keep_machine_from_servers(&args, config.run_lock.as_ref(), server);
    dbg.display = display.renderer().to_string();
    dbg.display_gl = display.gl_context();
    // The keys a game's profile presses, as last stepped in deterministic
    // mode, which steps them in emulated time.
    let mut det_autoinput: Option<rust_dos::autoinput::Status> = None;
    let mut event_pump = sdl_context.event_pump().map_err(|e| e.to_string())?;
    // RetroAchievements: the session with the site, and when the game's
    // logic is checked next (emulated PIT ticks, every 1/60 s). Hardcore
    // mode needs the debug server off, which could change memory.
    let mut achievements = Achievements::new(Box::new(HttpTransport::start()), settings.achievements.clone());
    achievements.hardcore_allowed = args.debug_server.is_none();
    let mut next_check = 0u64;

    start_dos(&mut cpu, &config, &args, &startup_game, &mut update_check);

    // The decoded VGA picture stays separate from its overlays. Carry
    // the rows repainted here into composition, which restores those
    // rows and the old and new overlays from this cached picture.
    let mut cached_frame = video::Frame::new(video::SCREEN_WIDTH, video::SCREEN_HEIGHT);
    // What the picture shown last was composed from (see `still` below).
    let mut last_screen_key = None;
    // Whether the OpenGL renderer drew the 3dfx card's picture last frame.
    let mut voodoo_gl_shown = false;
    // Whether `cached_frame` is filled with one colour, under a
    // ToadForce's picture that the window shows from the OpenGL
    // renderer's copy.
    let mut toadforce_blank = false;
    // The cached render with the cursors on top, as the screen shows it.
    let mut screen = cached_frame.clone();
    let mut composition = video::compose::Composition::default();

    // Paces emulated time against the wall clock, one frame at a time.
    cpu.bus.set_cycles_per_ms(settings.cycles.initial_cycles());
    let mut pacer = timer::Pacer::for_settings(&settings, std::time::Instant::now());
    // What the host holds in the game that plays, kept for its next start.
    let mut game_speed = GameSpeed::new(Front::Program, rust_dos::config::user_dir().as_deref());
    if det.is_none() {
        pacer.show_each_frame();
    }
    // `--unpaced` (which needs `--deterministic`): a tick of emulated time
    // a host frame, as fast as the host goes.
    if args.unpaced {
        pacer.set_unpaced(std::time::Duration::from_millis(rust_dos::deterministic::TICK_MS));
        cpu.bus.mixer.unpaced = true;
    }

    // The settings window (Ctrl+F12, DOSCONFIG), and whether the machine
    // has been set aside for it: paused, its keys released.
    let mut ui = ConfigUi::new();
    let mut ui_shown = false;
    // Windows setups' installs are remembered, with their icons, in a run
    // that isn't deterministic (a recorded scene plays the same anywhere).
    cpu.bus.installed.remember = det.is_none();
    // Keys pressed on the machine and not released yet: their scan codes
    // and whether they have the E0 prefix.
    let mut held: HashMap<Scancode, (u8, bool)> = HashMap::new();
    // The keys the debug server's host keyboard holds (`/api/host/keys`).
    let mut host_keys_held: Vec<Scancode> = Vec::new();
    // What the hotkeys did, over the picture, and whether the machine is
    // paused (Alt+Pause).
    let mut osd = Osd::new();
    // The hint about paging that the messages were given (`Osd::remark`).
    let mut paging_hint: Option<rust_dos::win32::memory_hint::Hint> = None;
    let mut paused = false;
    // The list of the hotkeys (hotkey_help) over the paused machine while
    // it shows (`HelpPause`); the click that closed it, whose release the
    // machine doesn't see either; and whether the gamepad button that
    // closed it is still down, the pads staying at rest for the machine
    // and the on-screen keyboard until their buttons are all up.
    let mut hotkey_help: Option<HelpPause> = None;
    let mut help_click: Option<MouseButton> = None;
    let mut help_pad_wait = false;
    // Close the list, leaving the machine as it was before it opened.
    macro_rules! close_hotkey_help {
        () => {
            if let Some(help) = hotkey_help.take() {
                paused = help.was_paused;
            }
        };
    }
    // The game launched from its profile and not ended yet.
    let mut game: Option<ActiveGame> = None;
    // Games looked up in the almanac as they start (`almanac_auto_lookup`).
    let mut lookups = main_almanac::AutoApply::new();
    let mut look_up: Option<main_almanac::Launch> = None;
    let mut almanac_said: Option<config_ui::AlmanacAnswer> = None;
    // A game whose ways to start are to be offered (launch.rs).
    let mut choose: Option<String> = None;
    let mut disc_notices = rust_dos::disc_sets::Notices::default();
    // A game requested outside the settings window while DOS is busy.
    let mut confirm_launch: Option<String> = None;
    // The keys the game's profile presses as it starts, and whether they
    // turned on fast forward to get through a wait.
    let mut autoinput: Option<rust_dos::autoinput::AutoInput> = None;
    let mut autoinput_fast = false;
    // The game's gamepad mapping at work on the first pad, and its action
    // wheel while it is open, or the pad as a keyboard (`pad`).
    let mut padmap: Option<rust_dos::padmap::PadMapper> = None;
    // The pad as a keyboard, without and with the right stick as the mouse.
    let keyboard_pads = [false, true].map(rust_dos::padmap::PadMapping::keyboard);
    // The action wheel the debug client's pad has open in deterministic
    // mode, as its last input point left it.
    let mut remote_wheel: Option<rust_dos::padmap::WheelView> = None;
    // The mouse captured for a program (Ctrl+Alt, Ctrl+F10, or a click once
    // it has the mouse driver): SDL's relative mode, whose motion keeps
    // coming at the window's edges.
    let sdl_mouse = sdl_context.mouse();
    let mut mouse_captured = false;
    // Ctrl+Alt on their own capture the mouse and let it go, as in VMware.
    let mut ctrl_alt = rust_dos::mouse_capture::CtrlAlt::default();
    // With `mouse_autocapture`, the mouse captured as it moves over the
    // window and let go where the program's cursor leaves the screen.
    let mut auto_capture = rust_dos::mouse_capture::AutoCapture::default();
    let mut focused = true;
    let mut priority = rust_dos::priority::HostPriority::default();
    // The button whose click captured the mouse, whose release the program
    // doesn't see either.
    let mut capturing_click: Option<MouseButton> = None;
    // The right button held still opening the settings window
    // (`mouse_menu_hold`), for a TV or a remote without F12.
    let mut menu_hold = rust_dos::menu_hold::MenuHold::default();
    // The first gamepad's Select and Start held opening the settings
    // window (`pad_menu_hold`), and the pad moving through it.
    let mut pad_nav = rust_dos::config_ui::pad::PadNav::default();
    // The on-screen keyboard, which the first gamepad's Select and R held
    // open (`pad_keyboard_hold`), and whether a click on it holds a key.
    let mut osk = rust_dos::config_ui::osk::Osk::default();
    let mut osk_click = false;
    // A gamepad that the debug server plugs in and presses
    // (`/api/host/pad`), for checks with no pad at hand.
    let mut virtual_pad = input::VirtualPad::default();
    // The text selected with the right button while the mouse isn't
    // captured (Ctrl+Shift+C copies it), and the text being pasted
    // (Ctrl+Shift+V).
    let mut clipboard = Clipboard::new();
    // A screenshot to take of the next frame (Ctrl+F5), and the sound being
    // recorded (Ctrl+F6).
    let mut screenshot = false;
    let mut sound_recording: Option<WavWriter> = None;
    // The video being recorded (Ctrl+F7), and when it last got a frame:
    // while the machine stands still it goes on in the host's time.
    let mut video_recording: Option<VideoRecorder> = None;
    let mut video_frame_at = std::time::Instant::now();
    // The save states, in `states` beside the configuration file: the slot
    // Ctrl+F1 saves to and Ctrl+F2 loads (Ctrl+F3 picks another), and the
    // results of the threads writing them.
    let states_root = config_file::own_library(saved.file.as_deref())
        .map(|dir| dir.join("states"))
        .or_else(|| config::user_dir().map(|dir| dir.join("states")));
    let mut slot: u8 = 1;
    // The emulator's keys, as `[hotkeys]` binds them, and the settings
    // they were made from: the settings window may change them.
    let mut hotkeys = settings.hotkeys.table();
    let mut hotkeys_of = settings.hotkeys.clone();
    ui.set_hotkeys(hotkeys.clone());
    let mut state_loaded = false;
    // Rewind (held Alt+F11): the states of the last minutes, which a thread
    // packs, the time between them, when the next is due (emulated and
    // wall time), the rewinding going on or the pause after it
    // (`rewind_hold`), and the game and hardware the states are of.
    // `rewind_too_big` is the length of a state that didn't fit
    // `rewind_memory`, which stops the states until either changes.
    let rewinder = savestate::rewind::Rewinder::start(settings.rewind_memory << 20);
    let mut rewind_memory = settings.rewind_memory;
    let mut rewind_interval_ns = rewind_interval(&settings);
    let mut next_capture = (0u64, std::time::Instant::now());
    let mut rewinding = rust_dos::rewind_hold::RewindHold::new(rewind_interval_ns);
    let mut rewind_too_big: Option<usize> = None;
    let mut rewind_of: (Option<String>, Hardware, bool) = (None, machine.clone(), settings.rewind);
    let (state_done, state_results) = std::sync::mpsc::channel::<Result<String, String>>();
    // A slot's save or load from its hotkey, which waits for a frame that
    // says "please wait" to show (`SlotJob`), and whether the file of a
    // save is being written, which the message stays up for.
    let mut slot_job: Option<SlotJob> = None;
    let mut slot_writing = false;
    // Whether the settings window was open in the last frame.
    let mut window_was_open = false;
    macro_rules! capture_mouse {
        ($on:expr) => {{
            let on = $on;
            if on != mouse_captured {
                sdl_mouse.set_relative_mouse_mode(display.window(), on);
                mouse_captured = on;
            }
            auto_capture.captured &= on;
        }};
    }
    // What says the mouse was captured or let go, unless the settings
    // turn it off.
    macro_rules! capture_message {
        ($text:expr) => {
            if settings.mouse_capture_messages {
                osd.show($text);
            }
        };
    }
    // Let the mouse go with the host's pointer over the program's cursor,
    // put there while the pointer is still locked so that Wayland takes
    // it as where to leave it.
    macro_rules! release_mouse_at_cursor {
        () => {{
            let cursor = (cpu.bus.mouse.x, cpu.bus.mouse.y);
            display.warp_mouse(&sdl_mouse, video::overlay::mouse_to_frame(&cpu.bus, &cached_frame, cursor));
            capture_mouse!(false);
            auto_capture.released();
        }};
    }
    // Whether the program uses the mouse, so that a click captures it:
    // the INT 33h driver, the PS/2 mouse as Windows has it, a serial
    // mouse, or the built-in Windows' program steering with it.
    macro_rules! uses_mouse {
        () => {
            cpu.bus.mouse.installed
                || cpu.bus.mouse.ps2.enabled
                || cpu.bus.serial.mouse_in_use()
                || cpu.bus.mouse.moves_by_motion(cpu.bus.clock.now_ns())
        };
    }
    // Whether the program follows the mouse driver's cursor, which then
    // decides where the mouse leaves: not with the PS/2 or a serial mouse
    // read by the program itself.
    macro_rules! follows_cursor {
        () => {
            settings.mouse_autocapture
                && cpu.bus.mouse.in_use(cpu.bus.clock.now_ns())
                && !cpu.bus.mouse.ps2.enabled
                && !cpu.bus.serial.mouse_in_use()
        };
    }

    // The settings the window, the sound and the headset were opened with,
    // which a game's profile can't change (`hardware::restart_settings`).
    let started = settings.clone();
    // Whether there is a gamepad, as each frame finds it, and until the
    // first one, SDL: a game named on the command line starts before it.
    let mut pad_connected = controller_subsystem
        .as_ref()
        .is_some_and(|pads| pads.has_gamepad());
    // What the settings window changes: the machine, the display and the
    // speed, and what saving writes.
    macro_rules! host {
        () => {
            MainHost {
                cpu: &mut cpu,
                display: &mut display,
                pacer: &mut pacer,
                settings: &mut settings,
                machine: &mut machine,
                saved: &mut saved,
                game: &mut game,
                choose: &mut choose,
                confirm_launch: &mut confirm_launch,
                outside: &mut outside,
                look_up: &mut look_up,
                almanac_said: &mut almanac_said,
                consent: &mut consent,
                autoinput: &mut autoinput,
                autoinput_fast: &mut autoinput_fast,
                padmap: &mut padmap,
                pad_connected,
                states: &states_root,
                picture: &cached_frame,
                state_done: &state_done,
                slot: &mut slot,
                state_loaded: &mut state_loaded,
                achievements: &mut achievements,
                deterministic: det.as_ref().map(|mode| mode.start),
                args: &args,
                clipboard: &host_clipboard,
                started: &started,
                disc_notices: &mut disc_notices,
            }
        };
    }
    macro_rules! toggle_ui {
        () => {
            if ui.is_open() {
                ui.close();
            } else {
                // While a game plays, F2 saves to its profile.
                let file = match &game {
                    Some(game) => games_dir(saved.file.as_deref()).map(|dir| dir.join(format!("{}.conf", game.id))),
                    None => saved.file.clone(),
                };
                let current = settings.clone();
                ui.open(&current, file, &host!());
                // The Start Menu is read when the Games page shows.
                ui.read_installed(&mut host!());
            }
        };
    }
    // Ctrl+F4: the next disk in the drives mounted from lists of images, as
    // in DOSBox, or have the player pick one (`Bus::next_disc`).
    macro_rules! next_disc {
        () => {
            let (messages, choose) = host!().next_disc();
            if let Some(drive) = choose {
                if !ui.is_open() {
                    toggle_ui!();
                }
                if !ui.show_insert_disc(drive, &host!()) {
                    ui.close();
                }
            } else if ui.is_open() {
                ui.drives_changed(&host!(), &messages.join("; "));
            } else {
                osd.show(messages.join("; "));
            }
        };
    }
    // Where a key of the on-screen keyboard goes: the settings window
    // while it is open, else the machine unless it is paused (a click on
    // a key ends the pause after rewinding first, as other clicks do).
    macro_rules! osk_target {
        () => {
            if ui.is_open() {
                rust_dos::config_ui::osk::Target::Ui
            } else if paused || dbg.paused || rewinding.paused() {
                rust_dos::config_ui::osk::Target::None
            } else {
                rust_dos::config_ui::osk::Target::Machine
            }
        };
    }
    // What the on-screen keyboard asks for: its keys go to the machine as
    // the window's keys do (recorded, and in deterministic mode at the
    // next input point), or to the settings window.
    macro_rules! osk_out {
        ($outs:expr) => {
            for out in $outs {
                match out {
                    rust_dos::config_ui::osk::Out::Key { scan, extended, down } => {
                        // The player takes over from the game's keys.
                        if down && let Some(mut input) = autoinput.take() {
                            input.stop(&mut cpu);
                        }
                        let key = debug::WindowInput::Key { scan, extended, down };
                        dbg.window_input(&mut cpu, key);
                        dbg.host_input(&cpu);
                    }
                    // The pad plays the keyboard: its keys are the pad's
                    // (`ConfigUi::pad_key`).
                    rust_dos::config_ui::osk::Out::Ui(key) => ui.pad_key(key, &mut host!()),
                }
            }
        };
    }
    // A file or folder dropped onto the window, or onto the program's icon.
    // The message is logged, and shown after those of the drops before it,
    // as several dropped at once would otherwise each replace the last.
    macro_rules! drop_path {
        ($path:expr) => {
            let message = host!().dropped($path);
            cpu.bus.log_string(&format!("[DROP] {}", message));
            if let Some(id) = confirm_launch.take() {
                if !ui.is_open() {
                    toggle_ui!();
                }
                ui.confirm_game_launch(&id);
            }
            if ui.is_open() {
                ui.drives_changed(&host!(), &message);
            }
            osd.show_next(message);
        };
    }
    if let Some((entry, text, dir)) = &startup_game {
        // One with launch configurations offers them first.
        if games::launch_choices(dir, text).is_some() {
            choose = Some(entry.id.clone());
        } else {
            match host!().look_up_and_start(&entry.id, text, dir) {
                Ok(message) => osd.show(message),
                // On the screen too, as a launch from the Games page has
                // it: started without a console, the player would see
                // only that the game has ended (a drive of its profile
                // that can't be mounted, say).
                Err(e) => {
                    config_warning(&mut cpu, &e);
                    osd.show(e);
                }
            }
        }
    }

    // What the settings window's Stats page shows, and the last frame's
    // start and times for it.
    let mut stats = rust_dos::stats::Stats::new();
    let mut last_frame: Option<(std::time::Instant, rust_dos::stats::FrameTimes)> = None;

    // What the VR headset's controllers did last: where the laser met the
    // screen, the mouse's buttons it held, and its menu button's presses.
    let mut vr_pointer: Option<(i32, i32)> = None;
    let mut vr_buttons = [false; 2];
    // The keys of the keyboard in the scene the machine has down.
    let mut vr_keys_held: std::collections::HashSet<(u8, bool)> = Default::default();
    let mut vr_menu = 0u32;
    let mut vfx1_host = rust_dos::vfx1::host::Host::default();
    // Until when the scene's PC shows its hard disk and floppy lights.
    let mut hdd_light = std::time::Instant::now();
    let mut floppy_light = std::time::Instant::now();
    // The running game's manuals, for the booklet in the 3D scene, and the
    // game they are of.
    let mut vr_manuals: (Option<String>, Vec<PathBuf>) = (None, Vec::new());
    // The mouse held in SDL's relative mode while Ctrl+Shift fly the 3D
    // scene's camera, and the start of the last frame's flight.
    let mut steering_mouse = false;
    // The host's pointer hidden over the window while the built-in
    // Windows draws its own cursor in the picture.
    let mut pointer_hidden = false;
    // A click the 3D scene took, whose release the machine doesn't see.
    let mut swallowed_click = false;
    // The right button went down in the pause after rewinding, with
    // `mouse_menu_hold`: its release ends the pause.
    let mut right_in_rewind_pause = false;
    let mut last_steer = std::time::Instant::now();
    // Ctrl+Shift held over the 3D scene: the mouse and Q, E and Home fly
    // its camera, and the machine doesn't see them.
    macro_rules! steering {
        () => {
            display.every_frame() && {
                let keys = sdl_context.keyboard().mod_state();
                keys.intersects(Mod::LCTRLMOD | Mod::RCTRLMOD) && keys.intersects(Mod::LSHIFTMOD | Mod::RSHIFTMOD)
            }
        };
    }
    // The pause after rewinding ends: the machine goes on from the state
    // shown, holding the keys and buttons the host holds then
    // (`match_host_input`), as the state holds those held when it was
    // saved, which the player may have let go since.
    macro_rules! resume_rewind {
        () => {
            if rewinding.resume() {
                match_host_input(&mut cpu, &mut held, &mut dbg, &mut padmap, &mut osk);
                pacer.rebase(&mut cpu.bus, std::time::Instant::now());
                osd.clear_lasting();
                next_capture = (cpu.bus.clock.now_ns() + rewind_interval_ns, std::time::Instant::now());
            }
        };
    }
    // Rewind's key let go, or the window lost the keyboard while it was
    // held: the machine stays paused on the state reached, which the debug
    // server's journal and the achievements take now. In a LAN room it
    // goes on at once, as the others' games would wait for it, or drop it.
    macro_rules! pause_rewind {
        () => {
            if rewinding.release() {
                dbg.state_loaded_elsewhere(&cpu, "rewind");
                achievements.reset();
                if cpu.bus.net.status().joined().is_some() {
                    resume_rewind!();
                }
            }
        };
    }
    // In the pause after rewinding, a step back or forward a state (Left
    // and Right, the d-pad, the left stick), which the debug server's
    // journal and the achievements take as rewinding's end does. A step
    // that finds no state that way leaves the machine as it is, and the
    // message says so (`rewind_hold`).
    macro_rules! rewind_step {
        ($way:expr) => {{
            let way = $way;
            // Hardcore mode can start while the pause is open, once the
            // achievements' site has answered: no more steps then.
            if achievements.hardcore_active() {
                osd.show("Hardcore mode: no rewind while RetroAchievements plays");
            } else {
                let step = match way {
                    rust_dos::rewind_hold::Way::Back => rewinder.step_back(),
                    rust_dos::rewind_hold::Way::Forward => rewinder.step_forward(),
                };
                match step {
                    Some((at, state)) => match savestate::machine::load(&mut cpu, &state) {
                        Ok(()) => {
                            if let Some(mode) = &mut det {
                                mode.resync(&cpu);
                            }
                            rewinding.stepped_once(way, Some(at));
                            dbg.state_loaded_elsewhere(&cpu, "rewind");
                            achievements.reset();
                        }
                        Err(e) => osd.show(format!("Rewind: {}", e)),
                    },
                    None => rewinding.stepped_once(way, None),
                }
            }
        }};
    }
    for note in stage_notes.iter().filter(|n| n.contains("No headset") || n.contains("can't")) {
        osd.show(note.trim_start_matches("[VR] ").to_string());
    }

    // Why the loop ended, for the debug server's journal, and the speed
    // the journal told last.
    let mut shutdown = debug::ShutdownReason::Window;
    let mut told_cycles = settings.cycles;

    // The monitor's power effects: it comes on now, and again at each
    // reset, and syncs anew at each change of frequency.
    let mut power = video::power::PowerFx::default();
    let mut seen_power = (cpu.bus.power_ons, cpu.bus.vga.resyncs);
    cpu.bus.monitor_noise.enabled = settings.monitor_effects.sound();
    power_on(&mut power, &mut cpu.bus, settings.monitor_effects);

    lookups.arm(&mut host!());

    // Main Loop
    'running: loop {
        // The game in the window's title.
        if saved.title != shown_title {
            shown_title = saved.title.clone();
            display.set_title(&match &shown_title {
                Some(title) => format!("{title} - {WINDOW_TITLE}"),
                None => WINDOW_TITLE.to_string(),
            });
        }
        // The badge fades by the host's clock, and a 3dfx card draws in
        // software under it: a deterministic run goes without it.
        if let Some(notice) = saved.known_good.take() {
            osd.set_badge(notice.filter(|_| det.is_none()));
        }
        // What the VR headset's thread has to say.
        for note in display.poll_headset() {
            cpu.bus.log_string(&format!("[VR] {}", note));
            osd.show(note);
        }
        // And the machine.
        for (title, detail) in
            rust_dos::sound::take_notices(&mut cpu, &mut machine.sound, &settings.sound)
        {
            osd.notify(title, detail, true);
        }
        // While a program's message box says it lacks memory, and for a
        // while when it uses more than there is. The settings window,
        // which the hint sends the player to, hides it: in a picture 640
        // pixels wide the hint would cover the window's title and tabs.
        let hint_text = |hint: rust_dos::win32::memory_hint::Hint| {
            let open = hotkeys
                .key_text(Action::SettingsWindow)
                .unwrap_or_else(|| "DOSCONFIG at the DOS prompt".to_string());
            let how = format!("Settings: {open}. Save with F2, then restart Rust-DOS");
            format!("{}\n{}\n{how}", hint.problem(), hint.answer())
        };
        let lacks = rust_dos::win32::memory_hint::shown(&cpu).filter(|_| !ui.is_open());
        // Or while its error box is open after it couldn't write a file.
        let file = rust_dos::file_trouble::shown(&cpu).filter(|_| !ui.is_open());
        let file = file.map(str::to_string);
        // The built-in desktop has no Start menu. Offer a way back when
        // a windowless helper waits after its launcher has ended. Give
        // the user's hotkeys first choice of the keys.
        let mut stop_child = None;
        osd.set_hint(lacks.map(hint_text).or(file).or_else(|| {
            if ui.is_open()
                || paused
                || hotkey_help.is_some()
                || rewinding.holding()
                || rewinding.paused()
            {
                return None;
            }
            let (pid, name) = rust_dos::win32::waiting_child(&cpu)?;
            let key = ["Backspace", "Delete"]
                .into_iter()
                .filter_map(rust_dos::hotkeys::Key::named)
                .find(|&k| hotkeys.action(true, false, true, k).is_none())?;
            stop_child = Some((pid, key));
            Some(format!(
                "{name} is still waiting.\nCtrl+Shift+{} ends it and returns to DOS.",
                key.name()
            ))
        }));
        osd.hold_remark(ui.is_open());
        if let Some(hint) = rust_dos::win32::memory_hint::take_paging(&mut cpu) {
            osd.remark(hint_text(hint));
            paging_hint = Some(hint);
        }
        // Another game may have more memory than the hint says.
        if paging_hint
            .take_if(|hint| !rust_dos::win32::memory_hint::paging_holds(&cpu, hint))
            .is_some()
        {
            osd.clear_remark();
        }
        profile::set_host(Zone::Events);
        let frame_start = std::time::Instant::now();
        if let Some((start, times)) = last_frame {
            stats.record(&cpu.bus, rust_dos::stats::FrameTimes { wall: frame_start - start, ..times });
            dbg.set_frame_stats(stats.latest());
            let emulated_ns = cpu.bus.clock.now_ns();
            cpu.bus.host_frames.frame(frame_start - start, emulated_ns);
        }
        let speed = stats.latest().emulated_speed;
        let cycles_per_ms = cpu.bus.clock.cycles_per_ms();
        cpu.bus.host_frames.note_speed(speed, cycles_per_ms);
        // Whether the window's keyboard or mouse reached the machine this
        // frame, which the debug server's journal tells while it holds it.
        let mouse_before = (cpu.bus.mouse.x, cpu.bus.mouse.y, cpu.bus.mouse.buttons);
        let mut host_keys = false;
        // The settings window may have picked another profile.
        if settings.hotkeys != hotkeys_of {
            hotkeys = settings.hotkeys.table();
            hotkeys_of = settings.hotkeys.clone();
            ui.set_hotkeys(hotkeys.clone());
        }
        // A program that steers with the mouse again gets it captured again
        // as it moves. This looks before the events, so that a release
        // among them (Ctrl+Alt) sees what the machine's last run left.
        // After them, it would see the run before that, and a release in
        // the first frame of the program steering again would be armed
        // again as the frame ends.
        auto_capture.steering(cpu.bus.mouse.moves_by_motion(cpu.bus.clock.now_ns()));
        // The debug server's host keyboard (`/api/host/keys`): its key
        // events come before the host's, as if typed on its keyboard.
        let mut host_key_events = Vec::new();
        while let Some(request) = dbg.next_host_keys_request() {
            let result = input::host_key_events(&request.held, &mut host_keys_held, display.window().id());
            dbg.host_keys_done(request, result.map(|events| host_key_events.extend(events)));
        }
        for mut event in host_key_events.into_iter().chain(event_pump.poll_iter()) {
            // The sdl3 crate's Keycode is an enum of SDL's named keys, and
            // a key whose character has no name there (ü, ß, ù, ², a dead
            // key) comes with none. The key still goes to the machine by
            // its scan code, as with any other: it is an unknown keycode.
            if let Event::KeyDown { keycode: keycode @ None, .. }
            | Event::KeyUp { keycode: keycode @ None, .. } = &mut event
            {
                *keycode = Some(Keycode::Unknown);
            }
            // The right button held still for the settings window; its
            // release is swallowed once the window opened.
            match &event {
                Event::KeyDown { repeat: false, .. } | Event::GamepadButtonDown { .. } => {
                    osd.key_pressed();
                }
                Event::MouseButtonDown { mouse_btn: MouseButton::Right, .. }
                    if settings.mouse_menu_hold && !ui.is_open() && !paused && !steering!() =>
                {
                    menu_hold.press(std::time::Instant::now());
                }
                Event::MouseMotion { x, y, xrel, yrel, .. } => {
                    menu_hold.motion(*xrel, *yrel);
                    // A key of the scene's keyboard under the mouse shows
                    // lit, as a click would press it.
                    if !mouse_captured && !ui.is_open() && display.every_frame() {
                        display.hover_scene(*x, *y);
                    }
                }
                Event::MouseButtonUp { mouse_btn: MouseButton::Right, .. } if menu_hold.release() => continue,
                _ => {}
            }
            match event {
                Event::Quit { .. } => break 'running,
                // SDL3 quits only once every window is closed, and the 3D
                // scene's headset may have one of its own, never shown.
                Event::Window { win_event: WindowEvent::CloseRequested, window_id, .. }
                    if window_id == display.window().id() =>
                {
                    break 'running
                }
                // A click closes the list of the hotkeys; neither it nor
                // its release reaches the machine.
                Event::MouseButtonDown { mouse_btn, .. } if hotkey_help.is_some() => {
                    close_hotkey_help!();
                    help_click = Some(mouse_btn);
                }
                Event::MouseButtonUp { mouse_btn, .. } if help_click == Some(mouse_btn) => help_click = None,
                // Esc or a click starts the game without the almanac's
                // answer.
                Event::MouseButtonDown { mouse_btn, .. }
                    if !ui.is_open() && rust_dos::almanac::skip(&mut cpu) =>
                {
                    help_click = Some(mouse_btn);
                }
                Event::KeyDown { keycode: Some(Keycode::Escape), .. }
                    if !ui.is_open() && rust_dos::almanac::skip(&mut cpu) => {}
                // Ctrl+Shift and the mouse fly the 3D scene's camera: look
                // around, drag (left button) to slide, right button or the
                // wheel to move ahead and back; Home goes back to the start.
                Event::MouseMotion { xrel, yrel, mousestate, .. } if steering!() => {
                    if mousestate.left() {
                        display.camera_pan(xrel, yrel);
                    } else if mousestate.right() {
                        display.camera_dolly(-yrel);
                    } else {
                        display.camera_look(xrel, yrel);
                    }
                }
                Event::MouseButtonDown { .. } | Event::MouseButtonUp { .. } if steering!() => {}
                Event::MouseWheel { y, direction, .. } if steering!() => {
                    let dy = if matches!(direction, MouseWheelDirection::Flipped) { -y } else { y };
                    display.camera_dolly(dy * 20.0);
                }
                // (Q and E fly it, and recenter_view, Ctrl+Shift+Home by
                // default, takes it back: see the keys below.)
                Event::KeyDown { keycode: Some(Keycode::Q | Keycode::E), keymod, .. }
                    if display.every_frame()
                        && keymod.intersects(Mod::LCTRLMOD | Mod::RCTRLMOD)
                        && keymod.intersects(Mod::LSHIFTMOD | Mod::RSHIFTMOD) => {}
                // Losing the keyboard lets go of what it held.
                // Coming back, the host's keyboard may have another
                // layout and other locks.
                Event::Window { win_event: WindowEvent::FocusGained, .. } => {
                    sync_locks(&mut cpu, sdl_context.keyboard().mod_state());
                    apply_keyboard_layout(&mut cpu, settings.keyboard_layout);
                    focused = true;
                    auto_capture.armed = true;
                }
                // The pointer left the window: coming back, it captures
                // the mouse again.
                Event::Window { win_event: WindowEvent::MouseLeave, .. } if !mouse_captured => {
                    auto_capture.armed = true
                }
                // Uncovered, resized or moved to another display: the
                // picture is drawn again.
                Event::Window {
                    win_event:
                        WindowEvent::Exposed
                        | WindowEvent::Shown
                        | WindowEvent::Restored
                        | WindowEvent::Maximized
                        | WindowEvent::Resized(..)
                        | WindowEvent::PixelSizeChanged(..)
                        | WindowEvent::DisplayChanged(..),
                    ..
                } => display.redraw(),
                Event::Window { win_event: WindowEvent::FocusLost, .. } => {
                    release_input(&mut cpu, &mut held, &mut dbg, &mut padmap, &mut osk);
                    ctrl_alt.reset();
                    focused = false;
                    // The debug server's host keys went up with the rest.
                    host_keys_held.clear();
                    // A release that won't come here.
                    help_click = None;
                    capture_mouse!(false);
                    if pacer.fast_forward() {
                        pacer.set_fast_forward(false, &cpu.bus.clock, std::time::Instant::now());
                        cpu.bus.mixer.fast_forward = false;
                        osd.clear_lasting();
                    }
                    // Rewinding pauses where it got to, as when its key
                    // comes up, whose key-up the window may not get.
                    pause_rewind!();
                }
                Event::KeyDown {
                    keycode: Some(keycode),
                    scancode,
                    keymod,
                    repeat,
                    ..
                } => {
                    // The emulator's keys (`[hotkeys]`), with the modifiers
                    // they were bound with: a key bound with Ctrl alone
                    // isn't one with Ctrl+Alt, which AltGr can arrive as.
                    let ctrl = keymod.intersects(Mod::LCTRLMOD | Mod::RCTRLMOD);
                    let alt = keymod.intersects(Mod::LALTMOD | Mod::RALTMOD);
                    let shift = keymod.intersects(Mod::LSHIFTMOD | Mod::RSHIFTMOD);
                    // A rebind on the Hotkeys page takes the next key with
                    // its modifiers before the hotkeys do, so a hotkey's
                    // key can be bound to another action. Modifiers alone
                    // name no key and wait for one.
                    if ui.capturing_hotkey() {
                        if !repeat && let Some(key) = sdl_keys::hotkey(keycode, scancode) {
                            let combo = rust_dos::hotkeys::Combo { ctrl, alt, shift, key };
                            ui.hotkey_pressed(combo, &mut host!());
                        }
                        continue;
                    }
                    // The gamepad mapping's editor takes the PC's keys a
                    // button presses as they are pressed, Enter and Esc
                    // ending it.
                    if ui.capturing_pad_keys() {
                        if !repeat
                            && let Some((scan, extended)) = scancode.and_then(sdl_keys::pc_scan)
                        {
                            ui.pad_key_pressed(scan, extended);
                        }
                        continue;
                    }
                    // The list of the hotkeys takes every key: one that
                    // isn't a modifier alone closes it (its own key too),
                    // and none reaches the machine or does its action.
                    if hotkey_help.is_some() {
                        if !repeat {
                            ctrl_alt.key_down(chord_key(scancode));
                        }
                        if HelpPause::key_closes(sdl_keys::is_modifier(keycode), repeat) {
                            close_hotkey_help!();
                            // Caps or Num Lock changed the host's lock and
                            // not the machine's, as in the settings window.
                            if matches!(
                                scancode,
                                Some(Scancode::CapsLock | Scancode::NumLockClear)
                            ) {
                                sync_locks(&mut cpu, sdl_context.keyboard().mod_state());
                            }
                        }
                        continue;
                    }
                    // With the settings window open, a key without Ctrl or
                    // Alt is the window's when its action does nothing
                    // there, or when the window has a use for the key (its
                    // F1 help, F2 save, F10 in the BIOS setup), unless the
                    // key is the one that closes the window.
                    let window_key = || ui_key(keycode, keymod).is_some();
                    let action = sdl_keys::hotkey(keycode, scancode)
                        .and_then(|key| hotkeys.action(ctrl, alt, shift, key))
                        .filter(|&action| {
                            !ui.is_open()
                                || ctrl
                                || alt
                                || action == Action::SettingsWindow
                                || (action.in_settings_window() && !window_key())
                        });
                    if !repeat {
                        ctrl_alt.key_down(chord_key(scancode));
                        display.vr_key_pressed();
                    }
                    if let Some((pid, key)) = stop_child
                        && ctrl
                        && shift
                        && !alt
                        && !repeat
                        && action.is_none()
                        && !ui.is_open()
                        && !paused
                        && !rewinding.holding()
                        && !rewinding.paused()
                        && sdl_keys::hotkey(keycode, scancode) == Some(key)
                    {
                        rust_dos::win32::stop_waiting_child(&mut cpu, pid);
                        continue;
                    }
                    // In the 3D scene, recenter_view takes the camera back
                    // to the start, and centers a headset's view.
                    if action == Some(Action::RecenterView) && display.every_frame() {
                        if !repeat {
                            display.recenter();
                            osd.show(if display.has_headset() { "View centered" } else { "Camera back at the start" });
                        }
                        continue;
                    }
                    // Degauss the monitor.
                    if action == Some(Action::Degauss) {
                        if !repeat {
                            power.trigger(video::power::Effect::Degauss, std::time::Instant::now());
                            cpu.bus.audio_catch_up();
                            cpu.bus.monitor_noise.play(rust_dos::monitor_noise::Sound::Degauss, 0);
                        }
                        continue;
                    }
                    // Show and hide the sound visualizer.
                    if action == Some(Action::SoundVisualizer) {
                        if !repeat {
                            let message = ui.sound_viz_key(&mut cpu.bus);
                            osd.show(message);
                        }
                        continue;
                    }
                    // Show and hide the performance overlay.
                    if action == Some(Action::PerformanceOverlay) {
                        if !repeat && let Some(message) = ui.overlay_key() {
                            osd.show(message);
                        }
                        continue;
                    }
                    // Show and hide the sound overlay.
                    if action == Some(Action::SoundOverlay) {
                        if !repeat && let Some(message) = ui.sound_overlay_key() {
                            osd.show(message);
                        }
                        continue;
                    }
                    // Open and close the settings window.
                    if action == Some(Action::SettingsWindow) {
                        if !repeat {
                            toggle_ui!();
                        }
                        continue;
                    }
                    // Show the running game's manuals over the picture,
                    // and hide them again.
                    if action == Some(Action::Manuals) {
                        if !repeat {
                            if ui.is_open() {
                                ui.close();
                            } else {
                                toggle_ui!();
                                if let Err(e) = ui.show_manuals(&host!()) {
                                    ui.close();
                                    osd.show(e);
                                }
                            }
                        }
                        continue;
                    }
                    // Copy the selected text, or the whole text screen, to
                    // the host's clipboard, and type the clipboard's text
                    // on the machine (or into the settings window's field).
                    if action == Some(Action::CopyText) {
                        if !repeat && !ui.is_open() {
                            let selected = clipboard.text(&cpu.bus);
                            clipboard.clear();
                            osd.show(match selected {
                                Some(text) => match host_clipboard.set_clipboard_text(&text) {
                                    Ok(()) => format!("Copied {} lines to the clipboard", text.lines().count().max(1)),
                                    Err(e) => format!("The text can't be copied: {}", e),
                                },
                                None => "Nothing to copy: the screen shows graphics".to_string(),
                            });
                        }
                        continue;
                    }
                    if action == Some(Action::PasteText) {
                        if !repeat {
                            match host_clipboard.clipboard_text() {
                                Ok(text) if text.is_empty() => osd.show("The clipboard has no text"),
                                Ok(text) if ui.is_open() => ui.text(&text.replace(['\r', '\n'], " "), &mut host!()),
                                Ok(text) => {
                                    let (typed, skipped) = clipboard.paste(&cpu.bus, &text);
                                    osd.show(if skipped > 0 {
                                        format!("Pasting {} characters ({} no key types)", typed, skipped)
                                    } else {
                                        format!("Pasting {} characters (a key stops it)", typed)
                                    });
                                }
                                Err(e) => osd.show(format!("The clipboard can't be read: {}", e)),
                            }
                        }
                        continue;
                    }
                    // Save the machine to the current slot, load it, and
                    // pick the next and the previous slot.
                    if let Some(
                        state @ (Action::SaveState
                        | Action::LoadState
                        | Action::NextSlot
                        | Action::PreviousSlot),
                    ) = action
                    {
                        if repeat || ui.is_open() {
                            continue;
                        }
                        let current = slot;
                        if matches!(state, Action::SaveState | Action::LoadState) {
                            // One at a time: a press while another waits
                            // for its frame, or while a save's file is
                            // being written, is ignored.
                            if slot_job.is_some() || slot_writing {
                                continue;
                            }
                            let load = state == Action::LoadState;
                            if load {
                                // The hotkey's modifiers are the emulator's:
                                // the loaded machine doesn't get them
                                // pressed again.
                                release_hotkey_mods(&mut cpu, &mut held, &mut dbg, (ctrl, alt, shift));
                            }
                            // Said over the picture first, in a frame of its
                            // own, as a large state takes a while.
                            let text = if load { "Loading, please wait" } else { "Saving, please wait" };
                            osd.set_busy(Some(text.to_string()));
                            slot_job = Some(SlotJob { load, slot: current, shown: false });
                        } else {
                            let back = state == Action::PreviousSlot;
                            slot = if back { (slot + slots::SLOTS - 2) % slots::SLOTS + 1 } else { slot % slots::SLOTS + 1 };
                            let header = host!().slot_dir().ok().and_then(|dir| slots::read_file_header(&slots::slot_path(&dir, slot)));
                            osd.show(match header {
                                Some(header) => format!("Slot {}: {}", slot, describe_state(&header)),
                                None => format!("Slot {}: empty", slot),
                            });
                        }
                        continue;
                    }
                    // Open the settings window on the save states.
                    if action == Some(Action::SaveStatesPage) {
                        if !repeat {
                            if !ui.is_open() {
                                toggle_ui!();
                            }
                            ui.show_states(&host!());
                        }
                        continue;
                    }
                    if action == Some(Action::SwapDisk) {
                        if !repeat {
                            next_disc!();
                        }
                        continue;
                    }
                    // Pause the machine and resume it, as Alt+Pause does
                    // in DOSBox.
                    if action == Some(Action::Pause) {
                        if !repeat {
                            paused = !paused;
                            if paused {
                                release_input(&mut cpu, &mut held, &mut dbg, &mut padmap, &mut osk);
                                capture_mouse!(false);
                                let key = hotkeys.key_text(Action::Pause).unwrap_or_default();
                                osd.show_lasting(format!("Paused ({} resumes)", key));
                            } else {
                                osd.clear_lasting();
                            }
                        }
                        continue;
                    }
                    // Show the list of the hotkeys over the machine, paused
                    // as Alt+Pause pauses it, until a key, a click or a
                    // gamepad button closes it (above).
                    if action == Some(Action::HotkeyHelp) {
                        if !repeat && !ui.is_open() && !rewinding.holding() {
                            hotkey_help = Some(HelpPause::open(paused));
                            // In the pause after rewinding, `held` has keys
                            // the machine never got, and the pause's end
                            // matches it to the host's (`resume_rewind`),
                            // which closing the list goes back to.
                            if !paused && !rewinding.paused() {
                                release_input(&mut cpu, &mut held, &mut dbg, &mut padmap, &mut osk);
                            }
                            paused = true;
                        }
                        continue;
                    }
                    // Slow the CPU down by a tenth and speed it up, but for
                    // in the settings window, which has the speed on its
                    // Emulator page.
                    if matches!(action, Some(Action::Slower | Action::Faster)) && !ui.is_open() {
                        let faster = action == Some(Action::Faster);
                        let mut new = settings.clone();
                        new.cycles = settings.cycles.stepped(cpu.bus.clock.cycles_per_ms(), faster);
                        let _ = host!().apply(&new);
                        osd.show(speed_message(new.cycles));
                        continue;
                    }
                    // Holding rewind's key goes back in time, slowly at
                    // first and faster as it is held (`rewind_hold`), and
                    // letting it go pauses the machine there. Held again
                    // in that pause, it goes on back.
                    if action == Some(Action::Rewind) {
                        if !repeat && !paused && !ui.is_open() && !rewinding.holding() {
                            if achievements.hardcore_active() {
                                osd.show("Hardcore mode: no rewind while RetroAchievements plays");
                            } else if settings.rewind && let Some(len) = rewind_too_big {
                                osd.show(rewind_too_big_message(len, settings.rewind_memory));
                            } else if settings.rewind {
                                // The keys held stay in `held`: the pause's
                                // end gives the machine those the host
                                // holds then (`match_host_input`), but for
                                // the hotkey's own modifiers.
                                // In the pause, the machine didn't get them.
                                if rewinding.paused() {
                                    forget_hotkey_mods(&mut held, (ctrl, alt, shift));
                                } else {
                                    release_hotkey_mods(&mut cpu, &mut held, &mut dbg, (ctrl, alt, shift));
                                }
                                let now = cpu.bus.clock.now_ns();
                                let press = rewinding.press(now, std::time::Instant::now());
                                if press == rust_dos::rewind_hold::Press::Started {
                                    rewinder.push(now, savestate::machine::save_into(&cpu, rewinder.buffer()));
                                }
                            } else {
                                osd.show("Rewind is off: the settings window's Emulator page turns it on");
                            }
                        }
                        continue;
                    }
                    // Holding fast_forward's key runs the machine fast, as
                    // Alt+F12 does in DOSBox Staging, until the key comes
                    // up.
                    if action == Some(Action::FastForward) {
                        if !repeat && !paused && !rewinding.paused() {
                            pacer.set_fast_forward(true, &cpu.bus.clock, std::time::Instant::now());
                            cpu.bus.mixer.fast_forward = true;
                            osd.show_lasting("Fast forward");
                        }
                        continue;
                    }
                    // Capture the mouse and let it go, as Ctrl+F10 does in
                    // DOSBox.
                    if action == Some(Action::MouseCapture) {
                        if !repeat && !ui.is_open() && !paused {
                            capture_mouse!(!mouse_captured);
                            if !mouse_captured {
                                auto_capture.released();
                            }
                            capture_message!(if mouse_captured { CAPTURED } else { "Mouse released" });
                        }
                        continue;
                    }
                    // Switch between the window and fullscreen.
                    if action == Some(Action::Fullscreen) {
                        if !repeat && !ui.is_open() {
                            let mut new = settings.clone();
                            new.fullscreen = !new.fullscreen;
                            if let Err(e) = host!().apply(&new) {
                                osd.show(e);
                            }
                        }
                        continue;
                    }
                    // Eject the printer's page and end the print job.
                    if action == Some(Action::PrinterEject) {
                        if !repeat {
                            osd.show(cpu.bus.printer_eject().unwrap_or_else(|| "There is no printer".to_string()));
                        }
                        continue;
                    }
                    // Save a screenshot, and start and stop recording the
                    // sound, as Ctrl+F5 and Ctrl+F6 do in DOSBox.
                    if action == Some(Action::Screenshot) {
                        if !repeat {
                            screenshot = true;
                        }
                        continue;
                    }
                    if action == Some(Action::RecordSound) {
                        if !repeat {
                            match sound_recording.take() {
                                Some(wav) => match wav.finish() {
                                    Ok(seconds) => osd.show(format!("Sound recording stopped ({:.1} s)", seconds)),
                                    Err(e) => osd.show(format!("The sound recording failed: {}", e)),
                                },
                                None => match capture::capture_path(&settings.capture_dir, "sound", "wav")
                                    .and_then(|path| WavWriter::create(&path).map(|wav| (path, wav)))
                                {
                                    Ok((path, wav)) => {
                                        sound_recording = Some(wav);
                                        osd.show(format!("Recording the sound to {}", path.display()));
                                    }
                                    Err(e) => osd.show(e),
                                },
                            }
                        }
                        continue;
                    }
                    // Start and stop recording video with sound.
                    if action == Some(Action::RecordVideo) {
                        if !repeat {
                            match video_recording.take() {
                                Some(video) => match video.stop() {
                                    Ok(frames) => osd.show(format!("Video recording stopped ({} frames)", frames)),
                                    Err(e) => osd.show(format!("The video recording failed: {}", e)),
                                },
                                None => {
                                    // Through the shader, at the size the
                                    // window shows the picture.
                                    let (w, h) = (cached_frame.width, cached_frame.height);
                                    let shaded = settings.record_shader.then(|| display.shaded_size(w, h)).flatten();
                                    let (w, h) = shaded.unwrap_or((w, h));
                                    let (w, h) = (w as usize, h as usize);
                                    let now = cpu.bus.clock.now_ns();
                                    match capture::capture_path(&settings.capture_dir, "video", "avi")
                                        .and_then(|path| VideoRecorder::start(&path, w, h, now).map(|v| (path, v)))
                                    {
                                        Ok((path, video)) => {
                                            video_recording = Some(video);
                                            video_frame_at = std::time::Instant::now();
                                            osd.show(format!("Recording video to {}", path.display()));
                                        }
                                        Err(e) => osd.show(e),
                                    }
                                }
                            }
                        }
                        continue;
                    }
                    // Turn the sound off and on.
                    if action == Some(Action::Mute) {
                        if !repeat {
                            cpu.bus.mixer.muted = !cpu.bus.mixer.muted;
                            osd.show(match hotkeys.key_text(Action::Mute) {
                                _ if !cpu.bus.mixer.muted => "Sound on".to_string(),
                                Some(key) => format!("Sound off ({})", key),
                                None => "Sound off".to_string(),
                            });
                        }
                        continue;
                    }
                    // Turn the master volume up or down a step, held keys
                    // too. It is `master` in `[mixer]`: the settings and
                    // the settings window take it at once, so the window
                    // shows it, F2 saves it, and a change the window
                    // applies later in this frame keeps it. A step turns
                    // muted sound back on, as a PC's volume keys do.
                    if let Some(volume @ (Action::VolumeUp | Action::VolumeDown)) = action {
                        let mut mixer = cpu.bus.mixer.settings();
                        let master = rust_dos::mixer::Channel::Master;
                        let level = mixer.step_level(master, volume == Action::VolumeUp);
                        if mixer != cpu.bus.mixer.settings() {
                            cpu.bus.set_mixer(mixer);
                            settings.mixer = mixer;
                            ui.sync_mixer(mixer);
                        }
                        cpu.bus.mixer.muted = false;
                        osd.show(format!("Volume {}%", level));
                        continue;
                    }
                    if ui.is_open() {
                        // The Enter that started a game can still be held
                        // as the almanac's settings are asked about, and
                        // is no answer.
                        let asks = ui.asks_almanac_settings() || ui.asks_consent();
                        let held = repeat && asks;
                        if let Some(key) = ui_key(keycode, keymod).filter(|_| !held) {
                            ui.key(key, &mut host!());
                        }
                        continue;
                    }
                    // The paused machine takes no keys, nor does one whose
                    // game is being looked up in the almanac.
                    if paused || cpu.almanac.looking_up {
                        continue;
                    }
                    // The host's key repeat is for nobody: the machine's
                    // keyboard repeats a held key itself, at its own
                    // typematic rate.
                    let Some(scancode) = scancode else { continue };
                    if repeat {
                        continue;
                    }
                    // In the pause after rewinding, Left steps back a
                    // state and Right forward one, and neither reaches
                    // the machine nor ends the pause.
                    if rewinding.can_step() && matches!(scancode, Scancode::Left | Scancode::Right) {
                        rewind_step!(if scancode == Scancode::Left {
                            rust_dos::rewind_hold::Way::Back
                        } else {
                            rust_dos::rewind_hold::Way::Forward
                        });
                        continue;
                    }
                    // A key pressed stops a paste.
                    if clipboard.pasting() {
                        clipboard.stop_paste(&mut cpu);
                        osd.show("Paste stopped");
                    }

                    // Start and stop recording an animation.
                    if action == Some(Action::RecordAnimation) {
                        match recorder.toggle(&settings.capture_dir) {
                            Ok(Some(path)) => osd.show(format!("Recording an animation to {}", path.display())),
                            Ok(None) => osd.show("Animation recording stopped"),
                            Err(e) => osd.show(e),
                        }
                        continue;
                    }

                    // A key ends the pause after rewinding, and goes on to
                    // the machine, but for Ctrl, Alt, Shift and the
                    // Windows keys alone: they go down before the rewind
                    // key held again, and before the key that resumes with
                    // them held. They are held for the machine without
                    // reaching it, and the pause's end presses those still
                    // held (`match_host_input`), so a modifier tapped in
                    // the pause doesn't reach the game.
                    let modifier = matches!(
                        scancode,
                        Scancode::LCtrl
                            | Scancode::RCtrl
                            | Scancode::LAlt
                            | Scancode::RAlt
                            | Scancode::LShift
                            | Scancode::RShift
                            | Scancode::LGui
                            | Scancode::RGui
                    );
                    if rewinding.paused() && modifier {
                        if let Some(key) = sdl_keys::pc_scan(scancode) {
                            held.insert(scancode, key);
                        }
                        continue;
                    }
                    resume_rewind!();

                    // The PC key where the host's key is: its scan code
                    // for programs that read the keyboard themselves, and
                    // what the keyboard layout types with it for the BIOS.
                    if let Some((scan, extended)) = sdl_keys::pc_scan(scancode) {
                        // The player takes over from the game's keys.
                        if let Some(mut input) = autoinput.take() {
                            input.stop(&mut cpu);
                        }
                        dbg.window_input(
                            &mut cpu,
                            debug::WindowInput::Key { scan, extended, down: true },
                        );
                        host_keys = true;
                        held.insert(scancode, (scan, extended));
                    }
                }
                Event::KeyUp {
                    keycode: Some(keycode),
                    scancode,
                    ..
                } => {
                    // Ctrl+Alt: their keys still come up for the machine,
                    // which saw them go down.
                    if ctrl_alt.key_up(chord_key(scancode)) && !ui.is_open() && !paused {
                        capture_mouse!(!mouse_captured);
                        if !mouse_captured {
                            auto_capture.released();
                        }
                        capture_message!(if mouse_captured { CAPTURED } else { "Mouse released (Ctrl+Alt captures it)" });
                    }
                    let key = sdl_keys::hotkey(keycode, scancode);
                    let ends = |action| key.is_some_and(|key| hotkeys.is_key_of(action, key));
                    if pacer.fast_forward() && ends(Action::FastForward) {
                        pacer.set_fast_forward(false, &cpu.bus.clock, std::time::Instant::now());
                        cpu.bus.mixer.fast_forward = false;
                        osd.clear_lasting();
                        continue;
                    }
                    // The machine stays paused where rewinding got to,
                    // until the next key, click or button (`resume_rewind`).
                    // The game's achievements wait for their conditions to
                    // be false again.
                    if ends(Action::Rewind) && rewinding.holding() {
                        pause_rewind!();
                        continue;
                    }
                    // In the pause, a key let go leaves `held` without
                    // reaching the machine, which the pause's end gives
                    // the keys still held.
                    if rewinding.paused() {
                        if let Some(scancode) = scancode {
                            held.remove(&scancode);
                        }
                        continue;
                    }
                    // Only keys the machine saw go down come up for it,
                    // not those of the settings window.
                    let Some((scan, extended)) = scancode.and_then(|scancode| held.remove(&scancode)) else {
                        continue;
                    };
                    // Games that track held keys (arrow-key movement, etc.)
                    // need the break code to know when the key stops being
                    // pressed.
                    dbg.window_input(
                        &mut cpu,
                        debug::WindowInput::Key { scan, extended, down: false },
                    );
                    host_keys = true;
                }

                Event::TextInput { text, .. } if ui.is_open() => ui.text(&text, &mut host!()),

                // A file or folder dropped onto the window.
                Event::DropFile { filename, .. } => {
                    drop_path!(std::path::Path::new(&filename));
                }

                // Game controllers come and go; the first two are the
                // game port's. The debug server's virtual pad goes first,
                // so a check with it reaches the game's `[gamepad]`
                // mapping and the game port's first pad even with a real
                // pad plugged in.
                Event::GamepadAdded { which, .. } => {
                    let Some(subsystem) = &controller_subsystem else { continue };
                    match subsystem.open(which) {
                        Ok(pad) if controllers.iter().all(|c| c.id().ok() != pad.id().ok()) => {
                            let name = pad.name().unwrap_or_default();
                            cpu.bus.log_string(&format!("[INPUT] Game controller: {}", name));
                            osd.show(format!("Game controller: {}", name));
                            if virtual_pad.id() == Some(which) {
                                controllers.insert(0, pad);
                            } else {
                                controllers.push(pad);
                            }
                        }
                        Ok(_) => {}
                        Err(e) => cpu.bus.log_string(&format!("[INPUT] Can't open game controller {}: {}", which, e)),
                    }
                }
                Event::GamepadRemoved { which, .. } => {
                    if let Some(i) = controllers.iter().position(|c| c.id().ok() == Some(which)) {
                        let name = controllers[i].name().unwrap_or_default();
                        osd.show(format!("Game controller unplugged: {}", name));
                        controllers.remove(i);
                    }
                }

                // A click on a lamp of the 3D scene (or its camera), in front
                // of the screen.
                Event::MouseButtonDown { mouse_btn: MouseButton::Left, x, y, .. }
                    if !mouse_captured && !ui.is_open() && display.every_frame() && display.click_scene(x, y) =>
                {
                    swallowed_click = true;
                }
                Event::MouseButtonUp { mouse_btn: MouseButton::Left, .. } if std::mem::take(&mut swallowed_click) => {}
                // The release of a click or a tap that went down on a key
                // of the on-screen keyboard, wherever it is: the key goes
                // up, and nothing else sees the release.
                Event::MouseButtonUp { mouse_btn: MouseButton::Left, x, y, .. }
                    if std::mem::take(&mut osk_click) =>
                {
                    let outs = osk.click(display.to_frame(x, y), false, osk_target!());
                    osk_out!(outs);
                }
                // A click on the sound visualizer's controls.
                Event::MouseButtonDown { mouse_btn: MouseButton::Left, x, y, .. }
                    if !mouse_captured && ui.sound_viz_hit(display.to_frame(x, y)).is_some() =>
                {
                    if let Some(action) = ui.sound_viz_hit(display.to_frame(x, y)) {
                        action.apply(&mut cpu.bus);
                    }
                }
                Event::MouseButtonUp { mouse_btn: MouseButton::Left, x, y, .. }
                    if !mouse_captured && ui.sound_viz_hit(display.to_frame(x, y)).is_some() => {}
                // A click or a tap on a key of the on-screen keyboard,
                // over the settings window too.
                Event::MouseButtonDown { mouse_btn: MouseButton::Left, x, y, .. }
                    if !mouse_captured && osk.hit(display.to_frame(x, y)) =>
                {
                    if !ui.is_open() && !paused {
                        resume_rewind!();
                    }
                    osk_click = true;
                    let outs = osk.click(display.to_frame(x, y), true, osk_target!());
                    osk_out!(outs);
                }
                Event::MouseButtonDown { mouse_btn: MouseButton::Left, x, y, .. } if ui.is_open() => {
                    let (fx, fy) = display.to_frame(x, y);
                    ui.click(fx, fy, &mut host!());
                }

                // In whole notches: SDL3 adds them up from a smooth wheel's.
                Event::MouseWheel { integer_y: y, direction, .. } if ui.is_open() => {
                    let dy = if matches!(direction, MouseWheelDirection::Flipped) { -y } else { y };
                    ui.wheel(dy, &mut host!());
                }
                // The game's mapping can bind the mouse's wheel.
                Event::MouseWheel { integer_y: y, direction, .. }
                    if y != 0
                        && !paused
                        && !rewinding.paused()
                        && padmap.as_mut().is_some_and(|m| {
                            let up = (y > 0) != matches!(direction, MouseWheelDirection::Flipped);
                            m.mouse_wheel(&mut cpu.bus, up)
                        }) => {}

                // The right button dragged over a text screen while the
                // mouse isn't captured selects text; a click without a
                // drag is a click.
                Event::MouseButtonDown { mouse_btn: MouseButton::Right, x, y, .. }
                    if !ui.is_open()
                        && !mouse_captured
                        && !rewinding.paused()
                        && clipboard.start(&cpu.bus, display.to_frame(x, y)) => {}
                Event::MouseMotion { x, y, .. } if clipboard.dragging() => clipboard.drag(&cpu.bus, display.to_frame(x, y)),
                Event::MouseButtonUp { mouse_btn: MouseButton::Right, x, y, .. } if clipboard.dragging() => {
                    if clipboard.finish(&cpu.bus, display.to_frame(x, y)) {
                        if let Some(key) = hotkeys.key_text(Action::CopyText) {
                            osd.show(format!("{} copies the selected text", key));
                        }
                    } else if !ui.is_open() && !paused {
                        if uses_mouse!() {
                            capture_mouse!(true);
                            capture_message!(CAPTURED);
                        } else {
                            let (vx, vy) = video::overlay::frame_to_mouse(&cpu.bus, &cached_frame, display.to_frame(x, y));
                            dbg.window_input(
                                &mut cpu,
                                debug::WindowInput::MouseTo { x: vx, y: vy },
                            );
                            dbg.window_input(
                                &mut cpu,
                                debug::WindowInput::Button { idx: 1, down: true },
                            );
                            dbg.window_input(
                                &mut cpu,
                                debug::WindowInput::Button { idx: 1, down: false },
                            );
                        }
                    }
                }

                // The machine's mouse is still while the window is open or
                // the machine paused.
                Event::MouseMotion { .. } | Event::MouseButtonDown { .. } | Event::MouseButtonUp { .. }
                    if ui.is_open() || paused => {}
                // In the pause after rewinding, the mouse's motion doesn't
                // reach the machine, nor does a button let go: a click
                // ends the pause (below).
                Event::MouseMotion { .. } if rewinding.paused() => {}
                Event::MouseButtonUp { mouse_btn, .. } if rewinding.paused() => {
                    if capturing_click == Some(mouse_btn) {
                        capturing_click = None;
                    } else if mouse_btn == MouseButton::Right && std::mem::take(&mut right_in_rewind_pause) && !ui.is_open() {
                        // A right click that opened no settings window.
                        resume_rewind!();
                    }
                }

                // Captured, the mouse moves the driver's cursor by its
                // motion; otherwise to where it is on the picture.
                Event::MouseMotion { x, y, xrel, yrel, .. } => {
                    if mouse_captured {
                        let (sx, sy) = display.frame_scale();
                        let frame_motion = (xrel as f64 * sx, yrel as f64 * sy);
                        let (dx, dy) = video::overlay::frame_motion_to_mouse(&cpu.bus, &cached_frame, frame_motion);
                        let (dx, dy) = settings.mouse_motion(dx, dy);
                        // The program's cursor pushed out of the screen
                        // takes the host's pointer out with it, unless the
                        // program steers with the mouse's motion or the
                        // window fills the screen.
                        if follows_cursor!() && !settings.fullscreen && !cpu.bus.mouse.moves_by_motion(cpu.bus.clock.now_ns()) {
                            let (screen, cursor) = (cpu.bus.mouse.virtual_screen(&cpu.bus), (cpu.bus.mouse.x, cpu.bus.mouse.y));
                            if auto_capture.motion(cursor, screen, (dx, dy)).is_some() {
                                dbg.window_input(&mut cpu, debug::WindowInput::MouseBy { dx, dy });
                                release_mouse_at_cursor!();
                                continue;
                            }
                        }
                        dbg.window_input(&mut cpu, debug::WindowInput::MouseBy { dx, dy });
                        // Captured by itself, the mouse goes once the
                        // program no longer uses it.
                        if auto_capture.captured && !follows_cursor!() {
                            release_mouse_at_cursor!();
                        }
                    } else {
                        let (vx, vy) = video::overlay::frame_to_mouse(&cpu.bus, &cached_frame, display.to_frame(x, y));
                        dbg.window_input(&mut cpu, debug::WindowInput::MouseTo { x: vx, y: vy });
                        // Moving over the window captures it for a program
                        // that uses the mouse, with its cursor where the
                        // host's pointer came in.
                        if auto_capture.armed && focused && follows_cursor!() {
                            capture_mouse!(true);
                            auto_capture.captured = true;
                            capture_message!(CAPTURED);
                        }
                    }
                }

                Event::MouseButtonDown { mouse_btn, x, y, .. } => {
                    // A click ends the pause after rewinding, and goes on
                    // to the machine. With `mouse_menu_hold`, the right
                    // button held opens the settings window, so its click
                    // ends the pause as it comes up, and the game doesn't
                    // get it.
                    if rewinding.paused() && mouse_btn == MouseButton::Right && settings.mouse_menu_hold {
                        right_in_rewind_pause = true;
                        continue;
                    }
                    resume_rewind!();
                    clipboard.clear();
                    // A program using the mouse (`uses_mouse!`: the INT 33h
                    // driver, the BIOS's PS/2 mouse as Windows does, or the
                    // built-in Windows' program steering with it) gets it
                    // captured by a click, which it doesn't see, as in
                    // DOSBox.
                    if !mouse_captured && uses_mouse!() {
                        capture_mouse!(true);
                        capturing_click = Some(mouse_btn);
                        capture_message!(CAPTURED);
                        continue;
                    }
                    if !mouse_captured {
                        let (vx, vy) = video::overlay::frame_to_mouse(&cpu.bus, &cached_frame, display.to_frame(x, y));
                        dbg.window_input(&mut cpu, debug::WindowInput::MouseTo { x: vx, y: vy });
                    }
                    if let Some(btn) = sdl_button_to_index(mouse_btn) {
                        dbg.window_input(
                            &mut cpu,
                            debug::WindowInput::Button { idx: btn, down: true },
                        );
                    }
                }

                Event::MouseButtonUp { mouse_btn, x, y, .. } => {
                    if capturing_click == Some(mouse_btn) {
                        capturing_click = None;
                        continue;
                    }
                    if !mouse_captured {
                        let (vx, vy) = video::overlay::frame_to_mouse(&cpu.bus, &cached_frame, display.to_frame(x, y));
                        dbg.window_input(&mut cpu, debug::WindowInput::MouseTo { x: vx, y: vy });
                    }
                    if let Some(btn) = sdl_button_to_index(mouse_btn) {
                        dbg.window_input(
                            &mut cpu,
                            debug::WindowInput::Button { idx: btn, down: false },
                        );
                    }
                }

                _ => {}
            }
        }

        // The VR headset's controllers: the menu button opens and closes
        // the settings window; the laser is the mouse where it meets the
        // screen, and clicks in the settings window; the rest is a gamepad.
        let mut vr_pad: Option<rust_dos::padmap::PadSnapshot> = None;
        let mut vfx1_worn: Option<rust_dos::vfx1::Tracking> = None;
        match display.vr_input() {
            Some(vr) => {
                vfx1_worn = vr.vfx1;
                for _ in vr_menu..vr.menu_presses {
                    toggle_ui!();
                }
                vr_menu = vr.menu_presses;
                if ui.is_open() {
                    if vr.buttons[0]
                        && !vr_buttons[0]
                        && let Some((fx, fy)) = vr.pointer
                    {
                        ui.click(fx, fy, &mut host!());
                    }
                } else if !paused && !rewinding.paused() {
                    if let Some(at) = vr.pointer
                        && vr.pointer != vr_pointer
                    {
                        let (vx, vy) = video::overlay::frame_to_mouse(&cpu.bus, &cached_frame, at);
                        cpu.bus.mouse.set_position(vx, vy);
                    }
                    for (button, (&now, &before)) in vr.buttons.iter().zip(&vr_buttons).enumerate() {
                        if now && !before {
                            cpu.bus.mouse.button_down(button);
                        } else if before && !now {
                            cpu.bus.mouse.button_up(button);
                        }
                    }
                }
                vr_pointer = vr.pointer;
                vr_buttons = vr.buttons;
                vr_pad = vr.pad;
            }
            None => {
                for (button, held) in vr_buttons.iter_mut().enumerate() {
                    if std::mem::take(held) {
                        cpu.bus.mouse.button_up(button);
                    }
                }
            }
        }
        // The keys typed on the keyboard in the scene, as the host's: but
        // in the settings window or paused; those the machine saw go down
        // come up for it.
        for key in display.vr_keys() {
            let id = (key.scan, key.extended);
            if key.down {
                if ui.is_open() || paused || rewinding.paused() {
                    continue;
                }
                if let Some(mut input) = autoinput.take() {
                    input.stop(&mut cpu);
                }
                if clipboard.pasting() {
                    clipboard.stop_paste(&mut cpu);
                }
                vr_keys_held.insert(id);
            } else if !vr_keys_held.remove(&id) {
                continue;
            }
            keyboard::key_event(&mut cpu.bus, key.scan, key.extended, key.down, None);
            host_keys = true;
        }

        if host_keys || (cpu.bus.mouse.x, cpu.bus.mouse.y, cpu.bus.mouse.buttons) != mouse_before {
            dbg.host_input(&cpu);
        }

        // The built-in Windows' cursor is drawn in the picture where the
        // host's pointer is, so that pointer would show twice, and a
        // program that hid Windows' cursor shows none or its own
        // (`hides_host_pointer`). The settings window and the 3D scene
        // keep the host's.
        let hide_pointer = !ui.is_open()
            && !display.every_frame()
            && video::overlay::hides_host_pointer(&cpu.bus);
        if hide_pointer != pointer_hidden {
            sdl_mouse.show_cursor(!hide_pointer);
            pointer_hidden = hide_pointer;
        }

        // The mouse in relative mode while flying, so that it doesn't stop
        // at the window's edges; Q and E move the camera down and up while
        // held.
        let steer = steering!();
        if steer != steering_mouse {
            if !mouse_captured {
                sdl_mouse.set_relative_mouse_mode(display.window(), steer);
            }
            steering_mouse = steer;
        }
        if steer {
            let keys = event_pump.keyboard_state();
            let metres = last_steer.elapsed().as_secs_f32().min(0.1) * 1.5;
            if keys.is_scancode_pressed(Scancode::E) {
                display.camera_rise(metres);
            }
            if keys.is_scancode_pressed(Scancode::Q) {
                display.camera_rise(-metres);
            }
        }
        last_steer = std::time::Instant::now();

        // Remote debug requests and queued remote input, which goes to the
        // settings window while it is open.
        dbg.divert = ui.is_open();
        dbg.rewinding = rewinding.holding();
        profile::set_host(Zone::Debug);
        dbg.poll(&mut cpu);
        profile::set_host(Zone::Frontend);
        if dbg.quit_requested() {
            shutdown = debug::ShutdownReason::Quit;
            break 'running;
        }
        if let Some(watch) = parent_watch.as_ref().filter(|w| w.gone()) {
            let line =
                format!("[EXIT] Process {} ended (--exit-with-parent): quitting", watch.pid());
            eprintln!("{}", line);
            cpu.bus.log_string(&line);
            shutdown = debug::ShutdownReason::Parent;
            break 'running;
        }
        if dbg.take_hotkey() {
            toggle_ui!();
        }
        if dbg.take_next_disc() {
            next_disc!();
        }
        if dbg.take_sound_viz_key() {
            let message = ui.sound_viz_key(&mut cpu.bus);
            osd.show(message);
        }
        if dbg.take_closed_program() {
            host!().release_program();
        }
        // A strict-match load brings a state of this machine and this
        // debugging session: see `load_for_debugger`.
        let mut strict_match_loaded = false;
        let mut debugger_loaded = false;
        while let Some(request) = dbg.next_state_request() {
            let path = request.path.clone();
            // The file layout's version, and this rust-dos's (the header has the one that saved it).
            let (format, emulator) = (slots::FORMAT, env!("CARGO_PKG_VERSION"));
            let result = if request.load {
                let (strict, check) = (request.strict_match, request.check_files);
                let loaded = host!().load_for_debugger(&path, strict, check, &request.folders, &request.overlays);
                loaded.map(|(header, differences, unchecked, overlays)| {
                    let header = slots::reply_header(&header);
                    let mut reply = serde_json::json!({"loaded": path, "format": format, "emulator": emulator, "header": header});
                    if !request.folders.is_empty() {
                        reply["folders"] = debug::folders_json(&request.folders);
                    }
                    if !overlays.is_empty() {
                        reply["overlays"] = debug::folders_json(&overlays);
                    }
                    strict_match_loaded = request.strict_match;
                    debugger_loaded = true;
                    if !differences.is_empty() {
                        // Told, not refused: the state brought its own.
                        reply["differences"] = differences.into();
                    }
                    if !unchecked.is_empty() {
                        reply["unchecked"] = unchecked.into();
                    }
                    reply
                })
            } else {
                if request.strict_match {
                    savestate::media::forget(&cpu);
                }
                host!()
                    .save_file(&path, request.check_files, true)
                    .map(|header| {
                        let header = slots::reply_header(&header);
                        serde_json::json!({"saved": path, "format": format, "emulator": emulator, "header": header})
                    })
                    .map_err(|e| (400, serde_json::json!({"error": e})))
            };
            // The front end's part is done; the hub's (the debugger reset of
            // a strict-match load, the journal and the reply) follows.
            dbg.state_done(&cpu, request, result);
        }
        while let Some(request) = dbg.next_speed_request() {
            let result = match &request.change {
                debug::SettingChange::Cycles(cycles) => {
                    CpuSpeed::parse(cycles).and_then(|cycles| {
                        if det.is_some() && !matches!(cycles, CpuSpeed::Fixed(_)) {
                            return Err(
                                "deterministic mode runs at a fixed speed: give a number of cycles"
                                    .to_string(),
                            );
                        }
                        let new = Settings { cycles, ..settings.clone() };
                        host!().apply(&new)?;
                        Ok(serde_json::json!({"cycles": cycles.to_string()}))
                    })
                }
                // The server checked the value. A setting that fails to
                // apply is the client's answer, and the machine runs on.
                &debug::SettingChange::FpsCap(fps_cap) => {
                    let new = Settings { fps_cap, ..settings.clone() };
                    let name = rust_dos::frame_cap::name(fps_cap);
                    host!().apply(&new).map(|_| serde_json::json!({ "fps_cap": name }))
                }
            };
            dbg.speed_done(&cpu, request, result);
            told_cycles = settings.cycles;
        }
        for input in dbg.take_ui_input() {
            match input {
                debug::UiInput::Key { scan, extended, .. } if ui.capturing_pad_keys() => {
                    ui.pad_key_pressed(scan, extended)
                }
                debug::UiInput::Key { window: Some(key), .. } => ui.key(key, &mut host!()),
                debug::UiInput::Key { window: None, .. } => {}
                debug::UiInput::Click(x, y) => ui.click(x, y, &mut host!()),
            }
        }
        // The debug server's host gamepad (`/api/host/pad`): SDL plugs it
        // in, and the front end reads it as any other pad.
        while let Some(request) = dbg.next_host_pad_request() {
            let result = match request.held {
                // Without the gamepad subsystem no `GamepadAdded` opens it.
                Some(_) if controller_subsystem.is_none() => {
                    Err("SDL has no game controllers here".to_string())
                }
                Some(held) => virtual_pad.set(&sdl_context, held),
                None => {
                    virtual_pad.unplug();
                    Ok(())
                }
            };
            if let Err(e) = &result {
                cpu.bus.log_string(&format!("[INPUT] Virtual gamepad: {}", e));
            }
            dbg.host_pad_done(request, result);
        }

        // A slot's save or load, from its hotkey or the States page, once
        // the frame saying so has shown. It runs before what follows a
        // load (below), the batch and the frame's recording: the machine
        // runs no instruction of a loaded state before that, and the time
        // the job takes isn't the batch's, which `max` and `auto` take for
        // the time the instructions took.
        ui.poll_state_job(&mut host!());
        let slot_due = slot_job.as_mut().is_some_and(|job| std::mem::replace(&mut job.shown, true));
        if slot_due && let Some(SlotJob { load, slot: current, .. }) = slot_job.take() {
            if load {
                // The settings window, opened while the message showed,
                // has the settings from before the load, which a change
                // there would put back: it closes, as the States page's
                // load closes it.
                if ui.is_open() {
                    ui.close();
                }
                let result = host!().load_slot(current);
                osd.set_busy(None);
                osd.show(match result {
                    Ok(header) => format!("Loaded slot {}: {}", current, describe_state(&header)),
                    Err(e) => format!("Slot {} can't be loaded: {}", current, e),
                });
            } else {
                match host!().save_slot(current) {
                    // The message stays until the file is written.
                    Ok(()) => slot_writing = true,
                    Err(e) => {
                        osd.set_busy(None);
                        osd.show(format!("Slot {} can't be saved: {}", current, e));
                    }
                }
            }
        }

        // A save state loaded: the machine holds the keys the host holds
        // (`match_host_input`), and a video recording stops, as its time
        // would jump. A strict-match load keeps the keys
        // and mouse buttons the state was saved with: the keys held before it are
        // forgotten without a key-up reaching the restored machine.
        if std::mem::take(&mut state_loaded) {
            // The debug server's loads are in its journal already.
            if !debugger_loaded {
                dbg.state_loaded_elsewhere(&cpu, "window");
            }
            // Deterministic mode runs at the speed the state brought.
            if settings.cycles != told_cycles {
                told_cycles = settings.cycles;
                dbg.speed_changed(&cpu, &told_cycles.to_string(), "load");
            }
            // Deterministic mode's clock and ticks go on from the state's
            // emulated time.
            if let Some(mode) = &mut det {
                mode.resync(&cpu);
            }
            // The Stats page's emulated speed leaves out the jump.
            stats.clock_moved(&cpu.bus);
            rewinder.clear();
            if rewinding.holding() || rewinding.paused() {
                rewinding.cancel();
                osd.clear_lasting();
            }
            achievements.reset();
            if strict_match_loaded {
                // The window's input queued for the machine goes with the
                // keys it held, whose key-ups won't come.
                dbg.window_released(&cpu);
                held.clear();
                // The on-screen keyboard's key likewise.
                osk.forget_held();
            } else {
                match_host_input(&mut cpu, &mut held, &mut dbg, &mut padmap, &mut osk);
                dbg.release_keys(&mut cpu);
            }
            clipboard.stop_paste(&mut cpu);
            if let Some(video) = video_recording.take() {
                match video.stop() {
                    Ok(frames) => osd.show(format!("The video recording stopped at the load ({} frames)", frames)),
                    Err(e) => osd.show(format!("The video recording failed: {}", e)),
                }
            }
        }

        // The right button held still long enough opens the settings
        // window, with the button let go on the machine.
        if menu_hold.poll(std::time::Instant::now()) && !ui.is_open() {
            if capturing_click == Some(MouseButton::Right) {
                capturing_click = None;
            } else if cpu.bus.mouse.buttons & 2 != 0 {
                cpu.bus.mouse.button_up(1);
            }
            toggle_ui!();
        }
        // The first host pad opens, closes and moves through the settings
        // window, before the window's opening or closing below takes the
        // keyboard and mouse and pauses the machine in this frame.
        let ui_pad = controllers.first().map(|pad| pad_snapshot(pad).inputs()).unwrap_or(0);
        pad_connected = !controllers.is_empty() || dbg.remote_pad().is_some() || vr_pad.is_some();
        let now = std::time::Instant::now();
        // A button pressed on any pad while the list of the hotkeys shows
        // closes it, as the list says. That press does nothing else: the
        // on-screen keyboard and the settings window's holds see the first
        // pad at rest until the pads' buttons are all up, or the button
        // would type the keyboard's key into the game.
        if hotkey_help.is_some() || help_pad_wait {
            let pads = controllers
                .iter()
                .map(|pad| pad_snapshot(pad).inputs())
                .chain(dbg.remote_pad().map(|pad| pad.inputs()))
                .chain(vr_pad.map(|pad| pad.inputs()))
                .fold(0, |all, inputs| all | inputs);
            if hotkey_help.as_mut().is_some_and(|help| help.pad_closes(pads)) {
                close_hotkey_help!();
                help_pad_wait = true;
            }
            help_pad_wait &= pads != 0;
        }
        let ui_pad = if help_pad_wait { 0 } else { ui_pad };
        // The on-screen keyboard first: while it is open, or a hold of
        // Select and R has just opened or closed it, the pad is its own,
        // and the settings window sees none of it.
        osk.set_layout(cpu.bus.kbd.layout);
        let outs = osk.update(ui_pad, settings.pad_keyboard_hold, osk_target!(), now);
        osk_out!(outs);
        let ui_pad = if osk.keeps_pad() { 0 } else { ui_pad };
        // The gamepad mapping's editor, finding a button's row, has the
        // pad's presses: they move nothing else in the window.
        let pad_found = ui.pad_inputs(ui_pad);
        for event in pad_nav.update(ui_pad, ui.is_open(), settings.pad_menu_hold, now) {
            match event {
                rust_dos::config_ui::pad::PadEvent::Toggle => toggle_ui!(),
                rust_dos::config_ui::pad::PadEvent::Key(_) if pad_found => {}
                rust_dos::config_ui::pad::PadEvent::Key(key) => ui.pad_key(key, &mut host!()),
            }
        }

        // The window opening or closing: it takes the keyboard and mouse
        // from the machine, which pauses but for the Mixer page, or while in
        // a LAN room (see the batch below).
        if ui.is_open() != ui_shown {
            ui_shown = ui.is_open();
            dbg.settings_window(&cpu, ui_shown);
            if ui_shown {
                close_hotkey_help!();
                release_input(&mut cpu, &mut held, &mut dbg, &mut padmap, &mut osk);
                clipboard.stop_paste(&mut cpu);
                clipboard.clear();
                capture_mouse!(false);
                dbg.release_keys(&mut cpu);
                text_input.start(display.window());
            } else {
                text_input.stop(display.window());
                // Caps and Num Lock may have changed while the window had
                // the keys.
                sync_locks(&mut cpu, sdl_context.keyboard().mod_state());
            }
        }

        // A gamepad's button pressed ends the pause after rewinding, and goes
        // on to the machine (the pads below play it in this frame), but for
        // one the settings window or the on-screen keyboard has (a press
        // that closed the window too), and for Select, which begins the
        // holds that open them, and buttons pressed while it is held. A
        // reset ends it too, as the machine resets as it runs.
        // The button that closed the list of the hotkeys is kept from the
        // machine, and from ending the pause after rewinding, until the
        // pads' buttons are all up.
        // In the pause, Left and Right on the d-pad or the left stick step
        // back and forward a state instead (`rewind_hold`).
        let pad_kept = pad_nav.keeps_pad(ui.is_open()) || osk.keeps_pad() || help_pad_wait;
        let (step_back, step_forward) = rust_dos::rewind_hold::pad_step_inputs();
        let pad_buttons = controllers
            .iter()
            .map(pad_snapshot)
            .chain(dbg.remote_pad())
            .chain(vr_pad)
            .fold(0, |all, pad| all | pad.buttons | pad.inputs() & (step_back | step_forward));
        let holds = if settings.pad_menu_hold || settings.pad_keyboard_hold {
            rust_dos::padmap::input_bit("select").unwrap_or(0)
        } else {
            0
        };
        let pad_pressed = rewinding.pad_pressed(pad_buttons, holds);
        let pad_free = !ui.is_open() && !paused && !pad_kept;
        if (pad_pressed == rust_dos::rewind_hold::PadPress::Resume && pad_free) || cpu.bus.reset_requested {
            resume_rewind!();
        } else if let rust_dos::rewind_hold::PadPress::Step(way) = pad_pressed
            && pad_free
        {
            rewind_step!(way);
        }
        // Run the emulated machine up to the wall clock. Emulated time is
        // counted in instructions (see timer.rs), so timer interrupts land on
        // the right instructions however the work is batched between frames.
        let batch_start = std::time::Instant::now();
        // In a LAN room the machine plays on whatever the window shows:
        // the others' games would wait for it, or drop it.
        let ui_pauses = ui.pauses_machine() && cpu.bus.net.status().joined().is_none();
        // The machine waits for a slot's save or load, as it was when its
        // key was pressed.
        // The machine stands still while the almanac is asked about a game
        // to launch, so that the prompt starts nothing else meanwhile.
        let game_waits = look_up.is_some() || cpu.almanac.looking_up;
        let waiting = dbg.paused
            || ui_pauses
            || paused
            || game_waits
            || rewinding.holding()
            || rewinding.paused()
            || slot_job.is_some();
        // Above normal priority on a busy Windows host while somebody
        // plays (`priority`).
        priority.set(settings.priority.above(rust_dos::priority::Run {
            waiting,
            in_front: display.window().has_input_focus(),
            real_time: det.is_none() && !pacer.fast_forward(),
            remote: args.debug_server.is_some(),
        }));
        // The Mixer page plays the sources' last seconds again while the
        // window pauses the program, from their start each time it does.
        cpu.bus.mixer.set_play_preview(ui_pauses && ui.previews_mixer());
        // Pasted keys go once the keys held are up: the Ctrl and Shift of
        // Ctrl+Shift+V would change them.
        if !waiting && !ui.is_open() && held.is_empty() {
            clipboard.feed(&mut cpu);
        }
        // The keys the game's profile presses, once its program has
        // started, run fast through their waits unless the player already
        // runs it fast.
        if !waiting && !ui.is_open() {
            // Deterministic mode steps them at its ticks (below).
            let status = match det {
                Some(_) => det_autoinput,
                None => step_autoinput(&mut cpu, &mut game, &mut autoinput),
            };
            let fast = status == Some(rust_dos::autoinput::Status::Busy { fast_forward: true });
            if fast && !cpu.bus.mixer.fast_forward {
                pacer.set_fast_forward(true, &cpu.bus.clock, std::time::Instant::now());
                cpu.bus.mixer.fast_forward = true;
                autoinput_fast = true;
            } else if !fast && autoinput_fast {
                pacer.set_fast_forward(false, &cpu.bus.clock, std::time::Instant::now());
                cpu.bus.mixer.fast_forward = false;
                autoinput_fast = false;
            }
        }
        // The values frozen on the Cheats page, as the program left them
        // (in deterministic mode, at its ticks).
        if det.is_none() {
            cpu.bus.apply_freezes();
        }
        // The controllers as they are now; at rest while the machine waits.
        // A game with a gamepad mapping plays the first pad with it, and
        // one without as a keyboard if `pad` says so: with `auto`, while
        // SDL finds no keyboard, as on a handheld. Deterministic mode takes
        // the host for one with a keyboard, so that a plan plays the debug
        // client's pad the same on every host, a headless one included.
        let has_keyboard = det.is_some() || unsafe { sdl3::sys::keyboard::SDL_HasKeyboard() };
        let pad_keys = settings.joystick.pad.keys(has_keyboard);
        let mapping = game
            .as_ref()
            .and_then(|g| g.pad.as_ref())
            .or_else(|| lookups.pad())
            .or_else(|| pad_keys.then(|| &keyboard_pads[settings.joystick.pad_mouse as usize]));
        if mapping != padmap.as_ref().map(|m| m.mapping()) {
            if let Some(mut old) = padmap.take() {
                old.release(&mut cpu.bus);
            }
            padmap = mapping.cloned().map(rust_dos::padmap::PadMapper::new);
        }
        if let Some(mapper) = &mut padmap {
            let speed = settings.mouse_sensitivity;
            let scale = video::overlay::frame_motion_to_mouse(&cpu.bus, &cached_frame, (speed, speed));
            mapper.set_stick_mouse_scale(scale);
        }
        // While the window has the first pad (`pad_kept`, above), the
        // machine sees none of its inputs, nor those of the second pad.
        let mut wheel_view: Option<rust_dos::padmap::WheelView> = None;
        // The debug client's pad, once it has sent pad input, is the first
        // pad, before a VR headset's controllers while they are a gamepad,
        // and before the host's.
        // Deterministic mode has only the debug client's, played at the
        // input points below: the others would change the machine at the
        // host's frames. What the client holds stays held while a plan
        // pauses the machine, as its keys do, so the game sees no release
        // and new press at each pause; the settings window lets it go.
        let remote_pad = dbg.remote_pad();
        let first_pad = remote_pad
            .or(vr_pad)
            .or_else(|| controllers.first().map(pad_snapshot))
            .filter(|_| det.is_none());
        let pad_at_ticks = det.is_some() && remote_pad.is_some() && !ui.is_open();
        if !pad_at_ticks {
            remote_wheel = None;
        }
        for slot in 0..2 {
            if slot == 0 && pad_at_ticks {
                wheel_view = remote_wheel.clone();
                continue;
            }
            if slot == 0
                && let Some(mapper) = &mut padmap
            {
                match first_pad {
                    Some(snapshot) if !waiting && !pad_kept => {
                        if snapshot.inputs() != 0
                            && let Some(mut input) = autoinput.take()
                        {
                            input.stop(&mut cpu);
                        }
                        wheel_view = mapper.update(&mut cpu.bus, &snapshot);
                    }
                    _ => mapper.release(&mut cpu.bus),
                }
                // Without a controller the mapping moves no joystick, and
                // the machine has none.
                let there = first_pad.is_some() || remote_pad.is_some();
                let pad = there.then(|| mapper.joystick()).flatten();
                cpu.bus.joystick.set_pad(0, pad);
                continue;
            }
            // The debug client's pad plays as a host's does, a VR headset's
            // controllers as their own buttons say.
            let pad = match (slot, remote_pad, vr_pad) {
                (0, Some(remote), _) => Some(remote.joystick()),
                (0, None, Some(vr)) => Some(rust_dos::vr::joystick(&vr)),
                _ => controllers.get(slot).map(pad_state),
            };
            // At rest while the machine waits, and while the settings
            // window keeps the pad (`pad_kept`).
            let remote = slot == 0 && remote_pad.is_some();
            let at_rest = waiting || pad_kept;
            let pad = pad
                .map(|pad| if at_rest { joystick::PadState::default() } else { pad })
                .filter(|_| det.is_none() || remote);
            cpu.bus.joystick.set_pad(slot, pad);
        }
        // The VFX1 on the desk of the 3D scene, and the head wearing it.
        display.set_vfx1(settings.vfx1.enabled);
        vfx1_host.track(&mut cpu.bus, vfx1_worn, &settings.vfx1, waiting || det.is_some());
        cpu.bus.set_fps_cap(settings.fps_cap);
        cpu.bus.set_voodoo_texture_sampling(settings.voodoo.texture_sampling);
        // The box about a game's 3dfx file (`glide_box`) needs somebody to
        // answer it, and stops the program: not in a run that has to
        // repeat.
        let repeats = det.is_some() || dbg.records_input();
        cpu.bus.glide.tell = if headless || repeats { Tell::Log } else { Tell::Box };
        cpu.bus.set_powervr_filter(settings.powervr_filter);
        cpu.bus.set_toadforce_gamma(settings.toadforce_gamma);
        // With a variable refresh rate, each frame runs to a vertical
        // retrace of the machine's display and is shown when it is due,
        // so the window refreshes at the machine's rate, where the host's
        // display goes that fast; while a program shows its frames
        // through the frame rate cap, on any card, at the cap's frame
        // times, which its presents keep to.
        let refresh = (settings.vrr && !waiting && det.is_none())
            .then(|| cpu.bus.frame_cap_timing().unwrap_or_else(|| cpu.bus.refresh_timing()))
            .filter(|timing| display.shows_hz(timing.hz()));
        let batch_end = if waiting {
            cpu.bus.clock.icount
        } else if let Some(refresh) = &refresh {
            pacer.retrace_batch_end(&cpu.bus.clock, refresh, batch_start)
        } else if det.is_none() {
            let end = pacer.batch_end(&cpu.bus.clock, batch_start);
            cpu.bus.past_blanking(end)
        } else {
            pacer.batch_end(&cpu.bus.clock, batch_start)
        };
        // Deterministic mode runs whole ticks of emulated time.
        let batch_end = match &det {
            Some(mode) => mode.frame_end(&cpu, batch_end),
            None => batch_end,
        };
        if det.is_none() {
            cpu.bus.start_batch(batch_end);
        }
        let batch_icount = cpu.bus.clock.icount;
        let batch_stalled = cpu.bus.clock.stalled;
        let batch_idle = cpu.bus.clock.idle;
        // The instructions the dynamic recompiler's code runs, of all.
        let batch_translated = cpu.dynrec.counts().executed;

        // Per-instruction debug hook (breakpoints / stepping / tracing) is
        // only consulted when something actually needs it.
        let dbg_hot = dbg.begin_batch(&cpu);
        cpu.bus.host_frames.lap(Phase::Other);
        // At `cycles=auto`, a batch that takes the host long hands over its
        // sound in between, and slows down if the device would run dry.
        let watched = sound_helper.is_some() && !waiting && pacer.guards_sound(&cpu);
        if let Some(helper) = &sound_helper {
            helper.watch(watched);
        }
        if !waiting {
            pacer.watch_sound(&mut cpu.bus, watched, batch_start);
        }
        let batch_end = if watched { cpu.bus.clock.batch_end() } else { batch_end };
        if let Some(mode) = &mut det {
            // A millisecond of emulated time at a time, with the input, the
            // frozen values and the profile's keys at its ticks.
            // Achievements are checked at the first millisecond of each
            // 1/60 s, fast forwarding or not.
            let ui_open = ui.is_open();
            let checking = achievements.checking();
            if !waiting {
                dbg.run_deterministic(&mut cpu, mode, dbg_hot, batch_end, |cpu, dbg, reached| {
                    if reached.tick && !ui_open {
                        dbg.feed_input(cpu);
                        remote_wheel = play_remote_pad(cpu, dbg, &mut padmap, &mut autoinput);
                        cpu.bus.apply_freezes();
                        det_autoinput = step_autoinput(cpu, &mut game, &mut autoinput);
                    }
                    let now = cpu.bus.clock.now_ticks();
                    if checking && now >= next_check {
                        achievements.do_frame(cpu.bus.ram(), cpu.bus.boot.is_some());
                        let frame = timer::frame_ticks();
                        next_check = if next_check + frame <= now { now + frame } else { next_check + frame };
                    }
                });
            }
        } else if achievements.checking() && !waiting {
            // A game's achievements are checked every 1/60 s of emulated
            // time, as in the emulators the sets are made with, fast
            // forwarding or not: the batch runs to each check. The frame
            // still ends at the emulated time it was to end at if the speed
            // drops in it (`Bus::end_work_boost`), as a batch does.
            let mut speed = cpu.bus.clock.cycles_per_ms();
            let end_ticks = cpu.bus.clock.ticks_at(batch_end);
            let mut batch_end = batch_end;
            loop {
                cpu.bus.start_batch(batch_end.min(cpu.bus.clock.icount_at(next_check)));
                let reason = exec::run_batch(&mut cpu, &mut dbg, dbg_hot);
                let now = cpu.bus.clock.now_ticks();
                if now >= next_check {
                    achievements.do_frame(cpu.bus.ram(), cpu.bus.boot.is_some());
                    let frame = timer::frame_ticks();
                    next_check = if next_check + frame <= now { now + frame } else { next_check + frame };
                }
                if cpu.bus.clock.cycles_per_ms() != speed {
                    speed = cpu.bus.clock.cycles_per_ms();
                    batch_end = cpu.bus.clock.icount_at(end_ticks);
                }
                if reason != exec::StopReason::BatchEnd || cpu.bus.clock.icount >= batch_end {
                    break;
                }
            }
        } else {
            exec::run_batch(&mut cpu, &mut dbg, dbg_hot);
        }
        let looked = pacer.unwatch_sound(&mut cpu.bus, std::time::Instant::now());
        cpu.bus.host_frames.lap(Phase::Cpu);
        profile::set_host(Zone::Debug);
        dbg.end_batch(&cpu);
        profile::set_host(Zone::Frontend);
        let translated = cpu.dynrec.counts().executed.saturating_sub(batch_translated);

        // The scene's PC lights its lights as the machine's would: the hard
        // disk's and the floppy's while they are read or written (and a
        // little after, to be seen), the turbo light while the CPU is fast.
        // The sound comes from where the scene's speakers are.
        if display.every_frame() {
            let now = std::time::Instant::now();
            let active = std::mem::take(&mut cpu.bus.drives_active);
            for drive in (0..32u8).filter(|&d| active & 1 << d != 0) {
                match cpu.bus.disk.drive_kind(drive) {
                    Some(disk::DriveKind::Floppy) => floppy_light = now + Duration::from_millis(120),
                    Some(disk::DriveKind::CdRom | disk::DriveKind::Virtual) => {}
                    _ => hdd_light = now + Duration::from_millis(120),
                }
            }
            display.set_capture_dir(&settings.capture_dir);
            let locks = keyboard::lock_lights(&cpu.bus);
            display.set_leds(rust_dos::vr::Leds {
                power: true,
                turbo: cpu.bus.clock.cycles_per_ms() > rust_dos::vr::TURBO_CYCLES,
                hdd: now < hdd_light,
                floppy: now < floppy_light,
                num: locks & 0x02 != 0,
                caps: locks & 0x04 != 0,
                scroll: locks & 0x01 != 0,
                keys: cpu.bus.kbd.held_keys(),
            });
            if vr_manuals.0.as_deref() != game.as_ref().map(|g| g.id.as_str()) {
                vr_manuals.0 = game.as_ref().map(|g| g.id.clone());
                vr_manuals.1 = match (&game, games_dir(saved.file.as_deref())) {
                    (Some(game), Some(dir)) => {
                        let text = std::fs::read_to_string(dir.join(format!("{}.conf", game.id))).unwrap_or_default();
                        let home = rust_dos::hostdirs::home_dir();
                        games::manuals(&dir, &game.id, &text, home.as_deref()).into_iter().map(|m| m.path).collect()
                    }
                    _ => Vec::new(),
                };
            }
            display.set_manuals(&vr_manuals.1);
        }
        let mix = display.audio_mix().filter(|_| settings.vr.spatial_audio);
        audio_mix.set(mix.unwrap_or(display::audio_mix::IDENTITY));
        display.room_sound(&mut room_sound.sound.lock().unwrap_or_else(|e| e.into_inner()));
        room_sound.update(room_audio.as_ref());

        // Rewind: its states start over for another game or other
        // hardware, and go when it is turned off, which ends rewinding and
        // its pause; a state is taken every `rewind_interval` the machine
        // runs, and while Alt+F11 is held, the machine goes a state back
        // each time the pace of the hold (`rewind_hold`) says.
        if rewind_of.0.as_deref() != game.as_ref().map(|g| g.id.as_str()) || rewind_of.1 != machine || rewind_of.2 != settings.rewind {
            rewinder.clear();
            rewind_of = (game.as_ref().map(|g| g.id.clone()), machine.clone(), settings.rewind);
            rewind_too_big = None;
            pause_rewind!();
            resume_rewind!();
        }
        if settings.rewind_memory != rewind_memory {
            rewind_memory = settings.rewind_memory;
            rewinder.set_budget(rewind_memory << 20);
            rewind_too_big = None;
        }
        if rewind_interval(&settings) != rewind_interval_ns {
            rewind_interval_ns = rewind_interval(&settings);
            rewinding.set_interval(rewind_interval_ns);
            next_capture.0 = next_capture.0.min(cpu.bus.clock.now_ns() + rewind_interval_ns);
        }
        // A state is taken only when the thread has packed the last one,
        // which it would drop otherwise. One larger than `rewind_memory`
        // would leave no room for any before it: rewind says so once, and
        // takes none until the memory or the machine changes.
        let now_ns = cpu.bus.clock.now_ns();
        if settings.rewind
            && !waiting
            && rewind_too_big.is_none()
            && now_ns >= next_capture.0
            && next_capture.1.elapsed() >= Duration::from_millis(250)
            && rewinder.idle()
        {
            profile::set_host(Zone::Rewind);
            let state = savestate::machine::save_into(&cpu, rewinder.buffer());
            if state.len() >= rewind_memory << 20 {
                osd.show(rewind_too_big_message(state.len(), rewind_memory));
                rewind_too_big = Some(state.len());
                rewinder.clear();
            } else {
                rewinder.offer(now_ns, state);
            }
            profile::set_host(Zone::Frontend);
            next_capture = (now_ns + rewind_interval_ns, std::time::Instant::now());
        }
        let now = std::time::Instant::now();
        // A step waits for the thread to have made the delta of the last
        // one, so a large machine's hold slows down instead of stalling
        // frames.
        if rewinding.due(now) && rewinder.idle() {
            match rewinder.step_back() {
                Some((at, state)) => match savestate::machine::load(&mut cpu, &state) {
                    Ok(()) => {
                        if let Some(mode) = &mut det {
                            mode.resync(&cpu);
                        }
                        rewinding.stepped(now, Some(at));
                    }
                    Err(e) => {
                        rewinding.stepped(now, None);
                        osd.show(format!("Rewind: {}", e))
                    }
                },
                None => rewinding.stepped(now, None),
            }
        }
        // Rewinding and the pause after it say how far back the state
        // shown is, the pause with the keys that step and resume, unless
        // Alt+Pause's pause says it is paused (its end shows this again).
        if !paused && (rewinding.holding() || rewinding.paused()) {
            let key = hotkeys.key_text(Action::Rewind);
            if let Some(message) = rewinding.message(key.as_deref()) {
                osd.show_lasting(message);
            }
        }

        if let Some(stall) = rust_dos::timer::test_stall(cpu.bus.clock.now_ns()) {
            eprintln!("[stall] test stall of {} ms", stall.as_millis());
            std::thread::sleep(stall);
        }
        let exec_time = batch_start.elapsed().saturating_sub(looked);
        let stalled = cpu.bus.clock.stalled - batch_stalled;
        let idle = cpu.bus.clock.idle - batch_idle;
        let executed = cpu.bus.clock.icount - batch_icount - idle - stalled;
        dbg.record_batch(
            executed,
            exec_time,
            cpu.decode_cache.hits,
            cpu.decode_cache.misses,
        );
        // EXIT turns the machine off.
        if cpu.bus.exit_requested {
            shutdown = debug::ShutdownReason::Exit;
            break 'running;
        }
        // A speed the settings window or a hotkey set.
        if settings.cycles != told_cycles {
            told_cycles = settings.cycles;
            dbg.speed_changed(&cpu, &told_cycles.to_string(), "window");
        }
        // Pages printed, and printing that failed.
        for notice in cpu.bus.printer_notices() {
            osd.show(notice);
        }
        for notice in std::mem::take(&mut cpu.bus.disk_notices) {
            osd.show(notice);
        }
        cpu.bus.disk.close_idle_files();

        // Del during the POST asks for the BIOS setup.
        if std::mem::take(&mut cpu.bus.setup_requested) && !ui.is_open() {
            let current = settings.clone();
            ui.open_setup(&current, saved.file.clone(), &host!());
        }
        cpu.post_mode = settings.post;
        // DOSCONFIG asks for the settings window.
        if std::mem::take(&mut cpu.bus.config_ui_requested) && !ui.is_open() {
            toggle_ui!();
        }
        // WIN, or a setup started at the prompt that installed programs
        // and has ended: the Games page shows them. With
        // `open_games_after_setup` off, the install is only remembered.
        let setup_list = settings.win32_setup_list;
        // A deterministic run (a recorded scene), one without a window,
        // and one the debug server drives play as without this list:
        // what a setup installs opens nothing and is remembered nowhere.
        // A window that can't be seen would take the remote keys meant
        // for the program, and write profiles nobody asked for.
        if det.is_some() || headless || args.debug_server.is_some() {
            cpu.bus.installed.added.clear();
        }
        match rust_dos::win32::installed::take_request(&mut cpu, setup_list, ui.is_open()) {
            // The installer of a game whose program isn't known yet: once
            // the game has ended, below, the window asks for the program.
            Some(Request::Show(added) | Request::Remember(added))
                if !added.is_empty() && host!().installed_game() => {}
            Some(Request::Show(added)) => {
                toggle_ui!();
                ui.show_installed(&mut host!(), &added);
            }
            Some(Request::Remember(added)) => {
                main_host::refresh_installed(&mut cpu, saved.file.as_deref());
                host!().remember_install(&added);
            }
            None => {}
        }
        // MIXER changed the mixer: the settings have it, to show and save.
        if std::mem::take(&mut cpu.bus.mixer_changed) {
            settings.mixer = cpu.bus.mixer.settings();
            ui.sync_mixer(settings.mixer);
        }
        // Display Properties picked the Windows desktop's depth: the
        // settings have it, to show and save.
        if rust_dos::hardware::take_depth_pick(&mut cpu, &mut settings) {
            ui.sync_win32_depth(settings.win32_depth);
        }
        // CONFIG -SET asked for settings: they are applied as the window's
        // are, and the batch file waiting for them goes on.
        let requests = rust_dos::shell::take_settings(&mut cpu);
        if !requests.is_empty() {
            let dir = cpu.bus.config_dir.clone().unwrap_or_else(|| PathBuf::from("."));
            let home = rust_dos::hostdirs::home_dir();
            let (new, warnings) =
                crate::config::with_entries(&settings, &requests, &dir, home.as_deref());
            for warning in warnings {
                config_warning(&mut cpu, &format!("CONFIG -SET: {}", warning));
            }
            match host!().apply(&new) {
                // A change of hardware under a running program waits for
                // it to end: the log says so too, for a run without a
                // window.
                Ok(note) => {
                    if let Some(note) = note {
                        cpu.bus.log_string(&format!("[CONFIG] CONFIG -SET: {}", note));
                        osd.show(note);
                    }
                }
                Err(e) => {
                    config_warning(&mut cpu, &format!("CONFIG -SET: {}", e));
                    osd.show(e);
                }
            }
        }
        // The player's answer to what Rust-DOS may send by itself, or the
        // window closed over the question.
        if consent.asking && !ui.asks_consent() {
            consent.asking = false;
            match consent.said.take().flatten() {
                Some(answer) => {
                    if let Err(e) = host!().keep_consent(answer) {
                        config_warning(&mut cpu, &e);
                    }
                    if answer.versions == Some(true) {
                        update_check = Some(rust_dos::version_check::Check::start());
                    }
                }
                None => consent.ask_later(),
            }
        }
        // It is asked before anything goes out: as Rust-DOS starts, and as
        // a game is to be looked up.
        let waits = lookups.waits_for_consent();
        if (ask_at_start || waits) && !ui.is_open() {
            let plays = startup_game.is_some() || outside.is_some();
            let due = host!().consent_due(ask_at_start, plays, waits);
            ask_at_start = false;
            if let Some(question) = due {
                cpu.bus.log_string("[CONFIG] Asking what Rust-DOS may send by itself");
                toggle_ui!();
                ui.show_consent(question);
                consent.asking = true;
            }
        }
        // A program or a game waiting for the almanac's settings, and a
        // program that played with them and has ended.
        let (window_open, asks) = (ui.is_open(), ui.asks_almanac_settings());
        if let Some(notice) = lookups.step(&mut host!(), window_open, asks) {
            osd.show(notice);
        }
        if let Some(question) = lookups.question() {
            if ui.is_open() {
                toggle_ui!();
            }
            toggle_ui!();
            ui.show_almanac_question(question);
        } else if ui.asks_almanac_settings() && !lookups.has_question() {
            // What waited is gone.
            toggle_ui!();
        }
        // A launched game that has ended: the settings and drives before it
        // come back.
        if !ui.is_open()
            && let Some(ended) = game.take_if(|g| g.done(&cpu))
        {
            let name = ended.name.clone();
            if let Some(mut input) = autoinput.take() {
                input.stop(&mut cpu);
            }
            // After a tool of the game's, the ways to start it again.
            if ended.choose_after {
                choose = Some(ended.id.clone());
            }
            let id = ended.id.clone();
            host!().end_game(ended);
            osd.show(format!("{} has ended: your settings are back", name));
            // Its installer has ended: which program starts the game? Not
            // in a run without the setup list (above).
            let listed = setup_list
                && det.is_none()
                && !headless
                && args.debug_server.is_none();
            if listed && host!().unfinished_install(&id).is_some_and(|i| !i.is_empty()) {
                toggle_ui!();
                ui.show_unfinished(&id, &mut host!());
            }
        }
        // A program waits for the player to choose its Glide overlay.
        if let Some(question) = &cpu.bus.glide.question
            && !ui.asks_glide_file()
        {
            let mut question = question.clone();
            // Downloaded since, with the box closed.
            question.there |= question.wanted.find().is_some();
            // A window that is open, with the machine running behind it,
            // may have a list or an editor over the box.
            if ui.is_open() {
                toggle_ui!();
            }
            toggle_ui!();
            ui.show_glide_question(&question);
        } else if cpu.bus.glide.question.is_none() && ui.asks_glide_file() {
            // The program that waited is gone.
            toggle_ui!();
        }
        let ended = [cpu.bus.glide.hint.take(), cpu.bus.file_trouble.ended.take()];
        for hint in ended.into_iter().flatten() {
            osd.show_until_key(hint);
        }
        // A game whose drives are outside its folder: the window asks. With
        // --hidden nobody could answer: it starts without them, and the run
        // ends with an error if its C: or the disk it boots is among
        // them.
        if !ui.asks_consent()
            && let Some(id) = outside.take()
        {
            let asked = host!().outside_drives(&id);
            if let Some(asked) = asked.as_ref().filter(|_| args.hidden) {
                startup::tell_left_out(asked);
                let started = match asked.needed() {
                    Some(needed) => Err(format!("{} can't start without {needed}", asked.name)),
                    None => host!().launch_game(&id),
                };
                if let Err(e) = started {
                    cpu.bus.log_string(&format!("[CONFIG] {e}"));
                    return Ok(startup::start_failed(&args, &e));
                }
            } else if let Some(asked) = asked {
                if !ui.is_open() {
                    toggle_ui!();
                }
                ui.show_outside_drives(asked, true);
            }
        }
        // A game launched with ways to start it: the window offers them.
        if !ui.asks_consent()
            && let Some(id) = choose.take()
        {
            if !ui.is_open() {
                toggle_ui!();
            }
            if !ui.show_launch(&id, &host!()) {
                ui.close();
            }
        }
        if let Some(notice) = ui.take_notice() {
            osd.show(notice);
        }
        for message in host!().discs_went_in() {
            osd.show_next(message);
        }
        // What happened on the LAN.
        for notice in cpu.bus.net.take_notices() {
            cpu.bus.log_string(&format!("[LAN] {}", notice));
            osd.show(notice);
        }
        for (refused, shown) in cpu.bus.net.take_refused() {
            cpu.bus.log_string(&format!("[NET] {}", refused));
            if shown {
                osd.remark(refused);
            }
        }
        // RetroAchievements: the site's answers, what to tell the player,
        // the leaderboards being attempted, and a token to keep.
        achievements.poll();
        for notice in achievements.take_notices() {
            cpu.bus.log_string(&format!("[ACHIEVEMENTS] {}: {}", notice.title, notice.detail));
            osd.notify(notice.title, notice.detail, notice.big);
        }
        osd.set_corner(achievements.trackers());
        // A newer rust-dos, once the website has answered.
        if let Some(check) = &mut update_check {
            if let Some(version) = check.news() {
                let (title, detail) = rust_dos::version_check::notification(&version);
                cpu.bus.log_string(&format!("[VERSION] {}. {}", title, detail));
                osd.notify(title, detail, true);
            }
            if check.finished() {
                update_check = None;
            }
        }
        if let Some((username, token)) = achievements.take_new_token() {
            ui.sync_achievements(&username, &token);
            if let Err(e) = host!().keep_token(&username, &token) {
                osd.show(format!("The RetroAchievements login can't be saved: {}", e));
            }
        }
        // No cheats in hardcore mode.
        if achievements.hardcore_active() && !cpu.bus.freezes.is_empty() {
            cpu.bus.freezes.clear();
            osd.show("Hardcore mode: the frozen values are free again");
        }
        // Save states written.
        for result in state_results.try_iter() {
            if std::mem::take(&mut slot_writing) {
                osd.set_busy(None);
            }
            match result {
                Ok(message) => osd.show(message),
                Err(e) => {
                    cpu.bus.log_string(&format!("[STATE] {}", e));
                    osd.show(format!("The state can't be saved: {}", e));
                }
            }
        }
        // What was dropped onto the program's icon. Images and folders go
        // in once the startup commands have run their own lines, such as
        // the MOUNTs of [autoexec], whose drive letters they would take,
        // without waiting for a program those start: a menu that asks for
        // the CD gets it (`startup_media_waits`). What starts a program or
        // a game goes one at a time while the DOS prompt waits with no
        // batch file running, as a program dropped onto the window needs,
        // and the window is closed: the program, game or launch choice one
        // starts is waited for before the next, and so is a game that the
        // almanac is being asked about. A system booted from a disk has no
        // such prompt until the machine restarts: there each goes as a drop
        // onto the window goes then.
        if !startup::startup_media_waits(&cpu) {
            for path in std::mem::take(&mut dropped_at_start.media) {
                drop_path!(&path);
            }
        }
        if !dropped_at_start.starters.is_empty()
            && !ui.is_open()
            && look_up.is_none()
            && !cpu.almanac.looking_up
            && (cpu.bus.boot.is_some()
                || (cpu.shell_idle() && !cpu.batch.is_active() && cpu.shell_wait.is_none()))
        {
            let path = dropped_at_start.starters.remove(0);
            drop_path!(&path);
        } else if !dropped_at_start.starters.is_empty()
            && !starter_wait_told
            && !ui.is_open()
            && cpu.bus.boot.is_none()
            && !cpu.shell_idle()
        {
            // A program the startup commands started runs: say why the
            // dropped one doesn't start yet, once.
            starter_wait_told = true;
            let name = dropped_at_start.starters[0]
                .file_name()
                .map_or(String::new(), |n| n.to_string_lossy().into_owned());
            let message = format!("{name} starts when the program running ends");
            cpu.bus.log_string(&format!("[DROP] {message}"));
            osd.show_next(message);
        }
        // Processor and sound changes wait for the running program to end.
        if !ui.is_open() && cpu.shell_idle() && machine.differs(&settings) {
            for warning in machine.apply(&mut cpu, &settings) {
                config_warning(&mut cpu, &warning);
            }
        }

        // A MIDI module's ROMs, put in place while the window named their
        // folder.
        if std::mem::replace(&mut window_was_open, ui.is_open()) && !ui.is_open() {
            rust_dos::sound::look_for_module(&mut cpu, &mut machine.sound, &settings.sound);
        }

        // Update Audio
        cpu.bus.host_frames.lap(Phase::Other);
        profile::set_host(Zone::AudioPump);
        let samples = pump_audio(&mut cpu.bus, waiting);
        profile::set_host(Zone::Frontend);
        if let Some(wav) = &mut sound_recording
            && let Err(e) = wav.write(&samples)
        {
            osd.show(format!("The sound recording failed: {}", e));
            sound_recording = None;
        }
        // What a game shows on the MT-32's or Sound Canvas's display.
        if let Some(message) = cpu.bus.mpu.take_lcd_message() {
            let module = if cpu.bus.mpu.synth_name() == "sc55" { "Sound Canvas" } else { "MT-32" };
            cpu.bus.log_string(&format!("[MIDI] {} display: {}", module, message));
            osd.show(format!("{}: {}", module, message));
        }
        cpu.bus.flush_log_soon();

        // Update Cursor Blink
        if let Some(mode) = &det {
            let visible = mode.blink_visible(&cpu);
            if visible != cursor_visible {
                cursor_visible = visible;
                cpu.bus.vga.set_blink(visible);
            }
        } else if last_blink.elapsed() >= blink_interval {
            cursor_visible = !cursor_visible;
            last_blink = std::time::Instant::now();
            // Blinking characters keep the cursor's time.
            cpu.bus.vga.set_blink(cursor_visible);
        }

        cpu.bus.host_frames.lap(Phase::Other);
        // Render Frame. The expensive part (the pixel fill driven by
        // palette/planar lookups inside `render_screen`) only happens when the
        // VGA state changed since last frame. On "clean" frames we reuse
        // `cached_frame` and just overlay the cursor/mouse/recording pip.
        // The CRTC picks up the Start Address the program flipped to at the
        // vertical retraces that passed, whether or not it polled port 3DAh.
        // The 3dfx card's picture from its memory, unless the OpenGL
        // renderer draws it and nothing looks at it: screenshots,
        // recordings and overlays that mix with it. The debugger sees
        // what OpenGL drew, read back (`voodoo_picture` below).
        let voodoo_mixed = screenshot
            || recorder.is_active()
            || video_recording.is_some()
            || ui.is_open()
            || ui.overlay_shown()
            || osd.badge_shown()
            || settings.monochrome.phosphor().is_some();
        let voodoo_picture = !voodoo_gl_shown || voodoo_mixed;
        if let Some(v) = &mut cpu.bus.voodoo {
            v.set_software_picture(voodoo_picture);
        }
        profile::set_host(if cpu.bus.voodoo.is_some() {
            Zone::VoodooFrame
        } else {
            Zone::FrameCompose
        });
        display.run_toadforce(
            &mut cpu.bus,
            settings.toadforce_renderer(),
            settings.toadforce_scale,
        );
        // What the GPU was given of the program's drawing since the last
        // frame comes with the time that the machine ran, not with the
        // picture.
        let mut cards_drew = cpu.bus.host_frames.lap(Phase::Video);
        // A ToadForce's picture from the OpenGL renderer's own copy of
        // the surface shown, with nothing read back, unless something
        // looks at the frame in memory: screenshots, recordings,
        // overlays that mix with it and the debugger.
        let toadforce_memory = screenshot
            || recorder.is_active()
            || video_recording.is_some()
            || ui.is_open()
            || ui.overlay_shown()
            || osd.badge_shown()
            || dbg.wants_plain_frame()
            || settings.monochrome.phosphor().is_some();
        let toadforce_gl = display.show_toadforce(&mut cpu.bus, !toadforce_memory);
        cpu.bus.sync_display();
        cpu.bus.host_frames.lap(Phase::Video);
        let voodoo_gl =
            display.run_voodoo(&mut cpu.bus, settings.voodoo_renderer(), &settings.voodoo);
        cards_drew += cpu.bus.host_frames.lap(Phase::Video);
        if !voodoo_gl
            && !voodoo_picture
            && let Some(v) = &mut cpu.bus.voodoo
        {
            v.set_software_picture(true);
            cpu.bus.sync_display();
        }
        // While the picture in memory is wanted, a Banshee draws its 3D
        // in software. Left to the next frame, how long it goes on after
        // OpenGL shows the card would follow the host's frames, which a
        // paused machine has any number of at one emulated time.
        if det.is_some()
            && voodoo_gl
            && !voodoo_mixed
            && let Some(v) = &mut cpu.bus.voodoo
        {
            v.set_software_picture(false);
        }
        voodoo_gl_shown = voodoo_gl;
        let (width, height) = video::frame_size(&cpu.bus);
        let resized = cached_frame.resize(width, height);
        if resized {
            cpu.bus.vga.request_repaint();
            display.set_frame_size(width, height)?;
        }
        profile::set_host(Zone::VgaRender);
        let render_start = std::time::Instant::now();
        // The first frame drawn from card memory again draws all of it.
        if !toadforce_gl && std::mem::take(&mut toadforce_blank) {
            cpu.bus.vga.request_repaint();
        }
        let rendered = cpu.bus.vga.dirty;
        let changed = if toadforce_gl {
            // Card memory isn't drawn, and what a ToadForce drew stays
            // marked for the frame that is. The machine's picture is
            // one colour meanwhile, filled once, so that the cursors
            // and messages composed over it are all that differs from
            // it: those are what the window draws over the renderer's
            // picture. No cursor has the colour, so its black pixels
            // differ too.
            if resized || !std::mem::replace(&mut toadforce_blank, true) {
                cached_frame.fill([1, 2, 3, 0]);
                0..cached_frame.height as usize
            } else {
                0..0
            }
        } else if cpu.bus.vga.dirty {
            let rows = video::render_screen_rows(&mut cached_frame, &cpu.bus);
            cpu.bus.vga.clear_dirty();
            rows
        } else {
            0..0
        };
        // A ReelMagic card's film, which goes over the machine's picture.
        let film = cpu.bus.sync_film().filter(|_| !voodoo_gl && !toadforce_gl);
        let render_time = render_start.elapsed();
        profile::set_host(Zone::FrameCompose);
        // Each eye's picture, for the VFX1 worn in the headset.
        let worn = vfx1_worn.is_some();
        if let Some(eyes) = vfx1_host.eyes(&cpu.bus, &cached_frame, &settings.vfx1, worn) {
            display.show_vfx1_eyes(&eyes.left, &eyes.right, settings.vfx1.view_size as f32);
        }

        // In deterministic mode the debug server's pictures leave out the
        // messages, which come and go with the host's time. The 3dfx
        // card's picture is read back from OpenGL with whatever is drawn
        // over it (`voodoo_picture` below), and stays the one composed
        // last while the card holds it for a swap (`Scanout::held`), so
        // with a debug server no frame of it is shown with them.
        let messages = !(det.is_some() && voodoo_gl && args.debug_server.is_some());
        if !messages {
            osd.pass();
        }

        // The picture shown already, where nothing in it changed: neither
        // the machine's nor anything drawn over it. Composing it, comparing
        // it with the one shown and drawing it again would cost a weak
        // host's memory bandwidth every frame for nothing. The action
        // wheel and the on-screen keyboard are in it, so that the frame
        // after one closes erases it from a picture that stands still.
        // The machine's picture isn't drawn while a ToadForce's shows
        // from the renderer's copy, and stays marked for the frame that
        // is: the display says whether the card's changed
        // (`show_toadforce`).
        let screen_key = (
            video::overlay::cursors_key(&cpu.bus, cursor_visible),
            settings.monochrome,
            clipboard.draws(&cpu.bus),
            osd.is_empty(),
            wheel_view.is_some(),
            osk.is_open(),
            hotkey_help.is_some(),
            film,
        );
        // The monitor follows the machine: a reset is a power on, another
        // frequency a resync.
        cpu.bus.monitor_noise.enabled = settings.monitor_effects.sound();
        let now_power = (cpu.bus.power_ons, cpu.bus.vga.resyncs);
        if now_power.0 != seen_power.0 {
            power_on(&mut power, &mut cpu.bus, settings.monitor_effects);
        } else if now_power.1 != seen_power.1 {
            resync(&mut power, &mut cpu.bus, settings.monitor_effects);
        }
        seen_power = now_power;
        let power_now = std::time::Instant::now();
        let power_look = power.active(power_now).then(|| power.look(power_now)).flatten();

        let still = (!rendered || toadforce_gl)
            && power_look.is_none()
            && last_screen_key == Some(screen_key)
            && !voodoo_gl
            && !ui.is_open()
            && !ui.overlay_shown()
            && !ui.sound_viz_shown()
            && wheel_view.is_none()
            && !osk.is_open()
            && osd.is_empty()
            && !screenshot
            && !recorder.is_active()
            && sound_recording.is_none()
            && video_recording.is_none()
            && !dbg.wants_frame()
            && !display.wants_redraw();
        let output_scale = display.output_scale();
        ui.set_display(output_scale, true);
        // This frame's size: `screen` takes it only when the composition
        // below restores it, so after a change of mode it still has the
        // last one's.
        let frame_size = (width as usize, height as usize);
        // In the screen's points, which its scaling sets bigger on a
        // dense screen.
        let density = display.window().display_scale().max(0.01);
        let scale = (output_scale.0 as f32 / density, output_scale.1 as f32 / density);
        // A deterministic run's pictures, which have the overlays in them,
        // don't depend on the window: auto keeps their size there.
        let scale = if det.is_some() { (1.0, 1.0) } else { scale };
        ui.set_zoom(rust_dos::config_ui::zoom(frame_size, scale, settings.ui_scale));
        let mut composed_rows = 0..0;
        if !still {
            screen.track_overlays(settings.upscaler != video::shader::Upscaler::None);
            // Restore the affected base and overlay rows. A monochrome
            // monitor shows the cursors in its phosphor's colour, but not
            // the settings window.
            let overlay = if clipboard.draws(&cpu.bus)
                || film.is_some()
                || ui.is_open()
                || ui.overlay_shown()
                || ui.sound_viz_shown()
                || power_look.is_some()
                || wheel_view.is_some()
                || osk.is_open()
                || (messages
                    && (!osd.is_empty()
                        || hotkey_help.is_some()
                        || recorder.is_active()
                        || sound_recording.is_some()
                        || video_recording.is_some()))
            {
                0..height as usize
            } else {
                video::overlay::cursor_rows(&cached_frame, &cpu.bus, cursor_visible)
            };
            composed_rows = composition.restore(
                &mut screen,
                &cached_frame,
                changed,
                overlay,
                settings.monochrome,
            );
            // (The picture stays all there at half the size, which the
            // window may show instead, only where nothing goes over it.)
            screen.doubled &= !video::overlay::draws_cursors(&cpu.bus)
                && !clipboard.draws(&cpu.bus)
                && !ui.is_open()
                && !ui.overlay_shown()
                && !ui.sound_viz_shown()
                && power_look.is_none()
                && wheel_view.is_none()
                && !osk.is_open()
                && osd.is_empty()
                && hotkey_help.is_none()
                && !recorder.is_active()
                && sound_recording.is_none()
                && video_recording.is_none();
            if film.is_some() {
                video::film::draw(&mut screen, &cpu.bus);
            }
            video::overlay::draw_cursors(&mut screen, &cpu.bus, cursor_visible);
            video::mono::apply_rows(&mut screen, settings.monochrome, composed_rows.clone());
            if let Some(look) = &power_look {
                video::power::apply(&mut screen, look);
                screen.mark_overlay_rect(0, 0, width as usize, height as usize);
            }
            clipboard.draw(&mut screen, &cpu.bus);
            let frame_w = width as usize;

            // Screenshots and recordings show the machine alone, or with the
            // settings window and the performance overlay (`record_ui`), and
            // plain or through the CRT shader (`record_shader`). None shows the
            // messages at the top; debug clients see those as well, but not
            // the recording indicator. Animations stay plain: a GIF's 256
            // colours can't hold the shader's, and quantizing a picture the
            // window's size would hold up the machine.
            // A manual's page is captured as the game is, with or without the
            // rest of the window.
            let record_ui = settings.record_ui || ui.manual_shown();
            macro_rules! capture {
                () => {
                    // Drawing the shader's picture again and reading it back
                    // takes time, so only when a capture wants it.
                    // A manual's page, which the window draws over the
                    // picture, with the settings window.
                    let paged = if record_ui { ui.with_layer(&screen, (1.0, 1.0)) } else { None };
                    let base = paged.as_ref().unwrap_or(&screen);
                    let shaded = (settings.record_shader && (screenshot || video_recording.is_some()))
                        .then(|| display.shaded(base, &cached_frame, false))
                        .flatten();
                    let picture = shaded.as_ref().unwrap_or(base);
                    recorder.capture(base);
                    if let Some(video) = &mut video_recording {
                        let now = std::time::Instant::now();
                        let since = now.duration_since(std::mem::replace(&mut video_frame_at, now));
                        let recorded = if waiting {
                            video.record_still(picture, since.as_nanos() as u64)
                        } else {
                            video.record(picture, samples.clone(), cpu.bus.clock.now_ns())
                        };
                        if !recorded {
                            if let Some(video) = video_recording.take() {
                                match video.stop() {
                                    Ok(frames) => osd.show(format!("Video recording stopped: the file is full ({} frames)", frames)),
                                    Err(e) => osd.show(format!("The video recording failed: {}", e)),
                                }
                            }
                        }
                    }
                    if std::mem::take(&mut screenshot) {
                        // The page as sharp as the window shows it.
                        let sharp = (record_ui && shaded.is_none())
                            .then(|| ui.with_layer(&screen, display.output_scale()))
                            .flatten();
                        let picture = sharp.as_ref().unwrap_or(picture);
                        let saved = capture::capture_path(&settings.capture_dir, "screenshot", "png")
                            .and_then(|path| capture::png::save(picture, &path).map(|()| path));
                        match saved {
                            Ok(path) => osd.show(format!("Screenshot saved to {}", path.display())),
                            Err(e) => osd.show(e),
                        }
                    }
                };
            }
            // A stopped animation recording finishes writing on its own
            // thread; say so if that failed.
            if let Some(e) = recorder.finished() {
                osd.show(e);
            }
            let capturing = screenshot || recorder.is_active() || video_recording.is_some();
            if capturing && !record_ui {
                capture!();
            }
            profile::set_host(Zone::Ui);
            if ui.is_open() {
                ui.set_mixer_status(cpu.bus.mixer.muted, cpu.bus.mixer.take_peaks());
                ui.poll(&mut host!());
            }
            if ui.is_open() || ui.overlay_shown() {
                ui.set_stats(stats.view());
            }
            if ui.sound_overlay_shown() {
                ui.set_sound_view(rust_dos::audio::sound_view(&cpu.bus, web_time::Instant::now()));
            }
            if ui.is_open() || ui.overlay_shown() || ui.sound_viz_shown() {
                composition.include_overlay(0..height as usize);
                composed_rows = 0..height as usize;
            }
            ui.draw(&mut screen);
            ui.draw_overlay(&mut screen);
            if ui.sound_viz_shown() {
                ui.set_sound(&cpu.bus);
                ui.draw_sound_viz(&mut screen);
            }
            profile::set_host(Zone::FrameCompose);
            if let Some(view) = &wheel_view {
                rust_dos::config_ui::zoomed(&mut screen, ui.zoom(), |screen| {
                    rust_dos::config_ui::wheel::draw(screen, view)
                });
            }
            osk.draw(&mut screen, ui.zoom());
            if capturing && record_ui {
                capture!();
            }
            macro_rules! debug_frame {
                () => {
                    let paged = ui.with_layer(&screen, (1.0, 1.0));
                    let frame = paged.as_ref().unwrap_or(&screen);
                    if toadforce_gl && dbg.wants_shader_frame() {
                        // As the window shows it, from the renderer's
                        // copy. A stream opened since `toadforce_memory`
                        // asked gets the frame without the picture once.
                        let shaded = display.shaded(frame, &cached_frame, true);
                        dbg.capture_frame_with_shader(frame, shaded.as_ref());
                    } else if toadforce_gl {
                        // Nothing wanted the frame when `toadforce_memory`
                        // asked, so `screen` hasn't the card's picture: a
                        // stream opened since gets the next frame.
                        dbg.count_frame();
                    } else if dbg.wants_shader_frame() {
                        let shaded = display.shaded(frame, &cached_frame, true);
                        dbg.capture_frame_with_shader(frame, shaded.as_ref());
                    } else {
                        dbg.capture_frame(frame);
                    }
                };
            }
            // A deterministic run's, without the messages (`messages`).
            if det.is_some() && !voodoo_gl {
                debug_frame!();
            }
            // The list of the hotkeys, under the messages.
            if messages && hotkey_help.is_some() && !ui.is_open() {
                composition.include_overlay(0..height as usize);
                composed_rows = 0..height as usize;
                ui.draw_hotkey_help(&mut screen, settings.rewind);
            }
            if messages && !osd.is_empty() {
                composition.include_overlay(0..height as usize);
                composed_rows = 0..height as usize;
                rust_dos::config_ui::zoomed(&mut screen, ui.zoom(), |screen| osd.draw(screen));
            }
            // While OpenGL shows the 3dfx card's picture, the debugger's
            // is read back from it once it is drawn (below).
            if det.is_none() && !voodoo_gl {
                debug_frame!();
            }

            // Draw Recording Indicator
            if messages
                && (recorder.is_active() || sound_recording.is_some() || video_recording.is_some())
            {
                draw_recording_indicator(&mut screen, frame_w);
            }
        }
        cpu.bus.host_frames.lap(Phase::Video);
        // Waiting for the deadline of a frame paced to the retrace is
        // neither the frame's work nor time the CPU could have had.
        profile::set_host(Zone::FrameWait);
        let waited = pacer.wait_to_present(&cpu.bus.clock);
        cpu.bus.host_frames.lap(Phase::Wait);
        profile::set_host(Zone::FramePresent);
        if still {
            dbg.count_frame();
            // The 3D scene is drawn every frame: the viewer moves.
            display.refresh_stage();
        } else {
            display.present_rows(
                &screen,
                (voodoo_gl || toadforce_gl).then_some(&cached_frame),
                ui.layer(),
                composed_rows,
                (settings.upscaler != video::shader::Upscaler::None).then_some(&cached_frame),
            )?;
            // The frame after a power effect's last one is drawn too, which
            // erases that look from a picture that stands still.
            last_screen_key = power_look.is_none().then_some(screen_key);
            if voodoo_gl {
                // The frame counts for the debugger's fps whether or not
                // anything wants its picture.
                if !dbg.wants_frame() {
                    dbg.count_frame();
                } else {
                    // A manual's page covers the card's picture, which
                    // the window doesn't show then.
                    let card = display.voodoo_picture();
                    let paged = match card {
                        Some(_) => None,
                        None => ui.with_layer(&screen, (1.0, 1.0)),
                    };
                    let (frame, base) = match (&card, &paged) {
                        (Some(card), _) => (card, card),
                        (None, Some(paged)) => (paged, &cached_frame),
                        (None, None) => (&screen, &cached_frame),
                    };
                    let shaded = dbg
                        .wants_shader_frame()
                        .then(|| display.shaded(frame, base, true))
                        .flatten();
                    dbg.capture_frame_with_shader(frame, shaded.as_ref());
                }
            }
        }

        cpu.bus.host_frames.lap(Phase::Present);
        profile::set_host(Zone::Frontend);
        let overhead = frame_start.elapsed().saturating_sub(exec_time + waited);
        pacer.frame_took(
            &cpu.bus.clock,
            exec_time + cards_drew,
            overhead.saturating_sub(cards_drew),
        );
        let plays = game.as_ref().map(|game| game.id.as_str());
        let now = std::time::Instant::now();
        let told = game_speed.frame(plays, &settings, &machine, &mut pacer, &mut cpu.bus, now);
        if let Some((title, text)) = told {
            osd.notify(title, text, true);
        }
        if let Some(cycles) = pacer.end_cpu_frame(&mut cpu, executed, exec_time, overhead) {
            cpu.bus.set_cycles_per_ms(cycles);
        }
        let busy = frame_start.elapsed().saturating_sub(waited);
        let code = cpu.dynrec.counts();
        last_frame = Some((
            frame_start,
            rust_dos::stats::FrameTimes {
                wall: busy,
                busy,
                render: render_time,
                executed,
                translated,
                halted: idle,
                blocks: code.live_blocks,
                code_bytes: code.code_bytes,
            },
        ));
        cpu.bus.host_frames.lap(Phase::Other);
        profile::set_host(Zone::FrameWait);
        // Unpaced, a frame of a waiting machine waits for the debug
        // server's next request, or a frame at most.
        pacer.wait_for_next_frame(waiting, |frame| dbg.wait_for_request(frame));
        cpu.bus.host_frames.lap(Phase::Wait);
    }
    // Nobody plays any more, and finishing a recording or a print job can
    // take long enough for the player to be in another program.
    priority.set(false);
    game_speed.write(&mut cpu.bus);
    // A game that still plays ends with the window.
    lookups.game_left(&mut host!());
    shut_down(
        &args,
        &mut dbg,
        &mut cpu,
        &settings,
        &mut power,
        &mut display,
        &screen,
        shutdown,
        video_recording,
        sound_recording,
    )
}

/// A slot's save or load from its hotkey, waiting for the frame that
/// says "please wait" to be shown first: the slot, and whether the frame
/// has been (it runs at the next).
struct SlotJob {
    load: bool,
    slot: u8,
    shown: bool,
}

/// The emulated time between the states rewind takes.
fn rewind_interval(settings: &Settings) -> u64 {
    u64::from(settings.rewind_interval_ms) * 1_000_000
}

/// What rewind says when one state of `len` bytes takes more than
/// `rewind_memory` MB, leaving no room for a state before it. A message
/// has room for 78 characters in a line of a picture 640 pixels wide
/// (osd.rs), and this one takes 67 at most.
fn rewind_too_big_message(len: usize, rewind_memory: usize) -> String {
    format!(
        "Rewind keeps no states: one takes {} MB, Rewind memory is {} MB",
        len.div_ceil(1 << 20),
        rewind_memory
    )
}

/// What a slot's message says of the state in it: when it was saved,
/// and in which program.
fn describe_state(header: &slots::Header) -> String {
    match header.program.as_str() {
        "" => header.saved.clone(),
        program => format!("{}, {}", header.saved, program),
    }
}

/// What the on-screen message says of a new CPU speed.
fn speed_message(speed: CpuSpeed) -> String {
    match speed {
        CpuSpeed::Max => "CPU speed max".to_string(),
        CpuSpeed::Fixed(n) => format!("CPU speed {} cycles", n),
        CpuSpeed::Auto(n) if n == CpuSpeed::default().initial_cycles() => "CPU speed auto".to_string(),
        CpuSpeed::Auto(n) => format!("CPU speed auto, at least {} cycles", n),
        CpuSpeed::Range(r) => format!("CPU speed auto, {} to {} cycles", r.minimum(), r.ideal()),
    }
}

/// What happens once the machine stops: the profile is written, the
/// monitor goes off, the debug server's clients are told, and the printer's
/// page, the shared disks and the recordings are finished.
#[allow(clippy::too_many_arguments)]
fn shut_down(
    args: &Args,
    dbg: &mut debug::DebugHub,
    cpu: &mut Cpu,
    settings: &Settings,
    power: &mut video::power::PowerFx,
    display: &mut Display<'_>,
    screen: &video::Frame,
    shutdown: debug::ShutdownReason,
    video_recording: Option<VideoRecorder>,
    sound_recording: Option<WavWriter>,
) -> Result<ExitCode, String> {
    // The profile ends with the machine's last frame, before the monitor's
    // animation, which isn't the machine's work.
    if let Some(path) = &args.profile {
        match dbg.profile_write(cpu, path) {
            Ok(files) => {
                let names: Vec<String> = files.iter().map(|f| f.display().to_string()).collect();
                println!("Profile written to {}", names.join(", "));
            }
            Err(e) => eprintln!("The profile can't be written to {}: {}", path.display(), e),
        }
    }
    // The monitor goes off: the picture collapses to a dot, with a thunk.
    if settings.monitor_effects != video::power::MonitorEffects::Off {
        power_off(power, display, screen, &mut cpu.bus, settings.monitor_effects)?;
    }

    // The loops of a program still running get their summaries.
    rust_dos::win32::trace::flush(cpu);
    rust_dos::win32::trace3d::flush(cpu);
    cpu.bus.flush_log();

    // The recorded input is written, then the journal ends, and the debug
    // server's clients get what they waited for.
    dbg.finish_recording(cpu);
    dbg.shutdown(cpu, shutdown);

    // The page in the printer comes out, and the job's files are written.
    for notice in cpu.bus.finish_printing() {
        eprintln!("[PRINTER] {}", notice);
    }
    // A booted system still running: what it wrote on the host folders it
    // has as disks goes into them, but for deletions, which its caches may
    // not have finished.
    for line in cpu.bus.sync_shared(None) {
        eprintln!("[BOOT] {}", line);
    }
    // Recordings still going are finished, so their files play.
    if let Some(video) = video_recording
        && let Err(e) = video.stop()
    {
        eprintln!("The video recording failed: {}", e);
    }
    if let Some(wav) = sound_recording
        && let Err(e) = wav.finish()
    {
        eprintln!("The sound recording failed: {}", e);
    }

    Ok(ExitCode::from(shutdown.exit_code()))
}

/// The red dot in the top right corner that says something is being
/// recorded.
fn draw_recording_indicator(screen: &mut video::Frame, frame_w: usize) {
    let radius = 5;
    let center_x = frame_w - 15;
    let center_y = 15;

    for y in (center_y - radius)..=(center_y + radius) {
        for x in (center_x - radius)..=(center_x + radius) {
            let dx = x as isize - center_x as isize;
            let dy = y as isize - center_y as isize;
            if dx * dx + dy * dy <= (radius * radius) as isize {
                let idx = (y * frame_w + x) * 4;
                if idx + 2 < screen.rgba.len() {
                    screen.mark_overlay(x, y);
                    screen.rgba[idx] = 0xFF; // R
                    screen.rgba[idx + 1] = 0x00; // G
                    screen.rgba[idx + 2] = 0x00; // B
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Args, open_log_file};
    use clap::Parser;

    #[test]
    fn the_log_goes_to_the_file_log_names() {
        let path = std::env::temp_dir().join(format!("rust-dos-log-option-{}", std::process::id())).join("run.log");
        let args = Args::try_parse_from(["rust-dos", "--no-config", "--log", path.to_str().unwrap()]).unwrap();
        assert_eq!(args.log.as_deref(), Some(path.as_path()));
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, "previous run\n").unwrap();
        let mut log = open_log_file(args.log.as_deref()).unwrap().expect("log file");
        log.write_line("[DOS] this run");
        // Dropping the log flushes and closes the file, so the directory
        // can be removed on Windows.
        drop(log);
        let text = std::fs::read_to_string(&path).unwrap();
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
        assert!(text.starts_with("rust-dos "), "{text}");
        assert!(text.ends_with("[DOS] this run\n"), "{text}");
        assert!(!text.contains("previous run"), "{text}");
    }

    #[test]
    fn exit_with_parent_takes_a_pid_that_names_one_process() {
        let parse = |extra: &[&str]| {
            let mut argv = vec!["rust-dos", "--no-config"];
            argv.extend_from_slice(extra);
            Args::try_parse_from(argv).map(|a| a.exit_with_parent)
        };
        assert_eq!(parse(&[]).unwrap(), None);
        assert_eq!(parse(&["--exit-with-parent"]).unwrap(), Some(None));
        assert_eq!(parse(&["--exit-with-parent", "1234"]).unwrap(), Some(Some(1234)));
        // 0 names no process on Windows and the caller's process group to
        // kill(2); IDs past i32::MAX turn into negative pid_t values, which
        // kill(2) also takes for groups.
        assert!(parse(&["--exit-with-parent", "0"]).is_err());
        assert!(parse(&["--exit-with-parent", "2147483648"]).is_err());
        // The relay never runs the watch.
        assert!(parse(&["--exit-with-parent", "--relay", "4000"]).is_err());
    }

    #[test]
    fn a_log_file_that_cannot_be_created_is_an_error() {
        // A directory where the file should be.
        let path = std::env::temp_dir().join(format!("rust-dos-log-option-dir-{}", std::process::id()));
        std::fs::create_dir_all(&path).unwrap();
        let result = open_log_file(Some(&path));
        std::fs::remove_dir_all(&path).unwrap();
        let error = result.err().expect("an error");
        assert!(error.contains("--log"), "{error}");
    }

    /// `rust-dos run --builtin-windows` has the built-in Windows on from
    /// the start, and so does `--win32`, its name before 1.11.0, which
    /// the help leaves out.
    #[test]
    fn run_takes_builtin_windows_and_its_old_name() {
        use crate::args::Command;
        use clap::CommandFactory;
        let on = |flags: &[&str]| {
            let mut argv = vec!["rust-dos", "--no-config", "run"];
            argv.extend_from_slice(flags);
            argv.push("GAME.EXE");
            match Args::try_parse_from(argv).unwrap().command {
                Some(Command::Run(run)) => run.win32,
                other => panic!("{other:?}"),
            }
        };
        assert!(!on(&[]));
        assert!(on(&["--builtin-windows"]));
        assert!(on(&["--win32"]));
        let mut cli = Args::command();
        let help = cli.find_subcommand_mut("run").unwrap().render_long_help().to_string();
        assert!(help.contains("--builtin-windows"), "{help}");
        assert!(!help.contains("--win32"), "{help}");
    }
}
