//! Picking and typing setting values: the value tables and helpers, and
//! `Item`'s choices, steps and text entry.

use super::Frontend;
use super::item::Item;
use crate::config::{AspectRatio, MidiSynth, Settings};
use crate::cpu::{CoreMode, CpuModel};
use crate::disk::{DriveInfo, DriveKind};
use crate::diskio::{DiskSpeed, NoiseMode};
use crate::frame_cap::Cap;
use crate::joystick::{JoystickType, MAX_DEADZONE};
use crate::mixer::{ChorusPreset, DEFAULT_MIX, MAX_LEVEL, MAX_MIX, ReverbPreset};
use crate::mount::expand_host_path;
use crate::sb::SbModel;
use crate::timer::CpuSpeed;
use crate::video::shader::{CrtSettings, MAX_AMOUNT, parse_amount};
use std::path::Path;

/// The display card's True Color depth as a `windows_color_depth` value: 24
/// bits on an S3 ViRGE, 32 on the others (`Adapter::true_color_bits`).
fn card_true_color(s: &Settings) -> crate::config::DesktopDepth {
    use crate::config::DesktopDepth;
    match s.machine.true_color_bits() {
        24 => DesktopDepth::TrueColor24,
        _ => DesktopDepth::TrueColor32,
    }
}

/// The `windows_color_depth` the Windows color depth row shows: a True
/// Color depth the card lacks is the card's own, as the built-in Windows
/// gives it.
pub(super) fn win32_depth_shown(s: &Settings) -> crate::config::DesktopDepth {
    use crate::config::DesktopDepth;
    match s.win32_depth {
        DesktopDepth::TrueColor24 | DesktopDepth::TrueColor32 => card_true_color(s),
        depth => depth,
    }
}

/// The value `dir` steps away from `current` in `values`, wrapping around.
pub(super) fn cycle<T: PartialEq + Clone>(values: &[T], current: &T, dir: isize) -> T {
    let at = match values.iter().position(|v| v == current) {
        Some(i) => i as isize,
        None if dir > 0 => -1,
        None => 0,
    };
    values[(at + dir).rem_euclid(values.len() as isize) as usize].clone()
}

/// The frame rate caps to pick from: auto, none, the rates games ran at
/// and that divide common refresh rates evenly, and the rates of faster
/// displays.
const FPS_CAPS: [Cap; 17] = [
    Cap::Auto,
    Cap::Off,
    Cap::Fps(20),
    Cap::Fps(24),
    Cap::Fps(25),
    Cap::Fps(30),
    Cap::Fps(35),
    Cap::Fps(40),
    Cap::Fps(45),
    Cap::Fps(48),
    Cap::Fps(50),
    Cap::Fps(60),
    Cap::Fps(72),
    Cap::Fps(75),
    Cap::Fps(120),
    Cap::Fps(144),
    Cap::Fps(240),
];

/// The 3dfx gammas to pick from: none, then 0.1 to 2.0 in steps of 0.1.
fn gammas() -> impl Iterator<Item = Option<f32>> {
    std::iter::once(None).chain((1..=20).map(|tenths| Some(tenths as f32 / 10.0)))
}

/// A `blocksize` with the time it plays for, and whether it is the default.
pub(super) fn describe_blocksize(frames: u16) -> String {
    let default = if frames == crate::audio::AudioBuffer::default().blocksize { ", default" } else { "" };
    let ms = crate::audio::AudioBuffer::millis(frames as usize);
    format!("{} frames ({:.1} ms{})", frames, ms, default)
}

/// `s` with each of `values` put in by `set`, in turn.
fn each<T>(s: &Settings, values: impl IntoIterator<Item = T>, set: impl Fn(&mut Settings, T)) -> Vec<Settings> {
    values
        .into_iter()
        .map(|value| {
            let mut s = s.clone();
            set(&mut s, value);
            s
        })
        .collect()
}

/// The next of the ascending `values` above (or below) `current`.
fn step_number<T: PartialOrd + Copy>(values: &[T], current: T, dir: isize) -> T {
    if dir > 0 {
        values.iter().copied().find(|&v| v > current).unwrap_or(current)
    } else {
        values.iter().rev().copied().find(|&v| v < current).unwrap_or(current)
    }
}

/// The speeds the slider steps through; after the fixed ones, max and then
/// auto.
const CYCLES: [u32; 9] = [1000, 3000, 5000, 10_000, 20_000, 50_000, 100_000, CYCLES_MAX, CYCLES_AUTO];
const CYCLES_MAX: u32 = u32::MAX - 1;
const CYCLES_AUTO: u32 = u32::MAX;
/// The frame rates auto speed's target steps through: auto (the
/// display's refresh rate), then rates games cap themselves at and common
/// refresh rates.
const AUTO_FPS: [u32; 13] = [AUTO_FPS_AUTO, 20, 24, 25, 30, 35, 40, 50, 60, 70, 75, 120, 144];
const AUTO_FPS_AUTO: u32 = 0;
const REWIND_MEMORY: [usize; 7] = [64, 128, 256, 512, 1024, 2048, 4096];
/// The emulated time between rewind's states, in ms.
const REWIND_INTERVAL: [u32; 4] = [500, 1000, 2000, 5000];

/// The memory sizes the slider steps through, as far as the CPU takes
/// (`CpuModel::max_memsize`).
const MEMSIZES: [usize; 16] = [2, 4, 8, 12, 16, 20, 24, 32, 48, 64, 96, 128, 192, 256, 384, 512];

/// The deadzone's slider: a square for every 5%.
pub(super) const DEADZONE_UNIT: u16 = 5;

/// The memory sizes up to what `cpu` takes.
fn memsizes(cpu: CpuModel) -> impl DoubleEndedIterator<Item = usize> + Clone {
    MEMSIZES.into_iter().filter(move |&mb| mb <= cpu.max_memsize())
}

/// The memory's slider: a square for every step above the least, and
/// "(auto)" while `memsize` isn't set and the size is the default
/// (`config::default_memsize`).
pub(super) fn memsize_bar(s: &Settings) -> String {
    let (mb, steps) = (s.memory_mb(), memsizes(s.cpu_model()));
    let (full, cells) = (steps.clone().filter(|&m| m <= mb).count().saturating_sub(1), steps.count() - 1);
    // Short enough for the row with the 15 squares of a CPU that takes
    // 512 MB: a longer value is shortened in the middle of the squares.
    let default = if s.memsize.is_none() { " (auto)" } else { "" };
    format!("{:>3} MB {}{}{}", mb, "■".repeat(full), "·".repeat(cells - full), default)
}

