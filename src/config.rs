//! The rust-dos configuration file: a DOSBox-style INI file with
//! `[emulator]`, `[sound]`, `[mixer]`, `[joystick]`, `[network]`,
//! `[drives]` and `[autoexec]` sections. See
//! `rust-dos.conf.example` for the format.
//!
//! Lookup order, first match wins: `--config FILE`, `./rust-dos.conf`,
//! `rust-dos.conf` next to the executable (a portable install), then
//! `rust-dos.conf` in the per-user configuration directory, where a
//! commented template is written on first start.
//!
//! One that came with a game, `./rust-dos.conf` among them, can't start
//! programs of the host, and its paths have to lie in its own folder
//! (`confine`).
//!
//! The settings window saves back into the file in use (`save`), changing
//! only the lines of the settings and drives and keeping everything else.

use crate::cpu::{CoreMode, CpuModel};
use crate::diskio::DiskSettings;
use crate::joystick::JoystickSettings;
use crate::keylayout::LayoutSetting;
use crate::mount::MountSpec;
use crate::mixer::MixerSettings;
use crate::timer::CpuSpeed;
use crate::video::adapter::Adapter;
use crate::video::composite::{CompositeEra, CompositeMode};
use crate::video::mono::Monochrome;
use crate::video::shader::{Shader, Upscaler};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

pub use rust_dos_hostdirs::{FILE_NAME, exe_dir, user_dir};
use rust_dos_hostdirs::profile_dir;
#[cfg(test)]
use rust_dos_hostdirs::user_dir_for;

mod chosen;
mod confine;
mod edit;
mod own;
mod parse;
mod portable;
pub use portable::{guest_may_set, install_key, output_text};
mod rename;
pub use rename::{rename_in_file, text_with_current_names, with_current_names};
mod settings;
mod types;

pub use chosen::{Chosen, DEFAULT, chosen_values};
pub(crate) use confine::{
    confine_but, drive_of_line, game_values, is_boot, resolved, with_whole_paths,
    without_game_keys, without_mounts,
};
pub use confine::{
    Confined, LEFT_OUT, OUTSIDE, allow_drives, confine, drives_outside, is_inside, needed_drive,
};
pub(crate) use edit::keep_package_almanac;
pub use edit::{
    DriveChange, Saving, SettingKey, autoexec_lines, change_text, changed_keys, changed_values,
    complete_text,
    load_autoexec, name_defaults, on_its_line, replace_file, save, save_autoexec, save_gamepad,
    set_keys, update_profile,
    update_text, values_text, with_autoexec, with_entries, with_gamepad, with_keys_of,
    with_named_defaults,
};
pub use own::{HostCode, host_access, host_code, host_code_notes, set_host_code};
pub use parse::{MAX_MEMSIZE, MIN_MEMSIZE, parse, parse_memsize};
pub use settings::{Memory, default_cpu, default_memsize};
pub use settings::{Settings, parse_mouse_sensitivity};

/// A setting's section, key and value (None for one without a line).
pub type SettingEntry = (&'static str, &'static str, Option<String>);

/// Every setting a configuration file can write, as `settings` has it:
/// the list saving goes through, which known_good.rs takes its settings
/// from too.
pub fn setting_entries(settings: &Settings, home: Option<&Path>) -> Vec<SettingEntry> {
    settings::entries(settings, home)
        .into_iter()
        .map(|(section, key, value)| (section.name(), key, value))
        .collect()
}
pub use types::parse_bool;
pub use types::{
    AspectRatio, DesktopDepth, DesktopSize, DosVersion, Filter, GlApi, Indeo3Dither, MidiSynth,
    Mt32Model, PauseInSettings, Renderer, SoundConfig, Win32Fonts, Win32Locale, Win32Mode,
    Win32Trace, WindowTimers, WindowsVersion,
};

/// Emulator settings for a generated built-in Windows game profile.
pub(crate) fn windows_profile_settings(
    machine: Option<&'static str>,
) -> [(&'static str, &'static str); 5] {
    [
        ("machine", machine.unwrap_or("svga_voodoo3")),
        ("cpu", "pentium_ii"),
        ("memsize", "128"),
        ("cycles", "auto"),
        ("windows_version", "98se"),
    ]
}

/// Written to the default location on first start.
pub const TEMPLATE: &str = include_str!("../rust-dos.conf.example");