/// A value of up to `max` as `text` and a bar of small squares, one for
/// every `unit`, which stay apart from the next row's:
/// "120% ■■■■■■■■■■■■········".
pub(super) fn bar(text: String, value: u16, max: u16, unit: u16) -> String {
    let (full, cells) = ((value.min(max) / unit) as usize, (max / unit) as usize);
    format!("{} {}{}", text, "■".repeat(full), "·".repeat(cells - full))
}

/// The screen's light's slider steps by this many percent.
pub(super) const SCREEN_GLOW_UNIT: u16 = 25;

/// A percentage's bar, a square for every 10%.
pub(super) fn percent_bar(percent: u16, max: u16) -> String {
    bar(format!("{:>3}%", percent), percent, max, 10)
}

/// A value stepped left or right to the next multiple of `unit`, from a
/// value in between to the multiple on that side, within 0 to `max`.
fn step_units(value: u16, dir: isize, unit: u16, max: u16) -> u16 {
    let units = if dir > 0 { value / unit + 1 } else { value.div_ceil(unit).saturating_sub(1) };
    (units * unit).min(max)
}

pub(super) fn on_off(on: bool) -> String {
    if on { "on" } else { "off" }.to_string()
}

/// Whether General MIDI can play through a SoundFont: one picked from the
/// host's files, with the synthesizer built in.
pub(super) fn soundfonts(frontend: Frontend) -> bool {
    cfg!(feature = "midi") && frontend.host_files
}

/// Whether the Sound Blaster is an AWE32.
pub(super) fn awe32(s: &Settings) -> bool {
    s.sound.sb_installed && s.sound.sb.model == SbModel::Awe32
}

/// Whether the machine has the 3dfx add-on card, a Voodoo Graphics or
/// Voodoo2: `voodoo` on, and a display adapter that leaves room for it.
pub(super) fn voodoo_add_on(s: &Settings) -> bool {
    s.voodoo.enabled && s.machine.voodoo_board().is_none()
}

/// The DOS Glide overlay of the add-on card the settings give, if they
/// give one.
pub(super) fn add_on_overlay(s: &Settings) -> Option<&'static crate::voodoo::overlay::Overlay> {
    if !voodoo_add_on(s) {
        return None;
    }
    crate::voodoo::overlay::Overlay::of(s.voodoo.board.model())
}

/// Whether the machine's 3dfx card, the add-on or the display adapter,
/// is drawn again with OpenGL where the window has it (`auto` or
/// `opengl`), so that the OpenGL renderer's settings matter.
pub(super) fn voodoo_opengl(s: &Settings) -> bool {
    s.voodoo_board().is_some() && s.voodoo_renderer() != crate::voodoo::Renderer::Software
}

/// A memory size in KB, as the settings show it.
pub(super) fn ram_size(kb: u32) -> String {
    match kb {
        0 => "none".to_string(),
        kb if kb >= 1024 => format!("{} MB", kb / 1024),
        kb => format!("{} KB", kb),
    }
}

/// Whether munt's MT-32 can play: its library and ROMs are the host's.
pub(super) fn mt32(frontend: Frontend) -> bool {
    cfg!(not(target_arch = "wasm32")) && frontend.host_files
}

/// The MT-32 ROMs the settings `s` would play with, by the module they are
/// of, or why there is no music: what the ROMs' row says, and a line.
#[cfg(not(target_arch = "wasm32"))]
pub(super) fn mt32_found(s: &Settings) -> Result<&'static str, (&'static str, &'static str)> {
    let sound = &s.sound;
    crate::mt32::find_cached(sound.mt32roms.as_deref(), sound.mt32model, sound.mt32lib.as_deref())
        .map(|found| found.module())
        .map_err(|problem| (problem.state(), problem.short()))
}

#[cfg(target_arch = "wasm32")]
pub(super) fn mt32_found(_: &Settings) -> Result<&'static str, (&'static str, &'static str)> {
    Err(("none found", "The browser has no MT-32"))
}

/// The Sound Canvas ROMs the settings `s` would play with.
pub(super) fn sc55_found(s: &Settings) -> Option<crate::sc55::rom::Found> {
    crate::sc55::rom::find_cached(s.sound.sc55roms.as_deref(), &s.sound.sc55model)
}

/// The Sound Canvas models to pick from: auto, the sets there are, and
/// the one set.
fn sc55_models(s: &Settings) -> Vec<String> {
    let mut models = vec!["auto".to_string()];
    let dirs = match &s.sound.sc55roms {
        Some(dir) => vec![dir.clone()],
        None => crate::sc55::rom::default_dirs(),
    };
    for found in crate::sc55::rom::scan(&dirs, "auto") {
        if !models.iter().any(|m| m == found.romset.name) {
            models.push(found.romset.name.to_string());
        }
    }
    if !models.contains(&s.sound.sc55model) {
        models.push(s.sound.sc55model.clone());
    }
    models
}

/// Whether MIDI can go out of the host's MIDI ports.
pub(super) fn host_midi(frontend: Frontend) -> bool {
    cfg!(all(feature = "hostmidi", not(target_arch = "wasm32"))) && frontend.host_files
}

/// The host's MIDI ports, by name.
fn midi_ports() -> Vec<String> {
    #[cfg(all(feature = "hostmidi", not(target_arch = "wasm32")))]
    return crate::midiout::list_ports();
    #[cfg(not(all(feature = "hostmidi", not(target_arch = "wasm32"))))]
    Vec::new()
}

impl Item {
    /// The values the setting is picked from, in order, each as the
    /// settings `s` with it; none for one that is typed or picked some
    /// other way, and for a row of several. `drives` are the mounted
    /// drives, which the Ultrasound's drive can't take.
    pub(super) fn choices(self, s: &Settings, drives: &[DriveInfo], frontend: Frontend) -> Vec<Settings> {
        use Item::*;
        let on_off = |set: fn(&mut Settings, bool)| each(s, [false, true], set);
        match self {
            Scale => each(s, 1..=16, |s, scale| s.scale = scale),
            Fullscreen => on_off(|s, on| s.fullscreen = on),
            Aspect => each(s, AspectRatio::ALL, |s, aspect| s.aspect = aspect),
            Vrr => on_off(|s, on| s.vrr = on),
            UiScale => each(s, 0..=4, |s, scale| s.ui_scale = scale),
            FpsCap => each(s, FPS_CAPS, |s, fps| s.fps_cap = fps),
            VrMode => each(s, crate::vr::VrMode::ALL, |s, mode| s.vr.mode = mode),
            VrControllers => each(s, crate::vr::VrControllers::ALL, |s, c| s.vr.controllers = c),
            VrSpatialAudio => on_off(|s, on| s.vr.spatial_audio = on),
            VrScreenFit => each(s, crate::vr::ScreenFit::ALL, |s, fit| s.vr.screen_fit = fit),
            VrQuality => each(s, crate::vr::VrQuality::ALL, |s, q| s.vr.quality = q),
            VrAmbientOcclusion => each(s, crate::vr::VrSwitch::ALL, |s, ao| s.vr.ambient_occlusion = ao),
            VrMsaa => each(s, crate::vr::VrMsaa::ALL, |s, msaa| s.vr.msaa = msaa),
            VrRefresh => each(s, std::iter::once(None).chain(crate::vr::REFRESH_RATES.map(Some)), |s, hz| s.vr.refresh = hz),
            VrFoveation => each(s, crate::vr::VrFoveation::ALL, |s, f| s.vr.foveation = f),
            VrKeyboard => each(s, crate::vr::VrKeyboard::ALL, |s, k| s.vr.keyboard = k),
            VrTime => {
                let times = std::iter::once(crate::vr::VrTime::Now).chain((0..24).map(|h| crate::vr::VrTime::At(h * 60)));
                each(s, times, |s, t| s.vr.time = t)
            }
            VrTimeSpeed => each(s, crate::vr::TIME_SPEEDS, |s, speed| s.vr.time_speed = speed),
            VrWeather => each(s, crate::vr::VrWeather::ALL, |s, w| s.vr.weather = w),
            VrLightning => on_off(|s, on| s.vr.lightning = on),
            VrGraphics => each(s, crate::vr::VrGraphics::ALL, |s, g| s.vr.graphics = g),
            Vfx1 => on_off(|s, on| s.vfx1.enabled = on),
            Vfx1Port => each(s, crate::vfx1::VIP_BASES, |s, port| s.vfx1.port = port),
            Vfx1Stereo => each(s, crate::vfx1::Vfx1Stereo::ALL, |s, stereo| s.vfx1.stereo = stereo),
            Vfx1SwapEyes => on_off(|s, on| s.vfx1.swap_eyes = on),
            Vfx1Steer => on_off(|s, on| s.vfx1.steer = on),
            Vfx1StereoBios => on_off(|s, on| s.vfx1.stereo_bios = on),
            Filter => {
                use crate::config::Filter;
                each(s, [Filter::Sharp, Filter::Hard, Filter::Linear], |s, f| s.filter = f)
            }
            Upscaler => each(s, crate::video::shader::Upscaler::ALL, |s, u| s.upscaler = u),
            Shader => each(s, crate::video::shader::Shader::ALL, |s, shader| s.shader = shader),
            Monochrome => each(s, crate::video::mono::Monochrome::ALL, |s, mono| s.monochrome = mono),
            MonitorEffects => each(s, crate::video::power::MonitorEffects::ALL, |s, e| s.monitor_effects = e),
            Post => each(s, crate::post::PostMode::ALL, |s, post| s.post = post),
            Composite => each(s, crate::video::composite::CompositeMode::ALL, |s, mode| s.composite.mode = mode),
            CompositeEra => each(s, crate::video::composite::CompositeEra::ALL, |s, era| s.composite.era = era),
            Core => each(s, [CoreMode::Auto, CoreMode::Dynamic, CoreMode::Normal], |s, core| s.core = core),
            Fpu => on_off(|s, on| s.fpu_fast = on),
            Cpu => each(s, CpuModel::ALL, |s, cpu| {
                s.cpu = Some(cpu);
                s.memsize = s.memsize.map(|mb| mb.min(cpu.max_memsize()));
            }),
            // The card brings its processor where `cpu` isn't set. A set
            // one that the new card's games don't run on is unset, so the
            // card's default replaces it: the settings window of an earlier
            // rust-dos saved `cpu=486` into every configuration file. One
            // picked with the card in place stays. The memory is cut to
            // what the processor takes, as for a picked one. A Voodoo3 or
            // Banshee picked is a 3dfx card itself and leaves no room for
            // the add-on card, so `voodoo` goes off: a file saved with both
            // would say two things about the 3dfx card. The card the
            // machine has stays as it is, so that its choice is the
            // settings the window has, which the list opens on and Left
            // and Right step from.
            Machine => each(s, crate::video::adapter::Adapter::ALL, |s, machine| {
                let suited = !s.cpu_below_card();
                let picked = machine != s.machine;
                s.machine = machine;
                if suited && s.cpu_below_card() {
                    s.cpu = None;
                }
                if picked && machine.voodoo_board().is_some() {
                    s.voodoo.enabled = false;
                }
                s.memsize = s.memsize.map(|mb| mb.min(s.cpu_model().max_memsize()));
            }),
            Renderer => each(s, crate::config::Renderer::ALL, |s, renderer| s.renderer = renderer),
            Voodoo => on_off(|s, on| s.voodoo.enabled = on),
            VoodooMemory => {
                each(s, crate::voodoo::Board::ALL, |s, board| s.voodoo.board = board)
            }
            VoodooScale => each(s, [1, 2, 3, 4], |s, scale| s.voodoo.scale = scale),
            VoodooTextureSampling => {
                use crate::voodoo::TextureSampling;
                each(s, [TextureSampling::Default, TextureSampling::Unfiltered], |s, sampling| {
                    s.voodoo.texture_sampling = sampling
                })
            }
            VoodooScaleShader => on_off(|s, on| s.voodoo.scale_shader = on),
            VoodooDither => on_off(|s, on| s.voodoo.dither = on),
            VoodooGlideFile => each(s, crate::voodoo::overlay::GlideFile::ALL, |s, file| {
                s.voodoo.glide_file = file
            }),
            VoodooMsaa => each(s, [1, 2, 4, 8], |s, samples| s.voodoo.msaa = samples),
            VoodooAnisotropy => each(s, [1, 2, 4, 8, 16], |s, n| s.voodoo.anisotropy = n),
            VoodooGamma => each(s, gammas(), |s, gamma| s.voodoo.gamma = gamma),
            PowerVr => {
                use crate::powervr::Chip;
                each(s, [None, Some(Chip::Pcx1), Some(Chip::Pcx2)], |s, chip| s.powervr = chip)
            }
            VeriteRisc => {
                use crate::verite::Risc;
                each(s, [Risc::Lle, Risc::Hle], |s, risc| s.verite.risc = risc)
            }
            VeriteMhz => each(s, [25, 50, 100, 200], |s, mhz| s.verite.mhz = mhz),
            VeriteIrq => each(s, crate::verite::IRQS, |s, irq| s.verite.irq = irq),
            ToadForceMemory => {
                let sizes = crate::toadforce::regs::MEMORY_SIZES.map(|bytes| bytes >> 20);
                each(s, sizes, |s, megabytes| s.toadforce_memory = megabytes)
            }
            ToadForceGamma => each(s, gammas(), |s, gamma| s.toadforce_gamma = gamma),
            ToadForceIdentity => {
                use crate::win32::identity::ToadForceIdentity;
                each(s, ToadForceIdentity::ALL, |s, identity| s.toadforce_identity = identity)
            }
            PowerVrFilter => {
                use crate::powervr::tsp::Filter;
                each(s, [Filter::Auto, Filter::Point, Filter::Bilinear], |s, filter| s.powervr_filter = filter)
            }
            Ems => on_off(|s, on| s.ems = on),
            Umb => on_off(|s, on| s.umb = on),
            DosHigh => on_off(|s, on| s.dos_high = on),
            Dpmi => on_off(|s, on| s.dpmi = on),
            Win32 => {
                use crate::config::Win32Mode;
                each(s, [Win32Mode::Auto, Win32Mode::On, Win32Mode::Off], |s, mode| s.win32 = mode)
            }
            Win32Version => {
                use crate::config::WindowsVersion;
                let versions =
                    [WindowsVersion::Win95, WindowsVersion::Win98, WindowsVersion::Win98Se];
                each(s, versions, |s, version| s.win32_version = version)
            }
            Win32Locale => {
                use crate::config::Win32Locale;
                each(s, Win32Locale::ALL, |s, locale| s.win32_locale = locale)
            }
            Win32Desktop => {
                use crate::config::DesktopSize;
                let sizes =
                    [None, Some(DesktopSize::Vga), Some(DesktopSize::Svga), Some(DesktopSize::Xga)];
                each(s, sizes, |s, size| s.win32_desktop = size)
            }
            Win32Depth => {
                // The depths Display Properties lists: the card has one
                // True Color depth, which picking writes, also over the
                // other one from the configuration file.
                use crate::config::DesktopDepth;
                let depths = [
                    DesktopDepth::Adapter,
                    DesktopDepth::Palette,
                    DesktopDepth::HighColor,
                    card_true_color(s),
                ];
                each(s, depths, |s, depth| s.win32_depth = depth)
            }
            Win32SetupList => on_off(|s, on| s.win32_setup_list = on),
            IdeHardDisks => on_off(|s, on| s.ide_hard_disks = on),
            BootCdrom => on_off(|s, on| s.boot_cdrom = on),
            FloppyController => on_off(|s, on| s.floppy_controller = on),
            AnsiSys => on_off(|s, on| s.ansi_sys = on),
            DosVersion => {
                let mut versions = crate::config::DosVersion::PRESETS.to_vec();
                if !versions.contains(&s.dos_version) {
                    versions.push(s.dos_version);
                    versions.sort();
                }
                each(s, versions, |s, version| s.dos_version = version)
            }
            KeyboardLayout => each(s, crate::keylayout::LayoutSetting::all(), |s, layout| s.keyboard_layout = layout),
            HotkeyProfile => {
                each(s, crate::hotkeys::Profile::ALL, |s, profile| s.hotkeys.profile = profile)
            }
            MouseAutocapture => on_off(|s, on| s.mouse_autocapture = on),
            MouseCaptureMessages => on_off(|s, on| s.mouse_capture_messages = on),
            MouseMenuHold => on_off(|s, on| s.mouse_menu_hold = on),
            PadMenuHold => on_off(|s, on| s.pad_menu_hold = on),
            PadKeyboardHold => on_off(|s, on| s.pad_keyboard_hold = on),
            PauseInSettings => {
                each(s, crate::config::PauseInSettings::ALL, |s, pause| s.pause_in_settings = pause)
            }
            ShellSuggestions => on_off(|s, on| s.shell.autosuggest = on),
            ShellColors => on_off(|s, on| s.shell.colors = on),
            SaveShellHistory => on_off(|s, on| s.shell.save_history = on),
            VersionCheck => on_off(|s, on| {
                use crate::version_check::Setting;
                s.version_check = if on { Setting::On } else { Setting::Off };
            }),
            AlmanacAuto => on_off(|s, on| s.almanac_auto = on),
            // On or off replaces a `game_fixes` list, which stays among the
            // values while the settings have it.
            GameFixes => {
                let mut choices = on_off(|s, on| {
                    s.game_fixes = on;
                    s.game_fixes_only = None;
                });
                if s.game_fixes && s.game_fixes_only.is_some() {
                    choices.push(s.clone());
                }
                choices
            }
            KnownGoodNotice => on_off(|s, on| s.known_good_notice = on),
            Rewind => on_off(|s, on| s.rewind = on),
            RecordUi => on_off(|s, on| s.record_ui = on),
            RecordShader => on_off(|s, on| s.record_shader = on),
            AutoBusyOs => on_off(|s, on| s.auto_busy_os = on),
            RewindMemory => each(s, REWIND_MEMORY, |s, mb| s.rewind_memory = mb),
            RewindInterval => each(s, REWIND_INTERVAL, |s, ms| s.rewind_interval_ms = ms),
            SbType => {
                // A model, or none: the Game Blaster (true) or no card.
                let models = [
                    Ok(SbModel::Sb16),
                    Ok(SbModel::Awe32),
                    Ok(SbModel::SbPro2),
                    Ok(SbModel::SbPro1),
                    Ok(SbModel::Sb2),
                    Ok(SbModel::Sb16Vibra),
                    Err(true),
                    Err(false),
                ];
                each(s, models, |s, model| match model {
                    Ok(model) => {
                        s.sound.sb.model = model;
                        s.sound.sb_installed = true;
                        s.sound.game_blaster = false;
                    }
                    Err(game_blaster) => {
                        s.sound.sb_installed = false;
                        s.sound.game_blaster = game_blaster;
                    }
                })
            }
            SbBase => each(s, crate::sb::SbConfig::BASES, |s, base| {
                s.sound.sb.base = base
            }),
            SbIrq => each(s, [2, 3, 5, 7, 9, 10, 11, 12, 15], |s, irq| s.sound.sb.irq = irq),
            SbDma => each(s, [0, 1, 3], |s, dma| s.sound.sb.dma8 = dma),
            SbHdma => each(s, [5, 6, 7], |s, dma| s.sound.sb.dma16 = dma),
            Awe32Ram => each(s, crate::awe32::RAM_SIZES, |s, kb| s.sound.awe32ram = kb),
            // The AdLib Gold is an OPL3 with more around it.
            Opl => {
                use crate::opl::Chip;
                let chips = [None, Some(Chip::Opl3), Some(Chip::Opl2), Some(Chip::DualOpl2)];
                let choices = chips
                    .into_iter()
                    .map(|chip| (chip, false))
                    .chain([(Some(Chip::Opl3), true)]);
                each(s, choices, |s, (chip, gold)| {
                    s.sound.opl = chip;
                    s.sound.adlibgold_installed = gold;
                })
            }
            Gus => on_off(|s, on| s.sound.gus.enabled = on),
            GusBase => each(s, [0x210, 0x220, 0x240, 0x250, 0x260], |s, base| s.sound.gus.base = base),
            GusIrq => each(s, [2, 3, 5, 7, 11, 12, 15], |s, irq| s.sound.gus.irq = irq),
            GusDma => each(s, [1, 3, 5, 6, 7], |s, dma| s.sound.gus.dma = dma),
            GusDrive => {
                // D: to Y:, where no drive of the user's own is.
                let mut letters = vec![None];
                letters.extend(
                    (3..25u8)
                        .filter(|&d| drives.iter().all(|i| i.drive != d || i.kind == DriveKind::Virtual))
                        .map(Some),
                );
                each(s, letters, |s, drive| s.sound.gus.drive = drive)
            }
            Midi => {
                let mut synths = vec![MidiSynth::Auto];
                if soundfonts(frontend) {
                    synths.push(MidiSynth::SoundFont);
                }
                synths.push(MidiSynth::Gus);
                if mt32(frontend) {
                    synths.push(MidiSynth::Mt32);
                }
                if frontend.host_files {
                    synths.push(MidiSynth::Sc55);
                }
                if host_midi(frontend) {
                    synths.push(MidiSynth::Host);
                }
                synths.push(MidiSynth::None);
                each(s, synths, |s, synth| s.sound.midisynth = synth)
            }
            Mt32Model => each(s, crate::config::Mt32Model::ALL, |s, model| s.sound.mt32model = model),
            Sc55Model => each(s, sc55_models(s), |s, model| s.sound.sc55model = model),
            // The ports there are now, and the first of them (empty).
            MidiPort => each(s, std::iter::once(String::new()).chain(midi_ports()), |s, port| s.sound.midiport = port),
            HardDiskSpeed => each(s, DiskSpeed::ALL, |s, speed| s.disk.hard_disk_speed = speed),
            FloppyDiskSpeed => each(s, DiskSpeed::ALL, |s, speed| s.disk.floppy_disk_speed = speed),
            CdSpeed => each(s, crate::diskio::CdSpeed::all(), |s, speed| s.disk.cd_speed = speed),
            HardDiskNoise => each(s, NoiseMode::ALL, |s, noise| s.disk.hard_disk_noise = noise),
            FloppyDiskNoise => each(s, NoiseMode::ALL, |s, noise| s.disk.floppy_disk_noise = noise),
            Joystick => each(s, JoystickType::ALL, |s, kind| s.joystick.kind = kind),
            PadMode => each(s, crate::joystick::PadMode::ALL, |s, mode| s.joystick.pad = mode),
            PadMouse => on_off(|s, on| s.joystick.pad_mouse = on),
            SpeakerFilter => on_off(|s, on| s.mixer.speaker_filter = on),
            Item::SbFilter => {
                use crate::mixer::SbFilter as Filter;
                each(s, [Filter::Auto, Filter::Off], |s, filter| s.mixer.sb_filter = filter)
            }
            SbCoupling => on_off(|s, on| s.mixer.sb_coupling = on),
            Reverb => each(s, ReverbPreset::ALL, |s, preset| s.mixer.reverb = preset),
            Chorus => each(s, ChorusPreset::ALL, |s, preset| s.mixer.chorus = preset),
            AudioBlocksize => each(s, crate::audio::BLOCKSIZES, |s, frames| s.audio_buffer.blocksize = frames),
            AudioPrebuffer => each(s, crate::audio::PREBUFFERS, |s, ms| s.audio_buffer.prebuffer = ms),
            LptDac => each(s, crate::lpt_dac::LptDacType::ALL, |s, dac| s.sound.lpt_dac = dac),
            TandySound => each(s, crate::sn76489::TandySound::ALL, |s, tandy| s.sound.tandy = tandy),
            Pit2GateAtStart => on_off(|s, on| s.sound.pit2_gate_at_start = on),
            Cms => on_off(|s, on| s.sound.cms = on),
            Ipx => each(s, crate::net::IpxMode::ALL, |s, mode| s.network.ipx = mode),
            IpxIrq => each(s, [None, Some(3), Some(4), Some(5), Some(7), Some(9), Some(10), Some(11), Some(15)], |s, irq| {
                s.network.ipx_irq = irq
            }),
            IpxFrame => each(s, crate::net::ipx::FrameType::ALL, |s, kind| s.network.ipx_frame = kind),
            Ne2000 => on_off(|s, on| s.network.ne2000 = on),
            NicBase => each(s, crate::net::NIC_BASES, |s, base| s.network.nic_base = base),
            NicIrq => each(s, [3, 4, 5, 7, 9, 10, 11, 15], |s, irq| s.network.nic_irq = irq),
            Online => on_off(|s, on| s.network.online = on),
            SerialPort(n) => each(s, crate::serial::PortType::ALL, |s, kind| s.serial.ports[n as usize] = kind),
            SerialIrq(n) => each(s, [3, 4, 5, 7, 9, 10, 11, 12, 15], |s, irq| s.serial.irqs[n as usize] = irq),
            Uart => {
                use crate::serial::uart::Chip;
                each(s, [Chip::Ns16550, Chip::Ns8250], |s, chip| s.serial.chip = chip)
            }
            MouseType => each(s, crate::serial::mouse::MouseType::ALL, |s, kind| s.serial.mouse = kind),
            ModemTelnet => on_off(|s, on| s.serial.modem_telnet = on),
            PrinterOutput => {
                use crate::printer::PrinterOutput as Output;
                let outputs = Output::ALL.into_iter().filter(|&o| o != Output::Printer || frontend.window);
                each(s, outputs, |s, output| s.printer.output = output)
            }
            PrinterPaper => each(s, crate::printer::Paper::ALL, |s, paper| s.printer.paper = paper),
            PrinterDpi => each(s, [180, 240, 300, 360, 600], |s, dpi| s.printer.dpi = dpi),
            PrinterMultipage => on_off(|s, on| s.printer.multipage = on),
            PrinterTimeout => each(s, [1000, 2000, 3000, 5000, 10_000, 30_000, 0], |s, ms| s.printer.timeout = ms),
            // Slid, typed, picked from the host's files or edited, and a
            // row of several, whose fields have their own.
            Cycles | AutoFps | CrtCurvature | CrtGlow | Memsize | Volume(_) | ReverbMix | ChorusMix | Deadzone | MouseSensitivity | UltraDir
            | SoundFont | Mt32Roms | Awe32Rom | Awe32Download | Sc55Roms | Sc55Download | VoodooOverlay | CaptureDir | Autoexec | PadButtons | SbPorts | GusPorts | MacAddr
            | VeriteRom
            | Rooms | Relay | Player | VrScene | VrScreenGlow | VrCenter | VrMarkKeyboard | VrSceneScale | VrSeat(_) | VrSeatTurn | VrResolution
            | VrLatitude | VrWeatherSound | Vfx1ViewSize
            | Lan | LanHost | Room | Password | ModemListen | Phonebook => Vec::new(),
            PortableMode | AlmanacFetch | AlmanacReport | MoreSettings => Vec::new(),
        }
    }