/// Per-user default: `<config dir>/rust-dos/rust-dos.conf`, e.g.
/// `~/.config/rust-dos/rust-dos.conf` on Linux.
pub fn default_path() -> Option<PathBuf> {
    profile_dir().map(|d| d.join(FILE_NAME))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConfigSource {
    CommandLine,
    WorkingDir,
    ExeDir,
    UserDefault,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Located {
    Found(PathBuf, ConfigSource),
    /// Nothing found; `default` is where a template should be written.
    NotFound {
        default: Option<PathBuf>,
    },
}

/// Find the config file to use. An explicitly requested file must exist.
pub fn locate(
    cli: Option<&Path>,
    cwd: &Path,
    exe_dir: Option<&Path>,
    default: Option<PathBuf>,
) -> Result<Located, String> {
    if let Some(path) = cli {
        let path = cwd.join(path);
        if path.is_file() {
            return Ok(Located::Found(path, ConfigSource::CommandLine));
        }
        return Err(format!("Config file {} not found", path.display()));
    }
    if let Some(layout) = crate::hostdirs::portable() {
        let path = layout.data.join(FILE_NAME);
        return Ok(if path.is_file() {
            Located::Found(path, ConfigSource::ExeDir)
        } else {
            Located::NotFound { default: Some(path) }
        });
    }
    let local = cwd.join(FILE_NAME);
    if local.is_file() {
        // Started in the folder of one of the user's own files, as a
        // double click on the program starts it.
        let same = |dir: Option<&Path>| {
            dir.is_some_and(|dir| resolved(dir).is_some_and(|dir| Some(dir) == resolved(cwd)))
        };
        let source = if same(exe_dir) {
            ConfigSource::ExeDir
        } else if same(default.as_deref().and_then(Path::parent)) {
            ConfigSource::UserDefault
        } else {
            ConfigSource::WorkingDir
        };
        return Ok(Located::Found(local, source));
    }
    if let Some(dir) = exe_dir {
        let portable = dir.join(FILE_NAME);
        if portable.is_file() {
            return Ok(Located::Found(portable, ConfigSource::ExeDir));
        }
    }
    match default {
        Some(path) if path.is_file() => Ok(Located::Found(path, ConfigSource::UserDefault)),
        default => Ok(Located::NotFound { default }),
    }
}

/// The machine-wide run lock as the configuration file sets it
/// (`run_lock`): taken in another directory than the default, or not at
/// all.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RunLockSetting {
    Off,
    Dir(PathBuf),
}

/// The user's own configuration file, whatever file the settings come
/// from (`locate`): the one beside the program, or else the per-user one,
/// `default`. It may not be there yet.
pub fn own_file(exe_dir: Option<&Path>, default: Option<PathBuf>) -> Option<PathBuf> {
    if let Some(layout) = crate::hostdirs::portable() {
        return Some(layout.data.join(FILE_NAME));
    }
    let beside = exe_dir.map(|dir| dir.join(FILE_NAME));
    beside.filter(|file| file.is_file()).or(default)
}

#[derive(Debug, Default)]
pub struct Config {
    /// The file the settings came from, if any.
    pub source: Option<PathBuf>,
    /// The lines of a file that isn't the user's own that aren't used, a
    /// message for each (`confine`). They are among `warnings` too.
    pub left_out: Vec<String>,
    /// `guest_mounts=anywhere`, which counts in the user's own file.
    pub guest_mounts_anywhere: bool,
    /// The folder that this file, found in the current folder and not the
    /// user's own, has to keep to, and with it the game profiles beside it
    /// (`games::keep_profiles_to`).
    pub kept_to: Option<PathBuf>,
    /// `source` isn't the user's own file (`own_file`): one that `--config`
    /// names, or that was found in the current folder.
    pub foreign: bool,
    /// True if `source` was just created from the template.
    pub created: bool,
    /// The registry keys in the `.reg` file beside `source`, with the
    /// same name (`game.reg` for `game.conf`), which the program puts in
    /// the built-in Windows' registry when it starts, as a game
    /// profile's are when the game starts (games.rs).
    pub registry: Option<String>,
    pub scale: Option<u32>,
    /// Desktop fullscreen (`fullscreen`).
    pub fullscreen: Option<bool>,
    /// The picture's display ratio (`aspect`).
    pub aspect: Option<AspectRatio>,
    /// Show each of the machine's frames when it is due, for a display
    /// with a variable refresh rate (`vrr`).
    pub vrr: Option<bool>,
    /// How many times bigger the settings window and the overlays are
    /// drawn: 0 for auto, else 1 to 4 (`ui_scale`).
    pub ui_scale: Option<u8>,
    /// How the picture is scaled to the window (`filter`).
    pub filter: Option<Filter>,
    /// The OpenGL the window asks for first (`gl_api`).
    pub gl_api: Option<GlApi>,
    /// The CRT look (`shader`), how far its tube bends (`crt_curvature`)
    /// and how much it glows (`crt_glow`).
    pub shader: Option<Shader>,
    /// What scales the native picture 2x first (`upscaler`), and what a
    /// later `shader=xbrz`, its old spelling, says it is (`upscaler()`).
    pub upscaler: Option<Upscaler>,
    pub shader_upscaler: Option<Upscaler>,
    pub crt_curvature: Option<u16>,
    pub crt_glow: Option<u16>,
    /// A monochrome monitor's phosphor (`monochrome`).
    pub monochrome: Option<Monochrome>,
    /// The monitor's power-on, resync and power-off effects
    /// (`monitor_effects`).
    pub monitor_effects: Option<crate::video::power::MonitorEffects>,
    /// The BIOS's power-on self test before DOS (`post`).
    pub post: Option<crate::post::PostMode>,
    /// The CGA's composite monitor (`composite`, `composite_era`).
    pub composite: Option<CompositeMode>,
    pub composite_era: Option<CompositeEra>,
    /// The display adapter (`machine`).
    pub machine: Option<Adapter>,
    /// What draws the 3D cards (`renderer`). A `renderer` line takes
    /// back what the old lines before it asked for.
    pub renderer: Option<Renderer>,
    /// The old settings `renderer` stands for, read from the lines after
    /// the last `renderer` line: what draws for a 3dfx card
    /// (`voodoo_renderer`) and for a ToadForce (`toadforce_renderer`).
    /// `renderer()` puts them together.
    pub voodoo_renderer: Option<Renderer>,
    pub toadforce_renderer: Option<Renderer>,
    /// The lines that set what draws for a 3dfx card and for a ToadForce:
    /// each one's number, from 1, and its text, a `renderer` line or the
    /// card's old line (`renderer_conflict`).
    pub renderer_lines: [Option<(usize, String)>; 2],
    /// The old settings' lines, `voodoo_renderer` and
    /// `toadforce_renderer`, each one's number and text
    /// (`renderer_deprecation`).
    pub renderer_old_lines: Vec<(usize, String)>,
    /// The 3dfx card (`voodoo`), its chip (`voodoo_model`), its memory
    /// (`voodoo_memory`), at what size OpenGL draws for it
    /// (`voodoo_scale`) and with how many samples a pixel
    /// (`voodoo_msaa`), texture anisotropy (`voodoo_anisotropy`).
    pub voodoo: Option<bool>,
    pub voodoo_model: Option<crate::voodoo::Model>,
    pub voodoo_memory: Option<crate::voodoo::Board>,
    pub voodoo_texture_sampling: Option<crate::voodoo::TextureSampling>,
    pub voodoo_scale: Option<u32>,
    /// Whether the CRT look's lines follow `voodoo_scale`
    /// (`voodoo_scale_shader`).
    pub voodoo_scale_shader: Option<bool>,
    /// Whether OpenGL dithers as the card does (`voodoo_dither`).
    pub voodoo_dither: Option<bool>,
    /// Whether reads of the buffers get OpenGL's pictures of them
    /// (`voodoo_readback`).
    pub voodoo_readback_gpu: Option<bool>,
    /// What a GLIDE2X.OVL of the game's for another board gives
    /// (`voodoo_glide_file`).
    pub voodoo_glide_file: Option<crate::voodoo::overlay::GlideFile>,
    pub voodoo_msaa: Option<u32>,
    pub voodoo_anisotropy: Option<u32>,
    /// The gamma Glide applies to the guest, or off.
    pub voodoo_gamma: Option<Option<f32>>,
    /// The most frames a second a program may show, on any card
    /// (`fps_cap`, or its old name `voodoo_fps_cap`).
    pub fps_cap: Option<crate::frame_cap::Cap>,
    /// The PowerVR card (`powervr`): its chip, or None for no card; and
    /// its texture filtering (`powervr_filter`).
    pub powervr: Option<Option<crate::powervr::Chip>>,
    pub reelmagic: Option<bool>,
    pub powervr_filter: Option<crate::powervr::tsp::Filter>,
    /// The Vérité's RISC (`verite_risc`), its speed (`verite_mhz`), the
    /// dump of a board's ROM it sees (`verite_rom`) and its interrupt line
    /// (`verite_irq`).
    pub verite_risc: Option<crate::verite::Risc>,
    pub verite_mhz: Option<u32>,
    pub verite_rom: Option<PathBuf>,
    pub verite_irq: Option<u8>,
    /// The megabytes of memory a ToadForce has (`toadforce_memory`).
    pub toadforce_memory: Option<u32>,
    /// How many times the card's resolution OpenGL draws a ToadForce's
    /// picture at (`toadforce_scale`).
    pub toadforce_scale: Option<u32>,
    /// The gamma a ToadForce's picture is shown with (`toadforce_gamma`):
    /// Some(None) for off.
    pub toadforce_gamma: Option<Option<f32>>,
    /// The identity the built-in Windows reports for a ToadForce
    /// (`toadforce_identity`).
    pub toadforce_identity: Option<crate::win32::identity::ToadForceIdentity>,
    /// The VESA BIOS's modes beside the usual ones.
    pub extra_vesa_modes: Option<crate::video::vesa_setup::ExtraModes>,
    /// The megabytes of video memory it has, None for as much as the modes
    /// need (`vesa_memory`).
    pub vesa_memory: Option<Option<u32>>,
    /// Where screenshots and recordings go (`capture_dir`), and whether
    /// they show the settings window and the performance overlay
    /// (`record_ui`) and the CRT shader (`record_shader`).
    pub capture_dir: Option<PathBuf>,
    pub record_ui: Option<bool>,
    pub record_shader: Option<bool>,
    /// Emulated CPU speed (`cycles`).
    pub cycles: Option<CpuSpeed>,
    /// The frame rate `cycles=auto` aims for (`auto_fps`), or None for the
    /// display's refresh rate.
    pub auto_fps: Option<Option<u32>>,
    /// Whether `cycles=auto` gives a program that keeps an idling system
    /// (Windows) busy all the host has (`auto_busy_os`).
    pub auto_busy_os: Option<bool>,
    /// Emulated processor (`cpu`).
    pub cpu: Option<CpuModel>,
    /// What runs the programs' instructions (`core`).
    pub core: Option<CoreMode>,
    /// The FPU's adds and subtracts on doubles (`fpu=fast`), not exact.
    pub fpu_fast: Option<bool>,
    /// RAM in MB (`memsize`).
    pub memsize: Option<usize>,
    /// Expanded memory (`ems`).
    pub ems: Option<bool>,
    /// Upper memory blocks (`umb`).
    pub umb: Option<bool>,
    /// The DPMI host (`dpmi`).
    pub dpmi: Option<bool>,
    /// The built-in Windows (`builtin_windows`).
    pub win32: Option<Win32Mode>,
    /// A host folder of Win32 DLLs programs may load as guest code
    /// (`windows_dll_folder`), and the built-in DLLs they replace
    /// (`windows_replaced_dlls`).
    pub win32_dlls: Option<PathBuf>,
    pub win32_dlls_replace: Option<Vec<String>>,
    /// The version of Windows it is (`windows_version`).
    pub win32_version: Option<WindowsVersion>,
    /// The depth of its desktop (`windows_color_depth`).
    pub win32_depth: Option<DesktopDepth>,
    /// The size of its desktop (`windows_resolution`): `Some(None)` for
    /// `auto`, the version's, which a game profile sets over a size the
    /// configuration file has.
    pub win32_desktop: Option<Option<DesktopSize>>,
    /// Its system locale (`windows_locale`).
    pub win32_locale: Option<Win32Locale>,
    /// Where it reads the outlines of its TrueType faces (`windows_fonts`).
    pub win32_fonts: Option<Win32Fonts>,
    /// How its Indeo 3 codec dithers to 8 bits (`windows_indeo3_dither`).
    pub win32_indeo3_dither: Option<Indeo3Dither>,
    /// Which of its functions' calls the log gets (`windows_call_log`).
    pub win32_trace: Option<Win32Trace>,
    /// The compatibility shims every program gets (`windows_shims`).
    pub win32_shims: Option<crate::win32::shims::Shims>,
    /// When its window timers come (`window_timers`).
    pub window_timers: Option<WindowTimers>,
    /// DOS's tables packed low, as DOS=HIGH has them (`dos_high`).
    pub dos_high: Option<bool>,
    /// The DOS version programs are told (`dos_version`).
    pub dos_version: Option<DosVersion>,
    /// DOS's console takes ANSI.SYS's escape sequences (`ansi_sys`).
    pub ansi_sys: Option<bool>,
    /// A booted system's hard disks on the IDE channels (`ide_hard_disks`).
    pub ide_hard_disks: Option<bool>,
    /// A booted system has a CD-ROM drive with no disc in it (`boot_cdrom`).
    pub boot_cdrom: Option<bool>,
    /// A booted system's floppy disk controller (`floppy_controller`).
    pub floppy_controller: Option<bool>,
    /// The keyboard layout (`keyboard_layout`).
    pub keyboard_layout: Option<LayoutSetting>,
    /// The mouse captured by itself (`mouse_autocapture`).
    pub mouse_autocapture: Option<bool>,
    /// The captured mouse's motion multiplier (`mouse_sensitivity`).
    pub mouse_sensitivity: Option<f64>,
    /// The messages that say the mouse was captured or let go
    /// (`mouse_capture_messages`).
    pub mouse_capture_messages: Option<bool>,
    /// The right button held still opening the settings window
    /// (`mouse_menu_hold`).
    pub mouse_menu_hold: Option<bool>,
    /// Select and Start held together opening the settings window
    /// (`pad_menu_hold`).
    pub pad_menu_hold: Option<bool>,
    /// Select and R held together opening the on-screen keyboard
    /// (`pad_keyboard_hold`).
    pub pad_keyboard_hold: Option<bool>,
    /// The machine pausing while the settings window is open
    /// (`pause_in_settings`).
    pub pause_in_settings: Option<PauseInSettings>,
    /// When the emulator runs above normal priority on Windows
    /// (`priority`).
    pub priority: Option<crate::priority::Priority>,
    /// Whether the settings window opens at what a setup typed at the
    /// prompt installed in the built-in Windows (`open_games_after_setup`).
    pub win32_setup_list: Option<bool>,
    /// The check for a newer rust-dos at startup (`version_check`).
    pub version_check: Option<crate::version_check::Setting>,
    /// The machine-wide run lock (`run_lock`).
    pub run_lock: Option<RunLockSetting>,
    /// Whether a start looks the game up in the almanac
    /// (`almanac_auto_lookup`, almanac_note.rs).
    pub almanac: Option<crate::almanac_note::Setting>,
    /// The setting it replaces, `almanac_auto`: the settings window wrote
    /// its `false` into every file it saved, so only `true` counts, but in
    /// a package (`keep_package_almanac`).
    pub almanac_auto: Option<bool>,
    /// Rewind (`rewind`), the memory its states may take in MB
    /// (`rewind_memory`), and the emulated time between its states in
    /// ms (`rewind_interval`, given in seconds).
    pub rewind: Option<bool>,
    pub rewind_memory: Option<usize>,
    pub rewind_interval: Option<u32>,
    /// Busy-wait loops skipped (`idle_skip`), and Windows' idle calls
    /// waiting for the next event (`idle_hint`).
    pub idle_skip: Option<bool>,
    pub idle_hint: Option<bool>,
    /// Fixes for particular games (`game_fixes`), the only ones allowed
    /// when its value is a list of names (`none`: an empty one), and the
    /// ones left out by name (`game_fixes_off`). A `game_fixes` line sets
    /// both of the first two, so the last one wins whole.
    pub game_fixes: Option<bool>,
    pub game_fixes_only: Option<Vec<String>>,
    pub game_fixes_off: Option<Vec<String>>,
    /// Leave out the known wrappers beside a game (`bypass_wrappers`,
    /// wrappers.rs).
    pub bypass_wrappers: Option<bool>,
    /// The notice of a known-good configuration as a game starts
    /// (`known_good_notice`, metadata.rs).
    pub known_good_notice: Option<bool>,
    /// `[sound]`: the Sound Blaster (None: `sbtype=none`), the FM chip,
    /// the Gravis Ultrasound, and the MPU-401's synthesizer.
    pub sound: SoundConfig,
    /// How fast the disks are (`[emulator]`) and the noises they make
    /// (`[sound]`).
    pub disk: DiskSettings,
    /// `[mixer]`: the volumes of the sound sources.
    pub mixer: MixerSettings,
    /// `[mixer]`'s `audio_output`: what plays the sound.
    pub audio_output: crate::audio::OutputChoice,
    /// `[mixer]`'s `blocksize` and `prebuffer`: the sound waiting for the
    /// host's sound device.
    pub audio_buffer: crate::audio::AudioBuffer,
    /// `[joystick]`: what the game port has plugged in.
    pub joystick: JoystickSettings,
    /// `[network]`: the IPX driver and the LAN.
    pub network: crate::net::NetSettings,
    /// `[serial]`: the serial ports.
    pub serial: crate::serial::SerialSettings,
    /// `[printer]`: the printer on LPT1.
    pub printer: crate::printer::PrinterSettings,
    /// `[achievements]`: RetroAchievements.
    pub achievements: crate::achievements::AchievementSettings,
    /// `[shell]`: the prompt's suggestions, colours and history.
    pub shell: crate::cmdline::settings::ShellSettings,
    /// `[vr]`: the picture in a 3D scene.
    pub vr: crate::vr::VrSettings,
    /// `[vfx1]`: the Forte VFX1 headset.
    pub vfx1: crate::vfx1::Vfx1Settings,
    /// `[hotkeys]`: the emulator's keys.
    pub hotkeys: crate::hotkeys::HotkeySettings,
    /// `[drives]` entries in file order, at most one per drive.
    pub drives: Vec<MountSpec>,
    /// `[drives]` has `C=` with nothing after it: C: starts empty, where
    /// it is the current folder without a line.
    pub empty_c: bool,
    /// `[autoexec]` command lines in file order.
    pub autoexec: Vec<String>,
    /// A game profile's name (`[game]`, see games.rs).
    pub game_name: Option<String>,
    /// Portable machine settings shared with an external launcher.
    pub game_launcher: Option<PathBuf>,
    /// The year a game profile's game came out (`[game]`'s `year`), told
    /// to the almanac with its reports.
    pub game_year: Option<i32>,
    /// Who published it (`[game]`'s `publisher`), for the almanac too.
    pub game_publisher: Option<String>,
    /// The player's notes on how it plays (`[game]`'s `notes`), sent
    /// with the almanac reports.
    pub game_notes: Option<String>,
    /// The profile's own UUID (`[game]`'s `uuid`): the almanac replaces
    /// the report sent with it before rather than adding one.
    pub game_uuid: Option<String>,
    /// The version of the game RetroAchievements knows (`[game]`'s
    /// `achievements`): its hash, or its zip or DOSZ archive.
    pub game_achievements: Option<String>,
    /// Whether a game profile's drives keep its changes apart, in a folder
    /// of its own (`[game]`'s `overlay`, see games.rs).
    pub game_overlay: bool,
    /// A game profile's manuals and extras, as `[game]`'s `manual=` lines
    /// have them (`manuals::Manual::parse`).
    pub game_manuals: Vec<String>,
    /// What a profile made from a package was made from, fingerprinted
    /// (`[game]`'s `source`, see `games::add_package`).
    pub game_source: Option<String>,
    /// `game_source` again, once the profile's host paths were looked at
    /// (`[game]`'s `checked`). One made from a package by an older version
    /// is without it, and is looked at each time it starts
    /// (`games::prepare`). A package can't give it for its profile, as it
    /// can't know its own fingerprint. One made from a DOSBox
    /// configuration or another profile, which has no `source`, has
    /// `checked=true`.
    pub game_checked: Option<String>,
    /// The images in other folders that the drives' images were over then
    /// (`[game]`'s `parents`): a drive over any other is left out
    /// (`games::far_files`).
    pub game_parents: Vec<PathBuf>,
    /// The keys a game's profile presses as it starts (`[game]`'s `input`,
    /// autoinput.rs).
    pub game_input: Option<String>,
    /// Whether the game's package has launch configurations to choose
    /// from as it starts (`[game]`'s `variants`).
    pub game_variants: bool,
    /// The operating system a game's package runs in (`[game]`'s `os`,
    /// see `games::add_package_in`).
    pub game_os: Option<String>,
    /// A game profile's `[gamepad]` lines, as written (padmap.rs reads
    /// them).
    pub game_pad: Vec<(String, String)>,
    /// A game profile's `[touch]` settings.
    pub game_touch: crate::touch::Touch,
    /// Which Windows a game profile runs in (`[game]`'s `windows`, see
    /// games.rs): `builtin` or `image`.
    pub game_windows: Option<String>,
    /// A game profile's `[install]` lines, keys lowercased (install.rs
    /// reads them).
    pub game_install: Vec<(String, String)>,
    /// The `[launch]` section (launch.rs), whose commands are at the end
    /// of `autoexec`.
    pub launch: Option<crate::launch::Launch>,
    /// In place of `launch`, a `[launch]` that names an installer and no
    /// game yet, whose commands are there too.
    pub installs: Option<crate::launch::Launch>,
    /// Problems worth telling the user about; none of them are fatal.
    pub warnings: Vec<String>,
    /// The settings that lines set to a value, and those that a line says
    /// are at their default (chosen.rs).
    pub(crate) named: std::collections::BTreeSet<SettingKey>,
    pub(crate) defaults: std::collections::BTreeSet<SettingKey>,
    /// The cards that the lines ask for and another one leaves no room for
    /// (`SoundConfig::check`): the settings have them off, which is an
    /// AdLib Gold's default.
    pub(crate) no_room: std::collections::BTreeSet<SettingKey>,
    /// Problems that keep the configuration from being used: rust-dos
    /// doesn't start with a configuration file that has one, nor launch a
    /// game whose profile has one.
    pub errors: Vec<String>,
}

impl Config {
    pub fn drive(&self, drive: u8) -> Option<&MountSpec> {
        self.drives.iter().find(|spec| spec.drive == drive)
    }

    /// The processor: `cpu`, or the default for the display adapter
    /// (`default_cpu`).
    pub fn cpu_model(&self) -> crate::cpu::CpuModel {
        let machine = self.machine.unwrap_or(Settings::default().machine);
        self.cpu.unwrap_or_else(|| default_cpu(machine))
    }

    /// What `renderer` and the old lines after it ask for together
    /// (`Renderer::of_cards`), in this text alone; None when no line sets
    /// any of them, or when they ask for two renderers
    /// (`renderer_conflict`). A card without an old line after the last
    /// `renderer` line takes that line's value, and one old line with no
    /// `renderer` line before it, or `renderer=auto`, gives its own value:
    /// `auto` asks for each card's default, as no line does.
    ///
    /// Text read over other settings, a game profile's or a CONFIG -SET's,
    /// is a layer of its own: the value it gives replaces theirs for both
    /// cards, and without a line it keeps theirs (`renderer_over`). Its
    /// old lines are never put together with the lines below it.
    pub fn renderer(&self) -> Option<Renderer> {
        let base = self.renderer.filter(|&renderer| renderer != Renderer::Auto);
        let voodoo = self.voodoo_renderer.or(base);
        let toadforce = self.toadforce_renderer.or(base);
        match (voodoo, toadforce) {
            // `renderer=software` with a `toadforce_renderer=auto` line
            // after it asks for software, which `auto` agrees with. Only
            // two old lines are the pair an earlier settings window wrote
            // by default, which `of_cards` reads as `auto`.
            (Some(Renderer::Software), Some(Renderer::Auto)) if self.voodoo_renderer.is_none() => {
                Some(Renderer::Software)
            }
            (Some(voodoo), Some(toadforce)) => Renderer::of_cards(voodoo, toadforce),
            (one, other) => one.or(other).or(self.renderer),
        }
    }

    /// The renderer of this text read as a layer over settings whose
    /// renderer is `below`: its own value (`renderer`), or `below` when it
    /// has no line for it.
    pub fn renderer_over(&self, below: Renderer) -> Renderer {
        let below = if self.says_default("emulator", "renderer") {
            Renderer::default()
        } else {
            below
        };
        self.renderer().unwrap_or(below)
    }

    /// Whether a line says that `key` of `section` is at its default.
    pub fn says_default(&self, section: &str, key: &str) -> bool {
        self.defaults.iter().any(|&(s, k)| s == section && k == key)
    }

    /// The error for lines that ask for two renderers, the 3dfx cards on
    /// OpenGL and the ToadForce in software, which no `renderer` value
    /// stands for; None when they don't. `name` names a line by its
    /// number (`renderer_lines`).
    pub fn renderer_conflict(&self, name: impl Fn(usize) -> String) -> Option<String> {
        let old = self.voodoo_renderer.is_some() || self.toadforce_renderer.is_some();
        if !old || self.renderer().is_some() {
            return None;
        }
        let line = |at: &Option<(usize, String)>| match at {
            Some((number, text)) => format!("{} ({})", name(*number), text),
            None => "the default".to_string(),
        };
        Some(format!(
            "{} and {} ask for two renderers, the 3dfx cards on OpenGL and the ToadForce in \
             software; write one renderer line in their place: renderer=opengl or \
             renderer=software, for both cards",
            line(&self.renderer_lines[0]),
            line(&self.renderer_lines[1]),
        ))
    }

    /// The warning for the old settings' lines (`renderer_old_lines`),
    /// which name the value they ask for as `value`; None without any.
    pub fn renderer_deprecation(&self, value: Renderer) -> Option<String> {
        if self.renderer_old_lines.is_empty() {
            return None;
        }
        let lines: Vec<String> = self
            .renderer_old_lines
            .iter()
            .map(|(number, text)| format!("line {number} ({text})"))
            .collect();
        Some(format!(
            "{}: voodoo_renderer and toadforce_renderer are deprecated and will stop working in \
             a future version; replace them with one line renderer={}",
            lines.join(", "),
            value.name()
        ))
    }

    /// The warnings of a file's text read over other settings: its own
    /// (`self`, the text parsed alone) by its own line numbers, and those
    /// about settings together, such as more memory than the processor
    /// takes, from the text read after theirs (`layered`), unless the
    /// settings below give them without it (`below`). A warning of the
    /// text alone about settings together may not hold over the settings
    /// below, and one of the layered text by a line number names a line
    /// of no file.
    pub fn warnings_over(&self, layered: &Config, below: &Config) -> Vec<String> {
        let by_line = |w: &&String| w.starts_with("line ");
        let mut warnings: Vec<String> = self.warnings.iter().filter(by_line).cloned().collect();
        let together = layered.warnings.iter().filter(|w| !by_line(w));
        warnings.extend(together.filter(|w| !below.warnings.contains(w)).cloned());
        warnings
    }
}

impl Config {
    /// The upscaler of the last line that sets it. `shader=xbrz`, from
    /// when xBRZ was a look, sets it too, for as long as no later `shader`
    /// line names another look. That is within one text: what a game's
    /// profile is read over has the upscaler in a line of its own
    /// (`settings::entries`), which a look in the profile leaves alone.
    pub fn upscaler(&self) -> Option<Upscaler> {
        self.shader_upscaler.or(self.upscaler)
    }
}

/// The old settings `renderer` of `[emulator]` took the place of, one
/// for each card. Their lines are still read; the settings window writes
/// a `renderer` line in their place (`edit::set_key`).
pub const RENDERER_OLD_NAMES: [&str; 2] = ["voodoo_renderer", "toadforce_renderer"];

/// Settings that were renamed: section, old name and current name. A
/// file's line under the old name still sets the setting, and the line
/// takes the current name when the settings window writes it. With lines
/// under both names, the last line sets it, as with two lines of one
/// name.
///
/// The `win32` names went in 1.11.0: they read as if the settings were
/// only for 32-bit programs, while they set up the built-in Windows for
/// its 16-bit programs too. `almanac` was the name in development builds
/// of 1.11.1 only, and doesn't count beside the new name
/// (`rename::overridden_almanac`).
pub const OLD_NAMES: [(&str, &str, &str); 14] = [
    ("emulator", "voodoo_fps_cap", "fps_cap"),
    ("emulator", "win32", "builtin_windows"),
    ("emulator", "win32_version", "windows_version"),
    ("emulator", "win32_depth", "windows_color_depth"),
    ("emulator", "win32_desktop", "windows_resolution"),
    ("emulator", "win32_locale", "windows_locale"),
    ("emulator", "win32_shims", "windows_shims"),
    ("emulator", "win32_dlls", "windows_dll_folder"),
    ("emulator", "win32_dlls_replace", "windows_replaced_dlls"),
    ("emulator", "win32_fonts", "windows_fonts"),
    ("emulator", "win32_indeo3_dither", "windows_indeo3_dither"),
    ("emulator", "win32_setup_list", "open_games_after_setup"),
    ("emulator", "win32_trace", "windows_call_log"),
    ("emulator", "almanac", "almanac_auto_lookup"),
];

/// The current name of the setting `key` (in lower case) of `section`.
fn current_name(section: Section, key: &str) -> &str {
    OLD_NAMES
        .iter()
        .find(|&&(s, old, _)| s == section.name() && old == key)
        .map_or(key, |&(_, _, new)| new)
}

/// The current name of the setting `key` of the section named `section`,
/// in any case, as a report or a recommendation may name it.
pub fn renamed<'a>(section: &str, key: &'a str) -> &'a str {
    OLD_NAMES
        .iter()
        .find(|&&(s, old, _)| s.eq_ignore_ascii_case(section) && old.eq_ignore_ascii_case(key))
        .map_or(key, |&(_, _, new)| new)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Section {
    None,
    Emulator,
    Sound,
    Mixer,
    Joystick,
    Network,
    Serial,
    /// The modem's numbers of bulletin boards (serial/phonebook.rs).
    Phonebook,
    Printer,
    Achievements,
    Shell,
    Vr,
    Vfx1,
    Hotkeys,
    Drives,
    Autoexec,
    /// A game profile's (games.rs).
    Game,
    /// A game profile's gamepad mapping (padmap.rs).
    Gamepad,
    /// A game profile's settings for a touchscreen (touch.rs).
    Touch,
    /// A game profile's installer archives (install.rs).
    Install,
    /// The game's program and installer (launch.rs).
    Launch,
    /// What a game profile keeps of the almanac's answers
    /// (almanac_note.rs), which no setting comes from.
    Almanac,
    Unknown,
}