    /// Step the setting left (-1) or right (1): a slider a square of its
    /// bar. `drives` are the mounted drives, which the Ultrasound's drive
    /// can't take.
    pub(super) fn step(self, s: &mut Settings, dir: isize, drives: &[DriveInfo], frontend: Frontend) {
        use Item::*;
        match self {
            Scale => s.scale = (s.scale as isize + dir).clamp(1, 16) as u32,
            Cycles => {
                let current = match s.cycles {
                    CpuSpeed::Max => CYCLES_MAX,
                    CpuSpeed::Auto(_) => CYCLES_AUTO,
                    CpuSpeed::Fixed(n) => n,
                };
                // At the end, auto keeps its real-mode speed.
                let next = step_number(&CYCLES, current, dir);
                if next != current {
                    s.cycles = match next {
                        CYCLES_MAX => CpuSpeed::Max,
                        CYCLES_AUTO => CpuSpeed::default(),
                        n => CpuSpeed::Fixed(n),
                    };
                }
            }
            AutoFps => {
                let next = step_number(&AUTO_FPS, s.auto_fps.unwrap_or(AUTO_FPS_AUTO), dir);
                s.auto_fps = (next != AUTO_FPS_AUTO).then_some(next);
            }
            RewindMemory => s.rewind_memory = step_number(&REWIND_MEMORY, s.rewind_memory, dir),
            RewindInterval => {
                s.rewind_interval_ms = step_number(&REWIND_INTERVAL, s.rewind_interval_ms, dir)
            }
            CrtCurvature => s.crt.curvature = step_units(s.crt.curvature, dir, 10, MAX_AMOUNT),
            CrtGlow => s.crt.glow = step_units(s.crt.glow, dir, 10, MAX_AMOUNT),
            VrScreenGlow => {
                let max = crate::vr::SCREEN_GLOW_MAX as u16;
                s.vr.screen_glow = step_units(s.vr.screen_glow.min(max as u32) as u16, dir, SCREEN_GLOW_UNIT, max) as u32;
            }
            VrSceneScale => {
                let (min, max) = (crate::vr::SCENE_SCALE_MIN as isize, crate::vr::SCENE_SCALE_MAX as isize);
                s.vr.scene_scale = (s.vr.scene_scale as isize + dir).clamp(min, max) as u32;
            }
            VrSeat(axis) => {
                let max = crate::vr::SEAT_SHIFT_MAX;
                let seat = &mut s.vr.seat[axis as usize];
                *seat = (*seat + dir as i32).clamp(-max, max);
            }
            VrSeatTurn => {
                let max = crate::vr::SEAT_TURN_MAX;
                s.vr.seat_turn = (s.vr.seat_turn + dir as i32).clamp(-max, max);
            }
            VrLatitude => {
                let max = crate::vr::LATITUDE_MAX;
                s.vr.latitude = (s.vr.latitude + dir as i32).clamp(-max, max);
            }
            Vfx1ViewSize => {
                let (min, max) = (crate::vfx1::VIEW_SIZE_MIN, crate::vfx1::VIEW_SIZE_MAX);
                let (min, max) = (min as isize, max as isize);
                s.vfx1.view_size = (s.vfx1.view_size as isize + dir).clamp(min, max) as u32;
            }
            VrWeatherSound => {
                let max = crate::vr::WEATHER_SOUND_MAX as u16;
                s.vr.weather_sound = step_units(s.vr.weather_sound.min(max as u32) as u16, dir, 10, max) as u32;
            }
            VrResolution => {
                let (min, max) = (crate::vr::RESOLUTION_MIN as isize, crate::vr::RESOLUTION_MAX as isize);
                // To the next ten that way, from wherever it was typed (or
                // from 100% for auto, which Delete puts back).
                let r = s.vr.resolution.unwrap_or(100) as isize;
                let next = if dir > 0 { (r / 10 + 1) * 10 } else { (r - 1) / 10 * 10 };
                s.vr.resolution = Some(next.clamp(min, max) as u32);
            }
            // From the depth the row shows: a 24 or 32 the card lacks is
            // its True Color.
            Win32Depth => {
                let mut current = s.clone();
                current.win32_depth = win32_depth_shown(s);
                let choices = self.choices(&current, drives, frontend);
                *s = cycle(&choices, &current, dir);
            }
            // From the model the machine has, set or not.
            Cpu => {
                let cpu = cycle(&CpuModel::ALL, &s.cpu_model(), dir);
                s.cpu = Some(cpu);
                s.memsize = s.memsize.map(|mb| mb.min(cpu.max_memsize()));
            }
            Memsize => {
                let steps: Vec<usize> = memsizes(s.cpu_model()).collect();
                s.memsize = Some(step_number(&steps, s.memory_mb(), dir));
            }
            Volume(channel) => s.mixer.set_level(channel, step_units(s.mixer.level(channel), dir, 10, MAX_LEVEL)),
            ReverbMix => s.mixer.reverb_mix = step_units(s.mixer.reverb_mix, dir, 10, MAX_MIX),
            ChorusMix => s.mixer.chorus_mix = step_units(s.mixer.chorus_mix, dir, 10, MAX_MIX),
            Deadzone => {
                let dz = step_units(s.joystick.deadzone as u16, dir, DEADZONE_UNIT, MAX_DEADZONE as u16);
                s.joystick.deadzone = dz as u8;
            }
            MouseSensitivity => {
                // Exact presets avoid drift and step typed values to the
                // nearest tenth on that side, from 0.1 to 10.0.
                let steps: Vec<f64> = (1..=100).map(|n| n as f64 / 10.0).collect();
                s.mouse_sensitivity = step_number(&steps, s.mouse_sensitivity, dir);
            }
            // Around the values it is picked from.
            _ => {
                let choices = self.choices(s, drives, frontend);
                if !choices.is_empty() {
                    *s = cycle(&choices, s, dir);
                }
            }
        }
    }

    /// The settings a row of several shows side by side, each a button of
    /// its own; none for a row of one. The high DMA channel is the SB16's
    /// alone.
    pub(super) fn fields(self, s: &Settings) -> Vec<Item> {
        match self {
            Item::SbPorts if s.sound.sb.model.is_sb16() => {
                vec![Item::SbBase, Item::SbIrq, Item::SbDma, Item::SbHdma]
            }
            Item::SbPorts => vec![Item::SbBase, Item::SbIrq, Item::SbDma],
            Item::GusPorts => vec![Item::GusBase, Item::GusIrq, Item::GusDma],
            _ => Vec::new(),
        }
    }

    /// The text to edit.
    pub(super) fn text(self, s: &Settings) -> String {
        match self {
            Item::Cycles => s.cycles.to_string(),
            Item::AutoFps => crate::timer::auto_fps_text(s.auto_fps),
            Item::UltraDir => s.sound.gus.ultradir.clone().unwrap_or_default(),
            Item::Volume(channel) => s.mixer.level(channel).to_string(),
            Item::CaptureDir => s.capture_dir.display().to_string(),
            Item::Memsize => s.memory_mb().to_string(),
            Item::Deadzone => s.joystick.deadzone.to_string(),
            Item::MouseSensitivity => s.mouse_sensitivity.to_string(),
            Item::CrtCurvature => s.crt.curvature.to_string(),
            Item::CrtGlow => s.crt.glow.to_string(),
            Item::VrScreenGlow => s.vr.screen_glow.to_string(),
            Item::VrSceneScale => s.vr.scene_scale.to_string(),
            Item::VrSeat(axis) => s.vr.seat[axis as usize].to_string(),
            Item::VrSeatTurn => s.vr.seat_turn.to_string(),
            Item::VrLatitude => s.vr.latitude.to_string(),
            Item::VrWeatherSound => s.vr.weather_sound.to_string(),
            Item::Vfx1ViewSize => s.vfx1.view_size.to_string(),
            Item::VrResolution => s.vr.resolution.map_or("auto".to_string(), |r| r.to_string()),
            Item::ReverbMix => s.mixer.reverb_mix.to_string(),
            Item::ChorusMix => s.mixer.chorus_mix.to_string(),
            Item::MacAddr => s.network.mac.map_or(String::new(), |mac| mac.to_string()),
            Item::Relay => s.network.relay.clone(),
            Item::Player => s.network.player.clone(),
            Item::Lan => Item::Lan.value(s, None),
            Item::LanHost => s.network.lan_host.map_or("off".to_string(), |port| port.to_string()),
            Item::Room => s.network.room.clone(),
            Item::Password => s.network.password.clone(),
            Item::ModemListen => s.serial.modem_listen.map_or("off".to_string(), crate::serial::listen_text),
            _ => String::new(),
        }
    }