impl Section {
    fn parse(name: &str) -> Self {
        match name.trim().to_ascii_lowercase().as_str() {
            "emulator" => Section::Emulator,
            "sound" => Section::Sound,
            "mixer" => Section::Mixer,
            "joystick" => Section::Joystick,
            "network" => Section::Network,
            "serial" => Section::Serial,
            "phonebook" => Section::Phonebook,
            "printer" => Section::Printer,
            "achievements" => Section::Achievements,
            "shell" => Section::Shell,
            "vr" => Section::Vr,
            "vfx1" => Section::Vfx1,
            "hotkeys" => Section::Hotkeys,
            "drives" => Section::Drives,
            "autoexec" => Section::Autoexec,
            "game" => Section::Game,
            "gamepad" => Section::Gamepad,
            "touch" => Section::Touch,
            "install" => Section::Install,
            "launch" => Section::Launch,
            "almanac" => Section::Almanac,
            _ => Section::Unknown,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Section::Emulator => "emulator",
            Section::Sound => "sound",
            Section::Mixer => "mixer",
            Section::Joystick => "joystick",
            Section::Network => "network",
            Section::Serial => "serial",
            Section::Phonebook => "phonebook",
            Section::Printer => "printer",
            Section::Achievements => "achievements",
            Section::Shell => "shell",
            Section::Vr => "vr",
            Section::Vfx1 => "vfx1",
            Section::Hotkeys => "hotkeys",
            Section::Drives => "drives",
            Section::Autoexec => "autoexec",
            Section::Game => "game",
            Section::Gamepad => "gamepad",
            Section::Touch => "touch",
            Section::Install => "install",
            Section::Launch => "launch",
            Section::Almanac => "almanac",
            Section::None | Section::Unknown => "",
        }
    }
}