    pub(super) fn set_text(self, s: &mut Settings, text: &str) -> Result<(), String> {
        let text = text.trim();
        match self {
            Item::Cycles => s.cycles = CpuSpeed::parse(text)?,
            Item::AutoFps => s.auto_fps = crate::timer::parse_auto_fps(text)?,
            Item::UltraDir => s.sound.gus.ultradir = (!text.is_empty()).then(|| text.to_string()),
            Item::Volume(channel) => s.mixer.set_level(channel, crate::mixer::parse_level(text)?),
            Item::CaptureDir if text.is_empty() => return Err("A capture folder, please".to_string()),
            Item::CaptureDir => s.capture_dir = expand_host_path(text, Path::new(""), crate::hostdirs::home_dir().as_deref()),
            Item::Memsize => {
                let mb = crate::config::parse_memsize(text)?;
                let cpu = s.cpu_model();
                if mb > cpu.max_memsize() {
                    return Err(format!("A {} takes up to {} MB", cpu.describe(), cpu.max_memsize()));
                }
                s.memsize = Some(mb);
            }
            Item::Deadzone => s.joystick.deadzone = crate::joystick::parse_deadzone(text)?,
            Item::MouseSensitivity => s.mouse_sensitivity = crate::config::parse_mouse_sensitivity(text)?,
            Item::CrtCurvature => s.crt.curvature = parse_amount(text).ok_or("The curvature goes from 0 to 100%")?,
            Item::CrtGlow => s.crt.glow = parse_amount(text).ok_or("The glow goes from 0 to 100%")?,
            Item::VrScreenGlow => s.vr.set("screen_glow", text, std::path::Path::new(""))?,
            Item::VrSceneScale => s.vr.set("scene_scale", text, std::path::Path::new(""))?,
            Item::VrSeat(axis) => s.vr.set(crate::vr::SEAT_AXES[axis as usize], text, std::path::Path::new(""))?,
            Item::VrSeatTurn => s.vr.set("seat_turn", text, std::path::Path::new(""))?,
            Item::VrLatitude => s.vr.set("latitude", text, std::path::Path::new(""))?,
            Item::VrWeatherSound => s.vr.set("weather_sound", text, std::path::Path::new(""))?,
            Item::Vfx1ViewSize => s.vfx1.set("view_size", text)?,
            Item::VrResolution => s.vr.set("resolution", text, std::path::Path::new(""))?,
            Item::ReverbMix => s.mixer.reverb_mix = crate::mixer::parse_mix(text)?,
            Item::ChorusMix => s.mixer.chorus_mix = crate::mixer::parse_mix(text)?,
            Item::MacAddr if text.is_empty() => s.network.mac = None,
            Item::MacAddr => s.network.set("macaddr", text)?,
            Item::Relay if text.is_empty() => s.network.relay = crate::net::DEFAULT_RELAY.into(),
            Item::Relay => s.network.set("relay", text)?,
            Item::Player => s.network.set("player", text)?,
            Item::Lan => s.network.set("lan", text)?,
            Item::LanHost => s.network.set("lanhost", text)?,
            Item::Room => s.network.set("room", text)?,
            Item::Password => s.network.set("password", text)?,
            Item::ModemListen => s.serial.set("modemlisten", text)?,
            _ => {}
        }
        Ok(())
    }

    /// Delete: back to the default. Returns whether that changed anything.
    pub(super) fn clear(self, s: &mut Settings) -> bool {
        match self {
            Item::UltraDir => s.sound.gus.ultradir.take().is_some(),
            Item::SoundFont => s.sound.soundfont.take().is_some(),
            Item::VrScene => s.vr.scene.take().is_some(),
            Item::Mt32Roms => s.sound.mt32roms.take().is_some(),
            Item::Sc55Roms => s.sound.sc55roms.take().is_some(),
            Item::Awe32Rom => s.sound.awe32rom.take().is_some(),
            Item::VeriteRom => s.verite.rom.take().is_some(),
            Item::MidiPort => !std::mem::take(&mut s.sound.midiport).is_empty(),
            Item::CaptureDir => {
                let default = Settings::default().capture_dir;
                std::mem::replace(&mut s.capture_dir, default.clone()) != default
            }
            Item::Volume(channel) => {
                let changed = s.mixer.level(channel) != 100;
                s.mixer.set_level(channel, 100);
                changed
            }
            // Not set: the default for the CPU and the display adapter.
            Item::Memsize => s.memsize.take().is_some(),
            // Not set: the default for the display adapter.
            Item::Cpu => {
                let changed = s.cpu.take().is_some();
                let most = s.cpu_model().max_memsize();
                s.memsize = s.memsize.map(|mb| mb.min(most));
                changed
            }
            Item::Deadzone => {
                let default = crate::joystick::JoystickSettings::default().deadzone;
                std::mem::replace(&mut s.joystick.deadzone, default) != default
            }
            Item::MouseSensitivity => {
                std::mem::replace(&mut s.mouse_sensitivity, 1.0) != 1.0
            }
            Item::CrtCurvature => {
                let default = CrtSettings::default().curvature;
                std::mem::replace(&mut s.crt.curvature, default) != default
            }
            Item::CrtGlow => {
                let default = CrtSettings::default().glow;
                std::mem::replace(&mut s.crt.glow, default) != default
            }
            Item::VrScreenGlow => {
                let default = crate::vr::VrSettings::default().screen_glow;
                std::mem::replace(&mut s.vr.screen_glow, default) != default
            }
            Item::VrSceneScale => {
                let default = crate::vr::VrSettings::default().scene_scale;
                std::mem::replace(&mut s.vr.scene_scale, default) != default
            }
            Item::VrSeat(axis) => std::mem::take(&mut s.vr.seat[axis as usize]) != 0,
            Item::VrSeatTurn => std::mem::take(&mut s.vr.seat_turn) != 0,
            Item::VrLatitude => {
                let default = crate::vr::VrSettings::default().latitude;
                std::mem::replace(&mut s.vr.latitude, default) != default
            }
            Item::VrWeatherSound => {
                let default = crate::vr::VrSettings::default().weather_sound;
                std::mem::replace(&mut s.vr.weather_sound, default) != default
            }
            Item::VrResolution => {
                let default = crate::vr::VrSettings::default().resolution;
                std::mem::replace(&mut s.vr.resolution, default) != default
            }
            Item::ReverbMix => std::mem::replace(&mut s.mixer.reverb_mix, DEFAULT_MIX) != DEFAULT_MIX,
            Item::ChorusMix => std::mem::replace(&mut s.mixer.chorus_mix, DEFAULT_MIX) != DEFAULT_MIX,
            Item::MacAddr => s.network.mac.take().is_some(),
            Item::Relay => std::mem::replace(&mut s.network.relay, crate::net::DEFAULT_RELAY.into()) != crate::net::DEFAULT_RELAY,
            Item::Player => !std::mem::take(&mut s.network.player).is_empty(),
            Item::Lan => s.network.lan.take().is_some(),
            Item::LanHost => s.network.lan_host.take().is_some(),
            Item::Room => std::mem::replace(&mut s.network.room, crate::net::DEFAULT_ROOM.into()) != crate::net::DEFAULT_ROOM,
            Item::Password => !std::mem::take(&mut s.network.password).is_empty(),
            Item::ModemListen => s.serial.modem_listen.take().is_some(),
            _ => false,
        }
    }
}