/// Every setting as the file writes it: its section's name, its key and
/// its value, or None for one that is not set.
pub fn values(
    settings: &Settings,
    home: Option<&Path>,
) -> Vec<(&'static str, &'static str, Option<String>)> {
    settings::entries(settings, home)
        .into_iter()
        .map(|(section, key, value)| (section.name(), key, value))
        .collect()
}

/// Write the commented template to `path`, creating parent directories.
/// Never overwrites an existing file.
pub fn write_template(path: &Path) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut file = OpenOptions::new().write(true).create_new(true).open(path)?;
    file.write_all(TEMPLATE.as_bytes())
}

/// Locate, read and parse the configuration. A missing or unreadable
/// `--config` file is an error, and so is a file with lines that
/// contradict each other (`Config::errors`); everything else degrades to
/// warnings.
pub fn load(
    cli: Option<&Path>,
    cwd: &Path,
    exe_dir: Option<&Path>,
    default: Option<PathBuf>,
    home: Option<&Path>,
) -> Result<Config, String> {
    let own = own_file(exe_dir, default.clone());
    let (path, source) = match locate(cli, cwd, exe_dir, default)? {
        Located::Found(path, source) => (path, source),
        Located::NotFound { default: None } => return Ok(Config::default()),
        Located::NotFound {
            default: Some(path),
        } => {
            return Ok(match write_template(&path) {
                Ok(()) => {
                    let mut config = Config {
                        created: true,
                        ..parse(TEMPLATE, cwd, home)
                    };
                    // A rust-dos.reg may be there before the file is.
                    config.registry = registry_beside(&path, &mut config.warnings);
                    config.source = Some(path);
                    config
                }
                Err(e) => Config {
                    warnings: vec![format!("could not create {}: {}", path.display(), e)],
                    ..Config::default()
                },
            });
        }
    };

    // A line under a setting's old name gets the current one in the file,
    // where it can be written.
    rename_in_file(&path);
    // A DOSBox configuration is often in code page 437 (`decode_cp437`).
    let text = match fs::read(&path) {
        Ok(bytes) => crate::dosstr::decode_cp437(&bytes),
        Err(e) => {
            let msg = format!("cannot read {}: {}", path.display(), e);
            if source == ConfigSource::CommandLine {
                return Err(msg);
            }
            return Ok(Config {
                warnings: vec![msg],
                ..Config::default()
            });
        }
    };

    let absolute = std::path::absolute(&path).unwrap_or_else(|_| path.clone());
    let base_dir = absolute.parent().unwrap_or(cwd);
    let foreign = own.as_deref().and_then(resolved) != resolved(&path);
    let mut left_out = Vec::new();
    let mut text = text;
    let mut kept_to = None;
    if foreign {
        left_out = host_code_notes(&text);
    }
    if foreign && source == ConfigSource::WorkingDir {
        let confined = confine(&text, base_dir, base_dir, &[], home);
        text = confined.text;
        let allow = format!("(start with --config {FILE_NAME} to use it)");
        left_out.extend(confined.notes.into_iter().map(|note| format!("{note} {allow}")));
        kept_to = Some(base_dir.to_path_buf());
    }
    let mut config = parse(&text, base_dir, home).as_main("");
    if !config.errors.is_empty() {
        let errors: Vec<String> =
            config.errors.iter().map(|e| format!("{}: {}", path.display(), e)).collect();
        return Err(errors.join("\n"));
    }
    config.warnings = config
        .warnings
        .into_iter()
        .map(|w| format!("{}: {}", path.display(), w))
        .collect();
    config.warnings.extend(left_out.iter().map(|note| format!("{}: {note}", path.display())));
    config.left_out = left_out;
    config.kept_to = kept_to;
    config.foreign = foreign;
    if foreign && own::given_host_access(&text) == Some(true) {
        let place = own.map_or("your own configuration file".to_string(), |own| own.display().to_string());
        config.warnings.push(format!("{}: hostaccess is read only from {place}", path.display()));
    }
    config.registry = registry_beside(&path, &mut config.warnings);
    config.source = Some(path);
    Ok(config)
}

/// The `.reg` file beside the configuration file `path`, with its name
/// (`game.reg` for `game.conf`).
pub fn registry_path(path: &Path) -> PathBuf {
    path.with_extension("reg")
}

/// The text of the `.reg` file beside the configuration file `path`
/// (`registry_path`), if there is one. One that is there but can't be
/// read is a warning in `warnings`, so the keys aren't left out unsaid.
pub fn registry_beside(path: &Path, warnings: &mut Vec<String>) -> Option<String> {
    let file = registry_path(path);
    // Through a frontend's file system too, where the core's content is.
    match crate::hostfs::read(&file) {
        Ok(bytes) => Some(crate::dosstr::from_bytes(&bytes)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => {
            warnings.push(format!("cannot read {}: {}", file.display(), e));
            None
        }
    }
}

#[cfg(test)]
mod tests;
