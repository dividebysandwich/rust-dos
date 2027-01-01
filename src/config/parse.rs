//! Reading configuration text into a `Config`.

use super::types::{SoundConfig, parse_bool};
use super::{
    AspectRatio, Config, DesktopDepth, DesktopSize, DosVersion, Filter, GlApi, Indeo3Dither,
    RunLockSetting, Section, Win32Fonts, Win32Locale, Win32Mode, Win32Trace, WindowTimers,
    WindowsVersion, parse_mouse_sensitivity,
};
use crate::cpu::{CoreMode, CpuModel};
use crate::disk::{DRIVE_C, DRIVE_Z};
use crate::diskio::{DiskSpeed, NoiseMode};
use crate::joystick::JoystickType;
use crate::keylayout::LayoutSetting;
use crate::mount::{parse_drive_name, parse_mount_spec, tokenize};
use crate::mixer::{Channel, ChorusPreset, ReverbPreset, SbFilter};
use crate::timer::CpuSpeed;
use crate::video::adapter::Adapter;
use crate::video::composite::{CompositeEra, CompositeMode};
use crate::video::mono::Monochrome;
use crate::video::shader::{Shader, Upscaler};
use crate::video::vesa_setup::VesaSetup;
use std::path::{Path, PathBuf};

/// The least and the most RAM there is, in MB (`memsize`): the most with
/// the CPU that takes the most (`CpuModel::max_memsize`).
pub const MIN_MEMSIZE: usize = 2;
pub const MAX_MEMSIZE: usize = 512;

/// `version_check`: a switch's words, or `never`.
fn parse_version_check(value: &str) -> Option<crate::version_check::Setting> {
    use crate::version_check::Setting;
    if value.trim().eq_ignore_ascii_case("never") {
        return Some(Setting::Never);
    }
    parse_bool(value).map(|on| if on { Setting::On } else { Setting::Off })
}

/// `run_lock`: off, on (the default) or the lock's directory, relative
/// to the configuration file's.
fn parse_run_lock(
    value: &str,
    base_dir: &Path,
    home: Option<&Path>,
) -> Result<Option<RunLockSetting>, String> {
    let value = value.trim_matches('"');
    Ok(match value.to_ascii_lowercase().as_str() {
        "" => return Err("invalid run_lock '' (off, on or a directory)".to_string()),
        "off" | "false" | "no" => Some(RunLockSetting::Off),
        "on" | "true" | "yes" => None,
        _ => Some(RunLockSetting::Dir(match (value.strip_prefix("~/"), home) {
            (Some(rest), Some(h)) => crate::mount::home_join(h, rest),
            _ => base_dir.join(value),
        })),
    })
}

/// A memory size as written: a number of MB, with or without the MB.
pub fn parse_memsize(value: &str) -> Result<usize, String> {
    let lower = value.trim().to_ascii_lowercase();
    match lower.strip_suffix("mb").unwrap_or(&lower).trim_end().parse::<usize>() {
        Ok(mb) if (MIN_MEMSIZE..=MAX_MEMSIZE).contains(&mb) => Ok(mb),
        _ => Err(format!("invalid memsize '{}' ({} to {} MB)", value.trim(), MIN_MEMSIZE, MAX_MEMSIZE)),
    }
}

/// An error for each of `names`, the value of `key` on the line at
/// `index`, that no game fix is called: a configuration made for a newer
/// build, with a fix this one doesn't have, or a mistyped name, would
/// run without what it means to change.
fn unknown_fixes<'a>(
    index: usize,
    key: &'a str,
    names: &'a [String],
) -> impl Iterator<Item = String> + 'a {
    names
        .iter()
        .filter(|name| crate::game_fixes::by_name(name).is_none())
        .map(move |name| format!("line {}: {key}: no game fix is called '{name}'", index + 1))
}

/// Parse config text. Relative drive paths resolve against `base_dir`.
pub fn parse(text: &str, base_dir: &Path, home: Option<&Path>) -> Config {
    let host_path = |value: &str| {
        if crate::hostdirs::portable().is_some() || crate::frontend_dirs::split(value).is_some() {
            return crate::mount::expand_host_path(value, base_dir, home);
        }
        match (value.strip_prefix("~/"), home) {
            (Some(rest), Some(h)) => crate::mount::home_join(h, rest),
            _ => PathBuf::from(value),
        }
    };
    let text = text.strip_prefix('\u{FEFF}').unwrap_or(text);
    let mut config = Config::default();
    let mut warnings = Vec::new();
    // The errors of lines.
    let mut errors = Vec::new();
    let mut section = Section::None;
    // A [vr] section of the settings before `auto` (without `msaa`).
    let mut vr_before_auto = true;
    // The [launch] section's lines, read once the text is.
    let mut launch_lines: Vec<(String, String)> = Vec::new();
    // Whether the text has a [launch] header, which with no lines under it
    // names no game either.
    let mut launch_seen = false;

    // What the lines say of the settings, and the messages there were
    // before the line above: one that gave a message set nothing.
    let said = super::chosen::Said::of(text);
    let mut messages = 0;
    for (index, raw) in text.lines().enumerate() {
        if index > 0 && warnings.len() + errors.len() == messages {
            config.named.extend(&said.sets[index - 1]);
        }
        messages = warnings.len() + errors.len();
        let mut warn = |msg: String| warnings.push(format!("line {}: {}", index + 1, msg));
        let line = raw.trim();
        // Only whole-line comments: paths may contain '#' or ';'
        if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
            continue;
        }

        if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            section = Section::parse(name);
            launch_seen |= section == Section::Launch;
            if section == Section::Unknown {
                warn(format!("unknown section [{}]", name.trim().to_ascii_lowercase()));
            }
            continue;
        }

        if said.skipped[index] {
            // A `[vr]` section that names it is a new one (below).
            let key = line.split_once('=').map_or("", |(key, _)| key.trim());
            vr_before_auto &= !(section == Section::Vr && key.eq_ignore_ascii_case("msaa"));
            continue;
        }

        match section {
            Section::Autoexec => config.autoexec.push(line.to_string()),
            Section::Unknown | Section::Almanac => {}
            Section::None => warn("setting outside of a section".to_string()),
            Section::Emulator
            | Section::Drives
            | Section::Sound
            | Section::Mixer
            | Section::Joystick
            | Section::Network
            | Section::Serial
            | Section::Phonebook
            | Section::Printer
            | Section::Achievements
            | Section::Shell
            | Section::Vr
            | Section::Vfx1
            | Section::Hotkeys
            | Section::Game
            | Section::Gamepad
            | Section::Touch
            | Section::Install
            | Section::Launch => {
                let Some((key, value)) = line.split_once('=') else {
                    warn(format!("expected key=value, got '{}'", line));
                    continue;
                };
                let (key, value) = (key.trim(), value.trim());
                let is_path = || {
                    let lower = key.to_ascii_lowercase();
                    let key = super::current_name(section, &lower);
                    section == Section::Drives || super::portable::is_host_path(section, key, value)
                };
                if crate::frontend_dirs::named(value) && is_path() {
                    let quotes = !matches!(section, Section::Sound | Section::Game);
                    if let Some(problem) = crate::frontend_dirs::problem(value, quotes) {
                        warn(format!("{key}: {problem}"));
                        // `[game]`'s lines stay for the profile that is made
                        // of them, where the folder can be there later.
                        if section != Section::Game {
                            continue;
                        }
                    }
                }

                if section == Section::Emulator {
                    // A line under an old name (`OLD_NAMES`) sets the
                    // setting of its current name; a message about its
                    // value names the line's key as written.
                    let lower = key.to_ascii_lowercase();
                    match super::current_name(section, &lower) {
                        "scale" => match value.parse::<u32>() {
                            Ok(n) if (1..=16).contains(&n) => config.scale = Some(n),
                            _ => warn(format!("invalid scale '{}'", value)),
                        },
                        "fullscreen" => match parse_bool(value) {
                            Some(on) => config.fullscreen = Some(on),
                            None => warn(format!("invalid fullscreen '{}' (true or false)", value)),
                        },
                        "aspect" => match AspectRatio::parse(value) {
                            Some(aspect) => config.aspect = Some(aspect),
                            None => warn(format!("invalid aspect '{}' (none, 4:3, 5:4, 16:10 or 16:9)", value)),
                        },
                        "ui_scale" => match value.to_ascii_lowercase().as_str() {
                            "auto" => config.ui_scale = Some(0),
                            v => match v.parse::<u8>() {
                                Ok(n) if (1..=4).contains(&n) => config.ui_scale = Some(n),
                                _ => warn(format!("invalid ui_scale '{}' (auto or 1 to 4)", value)),
                            },
                        },
                        "vrr" => match parse_bool(value) {
                            Some(on) => config.vrr = Some(on),
                            None => warn(format!("invalid vrr '{}' (true or false)", value)),
                        },
                        "filter" => match Filter::parse(value) {
                            Some(filter) => config.filter = Some(filter),
                            None => {
                                warn(format!("invalid filter '{value}' (sharp, hard or linear)"))
                            }
                        },
                        "gl_api" => match GlApi::parse(value) {
                            Some(api) => config.gl_api = Some(api),
                            None => warn(format!("invalid gl_api '{value}' (auto, desktop or es)")),
                        },
                        // `shader=xbrz` is the old spelling of
                        // `upscaler=xbrz` without a look.
                        "shader" if Upscaler::parse(value) == Some(Upscaler::Xbrz) => {
                            config.shader = Some(Shader::None);
                            config.shader_upscaler = Some(Upscaler::Xbrz);
                        }
                        "shader" => match Shader::parse(value) {
                            Some(shader) => {
                                config.shader = Some(shader);
                                config.shader_upscaler = None;
                            }
                            None => warn(format!(
                                "invalid shader '{}' (none, scanlines, aperture or crt)",
                                value
                            )),
                        },
                        "upscaler" => match Upscaler::parse(value) {
                            Some(upscaler) => {
                                config.upscaler = Some(upscaler);
                                config.shader_upscaler = None;
                            }
                            None => warn(format!("invalid upscaler '{value}' (none, xbrz or 2xsai)")),
                        },
                        "crt_curvature" | "crt_glow" => match crate::video::shader::parse_amount(value) {
                            Some(percent) if key.eq_ignore_ascii_case("crt_curvature") => {
                                config.crt_curvature = Some(percent)
                            }
                            Some(percent) => config.crt_glow = Some(percent),
                            None => warn(format!("invalid {} '{}' (0 to 100)", key.to_ascii_lowercase(), value)),
                        },
                        "capture_dir" => {
                            let value = value.trim_matches('"');
                            config.capture_dir = Some(host_path(value));
                        }
                        "machine" => match Adapter::parse(value) {
                            Some(adapter) => config.machine = Some(adapter),
                            None => warn(format!(
                                "invalid machine '{}' (svga, svga_s3, svga_s3virge, \
                                 svga_s3virgevx, svga_verite, svga_voodoo3, svga_banshee, \
                                 svga_ati_3drage, svga_ati_3drage2, svga_toadforce, svga_et4000, \
                                 vga, ega, cga, tandy, pcjr or hercules)",
                                value
                            )),
                        },
                        "extra_vesa_modes" => match VesaSetup::parse_modes(value) {
                            Ok(modes) => config.extra_vesa_modes = Some(modes),
                            Err(e) => warn(format!(
                                "invalid extra_vesa_modes '{value}' (auto, none, or sizes such \
                                 as 1920x1080,1280x720x16): {e}"
                            )),
                        },
                        "vesa_memory" => match VesaSetup::parse_memory(value) {
                            Some(memory) => config.vesa_memory = Some(memory),
                            None => warn(format!(
                                "invalid vesa_memory '{value}' (auto, 4, 8, 16, 32 or 64)"
                            )),
                        },
                        "voodoo" => match parse_bool(value) {
                            Some(on) => config.voodoo = Some(on),
                            None => warn(format!("invalid voodoo '{}' (true or false)", value)),
                        },
                        "reelmagic" => match parse_bool(value) {
                            Some(on) => config.reelmagic = Some(on),
                            None => {
                                warn(format!("invalid reelmagic '{}' (true or false)", value))
                            }
                        },
                        "powervr" => match crate::powervr::Chip::parse(value) {
                            Some(chip) => config.powervr = Some(chip),
                            None => {
                                warn(format!("invalid powervr '{}' (off, pcx1 or pcx2)", value))
                            }
                        },
                        "verite_risc" => match crate::verite::Risc::parse(value) {
                            Some(risc) => config.verite_risc = Some(risc),
                            None => warn(format!("invalid verite_risc '{}' (lle or hle)", value)),
                        },
                        "verite_mhz" => match value.parse::<u32>() {
                            Ok(n) if (1..=1000).contains(&n) => config.verite_mhz = Some(n),
                            _ => warn(format!("invalid verite_mhz '{}' (1 to 1000)", value)),
                        },
                        "toadforce_memory" => match value.parse::<u32>() {
                            // Megabytes are compared: a number shifted to
                            // bytes would wrap round to a size.
                            Ok(n)
                                if crate::toadforce::regs::MEMORY_SIZES
                                    .iter()
                                    .any(|&bytes| bytes >> 20 == n) =>
                            {
                                config.toadforce_memory = Some(n)
                            }
                            _ => warn(format!(
                                "invalid toadforce_memory '{}' (32, 64 or 128)",
                                value
                            )),
                        },
                        "renderer" => match super::Renderer::parse(value) {
                            Some(renderer) => {
                                config.renderer = Some(renderer);
                                config.voodoo_renderer = None;
                                config.toadforce_renderer = None;
                                let at = Some((index + 1, line.to_string()));
                                config.renderer_lines = [at.clone(), at];
                            }
                            None => warn(format!(
                                "invalid renderer '{value}' (auto, opengl or software)"
                            )),
                        },
                        "toadforce_renderer" => match super::Renderer::parse(value) {
                            Some(renderer) => {
                                config.toadforce_renderer = Some(renderer);
                                config.renderer_lines[1] = Some((index + 1, line.to_string()));
                                config.renderer_old_lines.push((index + 1, line.to_string()));
                            }
                            None => warn(format!(
                                "invalid toadforce_renderer '{}' (auto, opengl or software)",
                                value
                            )),
                        },
                        "toadforce_scale" => match value.parse::<u32>() {
                            Ok(n) if (1..=4).contains(&n) => config.toadforce_scale = Some(n),
                            _ => warn(format!("invalid toadforce_scale '{}' (1 to 4)", value)),
                        },
                        "toadforce_gamma" => match value.to_ascii_lowercase().as_str() {
                            "off" => config.toadforce_gamma = Some(None),
                            _ => match value.parse::<f32>() {
                                Ok(g) if (0.1..=2.0).contains(&g) => {
                                    config.toadforce_gamma = Some(Some(g))
                                }
                                _ => warn(format!(
                                    "invalid toadforce_gamma '{}' (off, or 0.1 to 2)",
                                    value
                                )),
                            },
                        },
                        "toadforce_identity" => {
                            use crate::win32::identity::ToadForceIdentity;
                            match ToadForceIdentity::parse(value) {
                                Some(identity) => config.toadforce_identity = Some(identity),
                                None => warn(format!(
                                    "invalid toadforce_identity '{value}' ({})",
                                    ToadForceIdentity::ALL.map(|i| i.name()).join(" or ")
                                )),
                            }
                        }
                        "verite_rom" => {
                            let value = value.trim_matches('"');
                            let path = host_path(value);
                            config.verite_rom = (!value.is_empty()).then_some(path);
                        }
                        "verite_irq" => match value.parse::<u8>() {
                            Ok(n) if crate::verite::IRQS.contains(&n) => {
                                config.verite_irq = Some(n)
                            }
                            _ => warn(format!(
                                "invalid verite_irq '{}' (5, 7, 9, 10, 11, 12 or 15)",
                                value
                            )),
                        },
                        "powervr_filter" => match crate::powervr::tsp::Filter::parse(value) {
                            Some(filter) => config.powervr_filter = Some(filter),
                            None => warn(format!("invalid powervr_filter '{}' (auto, point or bilinear)", value)),
                        },
                        "voodoo_model" => match crate::voodoo::Model::parse(value) {
                            Some(model) => config.voodoo_model = Some(model),
                            None => warn(format!("invalid voodoo_model '{}' (voodoo1 or voodoo2)", value)),
                        },
                        "voodoo_memory" => match crate::voodoo::Board::parse(value) {
                            Some(board) => config.voodoo_memory = Some(board),
                            None => warn(format!("invalid voodoo_memory '{}' (4, 8 or 12)", value)),
                        },
                        "voodoo_renderer" => match super::Renderer::parse(value) {
                            Some(renderer) => {
                                config.voodoo_renderer = Some(renderer);
                                config.renderer_lines[0] = Some((index + 1, line.to_string()));
                                config.renderer_old_lines.push((index + 1, line.to_string()));
                            }
                            None => warn(format!("invalid voodoo_renderer '{}' (auto, software or opengl)", value)),
                        },
                        "voodoo_texture_sampling" => match crate::voodoo::TextureSampling::parse(value) {
                            Some(sampling) => config.voodoo_texture_sampling = Some(sampling),
                            None => warn(format!("invalid voodoo_texture_sampling '{}' (default or unfiltered)", value)),
                        },
                        "voodoo_scale" => match value.parse::<u32>() {
                            Ok(n) if (1..=4).contains(&n) => config.voodoo_scale = Some(n),
                            _ => warn(format!("invalid voodoo_scale '{}' (1 to 4)", value)),
                        },
                        "voodoo_scale_shader" => match parse_bool(value) {
                            Some(on) => config.voodoo_scale_shader = Some(on),
                            None => warn(format!("invalid voodoo_scale_shader '{}' (true or false)", value)),
                        },
                        "voodoo_dither" => match parse_bool(value) {
                            Some(on) => config.voodoo_dither = Some(on),
                            None => warn(format!(
                                "invalid voodoo_dither '{}' (true or false)",
                                value
                            )),
                        },
                        "voodoo_glide_file" => {
                            match crate::voodoo::overlay::GlideFile::parse(value) {
                                Some(file) => config.voodoo_glide_file = Some(file),
                                None => warn(format!(
                                    "invalid voodoo_glide_file '{}' (ask, card or game)",
                                    value
                                )),
                            }
                        }
                        "voodoo_readback" => match value.to_ascii_lowercase().as_str() {
                            "exact" => config.voodoo_readback_gpu = Some(false),
                            "gpu" => config.voodoo_readback_gpu = Some(true),
                            _ => warn(format!(
                                "invalid voodoo_readback '{}' (exact or gpu)",
                                value
                            )),
                        },
                        "voodoo_msaa" => match value.to_ascii_lowercase().as_str() {
                            "off" | "1" => config.voodoo_msaa = Some(1),
                            "2" | "4" | "8" => config.voodoo_msaa = value.parse().ok(),
                            _ => warn(format!("invalid voodoo_msaa '{}' (off, 2, 4 or 8)", value)),
                        },
                        "voodoo_anisotropy" => match value.to_ascii_lowercase().as_str() {
                            "off" | "1" => config.voodoo_anisotropy = Some(1),
                            "2" | "4" | "8" | "16" => config.voodoo_anisotropy = value.parse().ok(),
                            _ => warn(format!("invalid voodoo_anisotropy '{}' (off, 2, 4, 8 or 16)", value)),
                        },
                        // Also `voodoo_fps_cap`, the old name, from when
                        // only the 3dfx card's swaps were capped.
                        "fps_cap" => match crate::frame_cap::parse(value) {
                            Some(cap) => config.fps_cap = Some(cap),
                            None => warn(format!(
                                "invalid {} '{}' (auto, off, or 10 to 240)",
                                key.to_ascii_lowercase(),
                                value
                            )),
                        },
                        "voodoo_gamma" => match value.to_ascii_lowercase().as_str() {
                            "off" => config.voodoo_gamma = Some(None),
                            _ => match value.parse::<f32>() {
                                Ok(g) if (0.1..=2.0).contains(&g) => config.voodoo_gamma = Some(Some(g)),
                                _ => warn(format!("invalid voodoo_gamma '{}' (off, or 0.1 to 2)", value)),
                            },
                        },
                        "post" => match crate::post::PostMode::parse(value) {
                            Some(post) => config.post = Some(post),
                            None => warn(format!("invalid post '{}' (off, quick or full)", value)),
                        },
                        "monitor_effects" => match crate::video::power::MonitorEffects::parse(value) {
                            Some(effects) => config.monitor_effects = Some(effects),
                            None => warn(format!("invalid monitor_effects '{}' (off, picture, sound or on)", value)),
                        },
                        "monochrome" => match Monochrome::parse(value) {
                            Some(mono) => config.monochrome = Some(mono),
                            None => warn(format!("invalid monochrome '{}' (off, white, amber or green)", value)),
                        },
                        "composite" => match CompositeMode::parse(value) {
                            Some(mode) => config.composite = Some(mode),
                            None => warn(format!("invalid composite '{}' (auto, on or off)", value)),
                        },
                        "composite_era" => match CompositeEra::parse(value) {
                            Some(era) => config.composite_era = Some(era),
                            None => warn(format!("invalid composite_era '{}' (old or new)", value)),
                        },
                        "cycles" => match CpuSpeed::parse(value) {
                            Ok(speed) => config.cycles = Some(speed),
                            Err(e) => warn(e),
                        },
                        "auto_fps" => match crate::timer::parse_auto_fps(value) {
                            Ok(fps) => config.auto_fps = Some(fps),
                            Err(e) => warn(e),
                        },
                        "auto_busy_os" => match parse_bool(value) {
                            Some(on) => config.auto_busy_os = Some(on),
                            None => {
                                warn(format!("invalid auto_busy_os '{}' (true or false)", value))
                            }
                        },
                        "memsize" => match parse_memsize(value) {
                            Ok(mb) => config.memsize = Some(mb),
                            Err(e) => warn(e),
                        },
                        "ems" | "umb" | "dpmi" | "dos_high" => match parse_bool(value) {
                            Some(on) if key.eq_ignore_ascii_case("ems") => config.ems = Some(on),
                            Some(on) if key.eq_ignore_ascii_case("umb") => config.umb = Some(on),
                            Some(on) if key.eq_ignore_ascii_case("dos_high") => config.dos_high = Some(on),
                            Some(on) => config.dpmi = Some(on),
                            None => warn(format!("invalid {} '{}' (true or false)", key, value)),
                        },
                        "builtin_windows" => match Win32Mode::parse(value) {
                            Some(mode) => config.win32 = Some(mode),
                            None => warn(format!(
                                "invalid {lower} '{value}' (auto, true or false)"
                            )),
                        },
                        "open_games_after_setup" => match parse_bool(value) {
                            Some(on) => config.win32_setup_list = Some(on),
                            None => warn(format!("invalid {} '{}' (true or false)", key, value)),
                        },
                        "windows_dll_folder" => {
                            let value = value.trim_matches('"');
                            let path = host_path(value);
                            config.win32_dlls = (!value.is_empty()).then_some(path);
                        }
                        "windows_replaced_dlls" => {
                            config.win32_dlls_replace = Some(super::settings::dll_names(value));
                        }
                        "windows_version" => match WindowsVersion::parse(value) {
                            Some(version) => config.win32_version = Some(version),
                            None => warn(format!("invalid {lower} '{value}' (95, 98 or 98se)")),
                        },
                        "windows_locale" => match Win32Locale::parse(value) {
                            Some(locale) => config.win32_locale = Some(locale),
                            None => warn(format!(
                                "invalid {} '{}' (one of {})",
                                lower,
                                value,
                                Win32Locale::ALL.map(Win32Locale::name).join(", ")
                            )),
                        },
                        "windows_indeo3_dither" => match Indeo3Dither::parse(value) {
                            Some(dither) => config.win32_indeo3_dither = Some(dither),
                            None => warn(format!("invalid {lower} '{value}' (codec or smooth)")),
                        },
                        "windows_fonts" => match Win32Fonts::parse(value, base_dir, home) {
                            Some(fonts) => config.win32_fonts = Some(fonts),
                            None => warn(format!(
                                "invalid {lower} '{value}' (auto, liberation or a folder)"
                            )),
                        },
                        "windows_shims" => match crate::win32::shims::by_name(value) {
                            Some(set) => config.win32_shims = Some(set),
                            None => warn(format!(
                                "invalid {} '{}' (one of {})",
                                lower,
                                value,
                                crate::win32::shims::SETS
                                    .iter()
                                    .map(|(name, _)| *name)
                                    .collect::<Vec<_>>()
                                    .join(", ")
                            )),
                        },
                        "window_timers" => match WindowTimers::parse(value) {
                            Some(timers) => config.window_timers = Some(timers),
                            None => warn(format!("invalid {lower} '{value}' (win98 or fast)")),
                        },
                        "windows_color_depth" => match DesktopDepth::parse(value) {
                            Some(depth) => config.win32_depth = Some(depth),
                            None => warn(format!(
                                "invalid {lower} '{value}' (auto, 8, 16, 24 or 32)"
                            )),
                        },
                        "windows_resolution" => match DesktopSize::parse(value) {
                            Some(size) => config.win32_desktop = Some(Some(size)),
                            None if value.trim().eq_ignore_ascii_case("auto") => {
                                config.win32_desktop = Some(None)
                            }
                            None => warn(format!(
                                "invalid {lower} '{value}' (auto, 640x480, 800x600 or 1024x768)"
                            )),
                        },
                        "windows_call_log" => match Win32Trace::parse(value) {
                            Some(trace) => config.win32_trace = Some(trace),
                            None => warn(format!(
                                "invalid {lower} '{value}' (all, collapsed or off)"
                            )),
                        },
                        "ide_hard_disks" => match parse_bool(value) {
                            Some(on) => config.ide_hard_disks = Some(on),
                            None => warn(format!("invalid ide_hard_disks '{}' (true or false)", value)),
                        },
                        "boot_cdrom" => match parse_bool(value) {
                            Some(on) => config.boot_cdrom = Some(on),
                            None => warn(format!("invalid boot_cdrom '{}' (true or false)", value)),
                        },
                        "floppy_controller" => match parse_bool(value) {
                            Some(on) => config.floppy_controller = Some(on),
                            None => warn(format!("invalid floppy_controller '{}' (true or false)", value)),
                        },
                        "ansi_sys" => match parse_bool(value) {
                            Some(on) => config.ansi_sys = Some(on),
                            None => warn(format!("invalid ansi_sys '{}' (true or false)", value)),
                        },
                        "dos_version" => match DosVersion::parse(value) {
                            Some(version) => config.dos_version = Some(version),
                            None => warn(format!("invalid dos_version '{}' (such as 5.00, 6.22 or 7.10)", value)),
                        },
                        "core" => match CoreMode::parse(value) {
                            Ok(core) => config.core = Some(core),
                            Err(e) => warn(e),
                        },
                        "fpu" => match value.to_ascii_lowercase().as_str() {
                            "exact" => config.fpu_fast = Some(false),
                            "fast" => config.fpu_fast = Some(true),
                            _ => warn(format!("invalid fpu '{}' (exact or fast)", value)),
                        },
                        "mouse_capture_messages" => match parse_bool(value) {
                            Some(on) => config.mouse_capture_messages = Some(on),
                            None => warn(format!("invalid mouse_capture_messages '{}' (true or false)", value)),
                        },
                        "mouse_menu_hold" => match parse_bool(value) {
                            Some(on) => config.mouse_menu_hold = Some(on),
                            None => warn(format!("invalid mouse_menu_hold '{}' (true or false)", value)),
                        },
                        "pad_menu_hold" => match parse_bool(value) {
                            Some(on) => config.pad_menu_hold = Some(on),
                            None => warn(format!("invalid pad_menu_hold '{}' (true or false)", value)),
                        },
                        "pad_keyboard_hold" => match parse_bool(value) {
                            Some(on) => config.pad_keyboard_hold = Some(on),
                            None => warn(format!(
                                "invalid pad_keyboard_hold '{}' (true or false)",
                                value
                            )),
                        },
                        "pause_in_settings" => match crate::config::PauseInSettings::parse(value) {
                            Some(pause) => config.pause_in_settings = Some(pause),
                            None => warn(format!(
                                "invalid pause_in_settings '{}' (all, not_mixer_stats, true or false)",
                                value
                            )),
                        },
                        "priority" => match crate::priority::Priority::parse(value) {
                            Some(priority) => config.priority = Some(priority),
                            None => {
                                warn(format!("invalid priority '{}' (auto, normal or above)", value))
                            }
                        },
                        "version_check" => match parse_version_check(value) {
                            Some(setting) => config.version_check = Some(setting),
                            None => warn(format!(
                                "invalid version_check '{}' (true, false or never)",
                                value
                            )),
                        },
                        "guest_mounts" => match value.to_ascii_lowercase().as_str() {
                            "inside" => config.guest_mounts_anywhere = false,
                            "anywhere" => config.guest_mounts_anywhere = true,
                            _ => {
                                warn(format!("invalid guest_mounts '{value}' (inside or anywhere)"))
                            }
                        },
                        "run_lock" => match parse_run_lock(value, base_dir, home) {
                            Ok(setting) => config.run_lock = setting,
                            Err(e) => warn(e),
                        },
                        "almanac_auto_lookup" => match crate::almanac_note::Setting::parse(value) {
                            Some(setting) => config.almanac = Some(setting),
                            None => warn(format!(
                                "invalid {} '{}' (ask, apply, off or never)",
                                key.to_ascii_lowercase(),
                                value
                            )),
                        },
                        "almanac_auto" => match parse_bool(value) {
                            Some(on) => config.almanac_auto = Some(on),
                            None => {
                                warn(format!("invalid almanac_auto '{}' (true or false)", value))
                            }
                        },
                        "mouse_autocapture" => match parse_bool(value) {
                            Some(on) => config.mouse_autocapture = Some(on),
                            None => warn(format!("invalid mouse_autocapture '{}' (true or false)", value)),
                        },
                        "mouse_sensitivity" => match parse_mouse_sensitivity(value) {
                            Ok(multiplier) => config.mouse_sensitivity = Some(multiplier),
                            Err(message) => warn(message),
                        },
                        "rewind" => match parse_bool(value) {
                            Some(on) => config.rewind = Some(on),
                            None => warn(format!("invalid rewind '{}' (true or false)", value)),
                        },
                        "idle_skip" => match parse_bool(value) {
                            Some(on) => config.idle_skip = Some(on),
                            None => warn(format!("invalid idle_skip '{}' (true or false)", value)),
                        },
                        // `true`, `false`, or the only fixes allowed
                        // (`none`: no fix). A value that names no fix,
                        // such as `,`, is no list, and leaves the setting
                        // as it was. An empty one is the default (above).
                        "game_fixes" => {
                            let names = super::settings::fix_names(value);
                            match parse_bool(value) {
                                Some(on) => {
                                    config.game_fixes = Some(on);
                                    config.game_fixes_only = None;
                                }
                                None if value.eq_ignore_ascii_case("none") => {
                                    config.game_fixes = Some(true);
                                    config.game_fixes_only = Some(Vec::new());
                                }
                                None if names.is_empty() => warn(format!(
                                    "invalid game_fixes '{}' (true, false, none or fix names)",
                                    value
                                )),
                                None => {
                                    errors.extend(unknown_fixes(index, "game_fixes", &names));
                                    config.game_fixes = Some(true);
                                    config.game_fixes_only = Some(names);
                                }
                            }
                        }
                        "game_fixes_off" => {
                            let names = super::settings::fix_names(value);
                            errors.extend(unknown_fixes(index, "game_fixes_off", &names));
                            config.game_fixes_off = Some(names);
                        }
                        "bypass_wrappers" => match parse_bool(value) {
                            Some(on) => config.bypass_wrappers = Some(on),
                            None => warn(format!(
                                "invalid bypass_wrappers '{}' (true or false)",
                                value
                            )),
                        },
                        "known_good_notice" => match parse_bool(value) {
                            Some(on) => config.known_good_notice = Some(on),
                            None => warn(format!(
                                "invalid known_good_notice '{}' (true or false)",
                                value
                            )),
                        },
                        "idle_hint" => match parse_bool(value) {
                            Some(on) => config.idle_hint = Some(on),
                            None => warn(format!("invalid idle_hint '{}' (true or false)", value)),
                        },
                        "record_ui" => match parse_bool(value) {
                            Some(on) => config.record_ui = Some(on),
                            None => warn(format!("invalid record_ui '{}' (true or false)", value)),
                        },
                        "record_shader" => match parse_bool(value) {
                            Some(on) => config.record_shader = Some(on),
                            None => warn(format!("invalid record_shader '{}' (true or false)", value)),
                        },
                        "rewind_memory" => match value.parse::<usize>() {
                            Ok(mb) if (16..=4096).contains(&mb) => config.rewind_memory = Some(mb),
                            _ => warn(format!("invalid rewind_memory '{}' (16 to 4096 MB)", value)),
                        },
                        "rewind_interval" => match value.parse::<f64>() {
                            Ok(secs) if (0.25..=60.0).contains(&secs) => {
                                config.rewind_interval = Some((secs * 1000.0).round() as u32)
                            }
                            _ => warn(format!("invalid rewind_interval '{}' (0.25 to 60 seconds)", value)),
                        },
                        "keyboard_layout" => match LayoutSetting::parse(value) {
                            Some(layout) => config.keyboard_layout = Some(layout),
                            None => warn(format!("invalid keyboard_layout '{}' (auto or a KEYB code such as us, gr, fr)", value)),
                        },
                        "cpu" => match value.to_ascii_lowercase().as_str() {
                            "386" => config.cpu = Some(CpuModel::I386),
                            "486" => config.cpu = Some(CpuModel::I486),
                            "pentium" | "586" => config.cpu = Some(CpuModel::Pentium),
                            "pentium_mmx" | "pentiummmx" | "mmx" => config.cpu = Some(CpuModel::PentiumMmx),
                            "k6_2" | "k6-2" | "k62" => config.cpu = Some(CpuModel::K6_2),
                            "pentium_pro" | "pentiumpro" | "ppro" | "686" => config.cpu = Some(CpuModel::PentiumPro),
                            "pentium_ii" | "pentiumii" | "pentium2" => config.cpu = Some(CpuModel::PentiumII),
                            "pentium_iii" | "pentiumiii" | "pentium3" => config.cpu = Some(CpuModel::PentiumIII),
                            _ => warn(format!(
                                "invalid cpu '{}' (386, 486, pentium, pentium_mmx, k6_2, pentium_pro, pentium_ii or pentium_iii)",
                                value
                            )),
                        },
                        "hard_disk_speed" | "floppy_disk_speed" => match DiskSpeed::parse(value) {
                            Some(speed) if key.eq_ignore_ascii_case("hard_disk_speed") => {
                                config.disk.hard_disk_speed = speed
                            }
                            Some(speed) => config.disk.floppy_disk_speed = speed,
                            None => warn(format!("invalid {} '{}' (maximum, fast, medium or slow)", key, value)),
                        },
                        "cd_pregap" => match crate::diskio::CdPregap::parse(value) {
                            Some(pregap) => config.disk.cd_pregap = pregap,
                            None => warn(format!("invalid cd_pregap '{value}' (auto, zeros or unreadable)")),
                        },
                        "cd_speed" => match crate::diskio::CdSpeed::parse(value) {
                            Some(speed) => config.disk.cd_speed = speed,
                            None => warn(format!("invalid cd_speed '{value}' (max, or 1x to 72x)")),
                        },
                        _ => warn(format!("unknown setting '{}'", key)),
                    }
                    continue;
                }

                if section == Section::Mixer {
                    let mixer = &mut config.mixer;
                    match key.to_ascii_lowercase().as_str() {
                        "speaker_filter" => match parse_bool(value) {
                            Some(on) => mixer.speaker_filter = on,
                            None => warn(format!("invalid speaker_filter '{}' (on or off)", value)),
                        },
                        "sb_filter" => match SbFilter::parse(value) {
                            Some(filter) => mixer.sb_filter = filter,
                            None => warn(format!("invalid sb_filter '{}' (auto or off)", value)),
                        },
                        "sb_coupling" => match parse_bool(value) {
                            Some(on) => mixer.sb_coupling = on,
                            None => warn(format!("invalid sb_coupling '{}' (on or off)", value)),
                        },
                        "reverb" => match ReverbPreset::parse(value) {
                            Some(preset) => mixer.reverb = preset,
                            None => warn(format!("invalid reverb '{}' (off, tiny, small, medium, large or huge)", value)),
                        },
                        "chorus" => match ChorusPreset::parse(value) {
                            Some(preset) => mixer.chorus = preset,
                            None => warn(format!("invalid chorus '{}' (off, light, normal or strong)", value)),
                        },
                        "reverb_mix" | "chorus_mix" => match crate::mixer::parse_mix(value) {
                            Ok(mix) if key.eq_ignore_ascii_case("reverb_mix") => mixer.reverb_mix = mix,
                            Ok(mix) => mixer.chorus_mix = mix,
                            Err(e) => warn(format!("{}: {}", key.to_ascii_lowercase(), e)),
                        },
                        "audio_output" => match crate::audio::OutputChoice::parse(value) {
                            Some(output) => config.audio_output = output,
                            None => warn(format!(
                                "invalid audio_output '{}' (auto, sdl or null)",
                                value
                            )),
                        },
                        "blocksize" => match crate::audio::parse_blocksize(value) {
                            Ok(frames) => config.audio_buffer.blocksize = frames,
                            Err(e) => warn(e),
                        },
                        "prebuffer" => match crate::audio::parse_prebuffer(value) {
                            Ok(ms) => config.audio_buffer.prebuffer = ms,
                            Err(e) => warn(e),
                        },
                        _ => match Channel::parse(key) {
                            Some(channel) => match crate::mixer::parse_level(value) {
                                Ok(percent) => mixer.set_level(channel, percent),
                                Err(e) => warn(format!("{}: {}", channel.key(), e)),
                            },
                            None => warn(format!("unknown setting '{}'", key)),
                        },
                    }
                    continue;
                }

                if section == Section::Gamepad {
                    config.game_pad.push((key.to_ascii_lowercase(), value.to_string()));
                    continue;
                }

                if section == Section::Touch {
                    if let Err(problem) = config.game_touch.set(key, value) {
                        warn(problem);
                    }
                    continue;
                }

                if section == Section::Launch {
                    launch_lines.push((key.to_ascii_lowercase(), value.to_string()));
                    continue;
                }

                if section == Section::Install {
                    config.game_install.push((key.to_ascii_lowercase(), value.to_string()));
                    continue;
                }

                if section == Section::Game {
                    match key.to_ascii_lowercase().as_str() {
                        "name" if !value.is_empty() => config.game_name = Some(value.to_string()),
                        "launcher" if !value.is_empty() => {
                            config.game_launcher =
                                Some(crate::mount::expand_host_path(value, base_dir, home));
                        }
                        "name" => warn("the game's name is empty".to_string()),
                        "year" if value.is_empty() => {}
                        "year" => match crate::games::parse_year(value) {
                            Ok(year) => config.game_year = year,
                            Err(_) => warn(format!("invalid year '{}' (such as 1993)", value)),
                        },
                        "publisher" if !value.is_empty() => {
                            config.game_publisher = Some(value.to_string())
                        }
                        "publisher" => {}
                        "notes" if !value.is_empty() => config.game_notes = Some(value.to_string()),
                        "notes" => {}
                        "uuid" if crate::games::valid_uuid(value) => {
                            config.game_uuid = Some(value.to_ascii_lowercase())
                        }
                        "uuid" if value.is_empty() => {}
                        "uuid" => warn(format!("invalid uuid '{}'", value)),
                        "achievements" if !value.is_empty() => config.game_achievements = Some(value.to_string()),
                        "achievements" => {}
                        "manual" if !value.is_empty() => config.game_manuals.push(value.to_string()),
                        "manual" => {}
                        "source" if !value.is_empty() => config.game_source = Some(value.to_string()),
                        "input" if !value.is_empty() => config.game_input = Some(value.to_string()),
                        "os" if !value.is_empty() => config.game_os = Some(value.to_string()),
                        "os" => {}
                        "windows" => match value.to_ascii_lowercase().as_str() {
                            "builtin" | "image" => {
                                config.game_windows = Some(value.to_ascii_lowercase())
                            }
                            _ => warn(format!("invalid windows '{}' (builtin or image)", value)),
                        },
                        "input" => {}
                        "variants" => match parse_bool(value) {
                            Some(on) => config.game_variants = on,
                            None => warn(format!("invalid variants '{}' (true or false)", value)),
                        },
                        "source" => {}
                        "checked" if !value.is_empty() => {
                            config.game_checked = Some(value.to_string());
                        }
                        "checked" => {}
                        "parents" => {
                            let whole = |path| crate::mount::expand_host_path(path, base_dir, home);
                            let paths = value.split('|').filter(|path| !path.is_empty());
                            config.game_parents = paths.map(whole).collect();
                        }
                        "overlay" => match parse_bool(value) {
                            Some(on) => config.game_overlay = on,
                            None => warn(format!("invalid overlay '{}' (true or false)", value)),
                        },
                        _ => warn(format!("unknown setting '{}'", key)),
                    }
                    continue;
                }

                if section == Section::Joystick {
                    match key.to_ascii_lowercase().as_str() {
                        "joysticktype" => match JoystickType::parse(value) {
                            Some(kind) => config.joystick.kind = kind,
                            None => warn(format!("invalid joysticktype '{}' (auto, 4axis, 2axis, mouse or none)", value)),
                        },
                        "deadzone" => match crate::joystick::parse_deadzone(value) {
                            Ok(percent) => config.joystick.deadzone = percent,
                            Err(e) => warn(e),
                        },
                        "pad" => match crate::joystick::PadMode::parse(value) {
                            Some(mode) => config.joystick.pad = mode,
                            None => {
                                warn(format!("invalid pad '{}' (auto, joystick or keys)", value))
                            }
                        },
                        "padmouse" => match parse_bool(value) {
                            Some(on) => config.joystick.pad_mouse = on,
                            None => warn(format!("invalid padmouse '{}' (true or false)", value)),
                        },
                        _ => warn(format!("unknown setting '{}'", key)),
                    }
                    continue;
                }

                if section == Section::Network {
                    if let Err(e) = config.network.set(key, value) {
                        warn(e);
                    }
                    continue;
                }

                if section == Section::Serial {
                    if let Err(e) = config.serial.set(key, value) {
                        warn(e);
                    }
                    continue;
                }

                if section == Section::Phonebook {
                    match crate::serial::phonebook::parse_line(key, value) {
                        Ok(entry) => config.serial.phonebook.push(entry),
                        Err(e) => warn(e),
                    }
                    continue;
                }

                if section == Section::Printer {
                    if let Err(e) = config.printer.set(key, value, home) {
                        warn(e);
                    } else if crate::hostdirs::portable().is_some() && !value.is_empty() {
                        match key.to_ascii_lowercase().as_str() {
                            "docpath" => {
                                config.printer.docpath = host_path(value.trim_matches('"'))
                            }
                            "fontpath" => {
                                config.printer.fontpath = Some(host_path(value.trim_matches('"')))
                            }
                            _ => {}
                        }
                    }
                    continue;
                }

                if section == Section::Achievements {
                    if let Err(e) = config.achievements.set(key, value) {
                        warn(e);
                    }
                    continue;
                }

                if section == Section::Shell {
                    if let Err(e) = config.shell.set(key, value) {
                        warn(e);
                    }
                    continue;
                }

                if section == Section::Vfx1 {
                    if let Err(e) = config.vfx1.set(key, value) {
                        warn(e);
                    }
                    continue;
                }

                if section == Section::Hotkeys {
                    if let Err(e) = config.hotkeys.set(key, value) {
                        warn(e);
                    }
                    continue;
                }

                if section == Section::Vr {
                    vr_before_auto &= !key.eq_ignore_ascii_case("msaa");
                    if let Err(e) = config.vr.set(key, value, base_dir) {
                        warn(e);
                    }
                    continue;
                }

                if section == Section::Sound {
                    let lower = key.to_ascii_lowercase();
                    if matches!(lower.as_str(), "hard_disk_noise" | "floppy_disk_noise") {
                        match NoiseMode::parse(value) {
                            Some(mode) if lower == "hard_disk_noise" => config.disk.hard_disk_noise = mode,
                            Some(mode) => config.disk.floppy_disk_noise = mode,
                            None => warn(format!("invalid {} '{}' (off, seek-only or on)", key, value)),
                        }
                    } else if let Err(e) = config.sound.set(key, value, base_dir, home) {
                        warn(e);
                    }
                    continue;
                }

                let Some(drive) = parse_drive_name(key) else {
                    warn(format!("invalid drive letter '{}'", key));
                    continue;
                };
                let letter = key.trim_end_matches(':').to_ascii_uppercase();
                if drive == DRIVE_Z {
                    warn("drive Z: is reserved".to_string());
                    continue;
                }
                let twice = |config: &super::Config, drive| {
                    config.drive(drive).is_some() || (drive == DRIVE_C && config.empty_c)
                };
                if drive == DRIVE_C && value.is_empty() {
                    if twice(&config, drive) {
                        warn("drive C: defined twice, using the last one".to_string());
                        config.drives.retain(|s| s.drive != drive);
                    }
                    config.empty_c = true;
                    continue;
                }
                match tokenize(value).and_then(|t| parse_mount_spec(drive, &t, base_dir, home)) {
                    Ok(spec) => {
                        // -fs none makes C: the disk mounted as 2.
                        let drive = spec.drive;
                        if twice(&config, drive) {
                            warn(format!(
                                "drive {} defined twice, using the last one",
                                crate::disk::drive_name(drive)
                            ));
                            config.drives.retain(|s| s.drive != drive);
                        }
                        config.empty_c &= drive != DRIVE_C;
                        config.drives.push(spec);
                    }
                    Err(e) => warn(format!("drive {}: {}", letter, e)),
                }
            }
        }
    }
    if let Some(sets) = said.sets.last().filter(|_| warnings.len() + errors.len() == messages) {
        config.named.extend(sets);
    }
    if said.defaults.contains(&("emulator", "upscaler")) {
        // Not the one a look `xbrz` before that line set.
        config.shader_upscaler = None;
    }
    config.defaults = said.defaults;
    let cards = |sound: &SoundConfig| [sound.gus.enabled, sound.adlibgold_installed];
    let asked = cards(&config.sound);
    warnings.extend(config.sound.check());
    let keys = [("sound", "gus"), ("sound", "adlibgold")];
    let no_room = asked.into_iter().zip(cards(&config.sound)).zip(keys);
    let no_room = no_room.filter(|((asked, there), _)| asked != there);
    config.no_room = no_room.map(|(_, key)| key).collect();
    // The [launch] section's commands go after the [autoexec] lines.
    let (launch, launch_warnings, launch_errors) = crate::launch::parse(&launch_lines);
    warnings.extend(launch_warnings);
    config.errors.extend(launch_errors);
    config.errors.extend(errors);
    if launch_seen && launch_lines.is_empty() {
        config.errors.push(
            "[launch] has no game= (the program that starts the game), and no installer= to run \
             without it"
                .to_string(),
        );
    }
    if let Some(launch) = &launch {
        config.autoexec.extend(launch.commands());
    }
    match launch {
        Some(launch) if launch.game.is_empty() => config.installs = Some(launch),
        launch => config.launch = launch,
    }
    // A drive of the user's own takes the letter of the built-in Ultrasound
    // software.
    if let Some(drive) = config.sound.gus.drive.filter(|_| config.sound.gus.enabled)
        && config.drive(drive).is_some()
    {
        let letter = crate::disk::drive_letter(drive);
        warnings.push(format!(
            "[sound]: gusdrive {}: is mounted in [drives]; the built-in Ultrasound software is left out",
            letter
        ));
        config.sound.gus.drive = None;
    }
    // More memory than the CPU's machines took is as much as they did.
    let cpu = config.cpu_model();
    if let Some(mb) = config.memsize.filter(|&mb| mb > cpu.max_memsize()) {
        warnings.push(format!("memsize {} MB is more than a {} takes: {} MB", mb, cpu.describe(), cpu.max_memsize()));
    }
    // Modes that the card doesn't take, or hasn't the memory for.
    let vesa = VesaSetup {
        modes: config.extra_vesa_modes.clone().unwrap_or_default(),
        memory: config.vesa_memory.unwrap_or_default(),
    };
    let toadforce_memory = config
        .toadforce_memory
        .map_or(crate::toadforce::regs::DEFAULT_MEMORY, |mb| mb << 20);
    warnings.extend(vesa.problems(config.machine.unwrap_or_default(), toadforce_memory));
    if vr_before_auto {
        config.vr.from_before_auto();
    }
    // Two actions on one key, of the lines and the profile together.
    warnings.extend(config.hotkeys.resolve().1);
    // Lines that ask for the 3dfx cards on OpenGL and the ToadForce in
    // software, which `renderer` has no value for, are an error. One
    // card's part may come from a `renderer` line of this text before the
    // other's old line; text read over other settings is checked alone.
    config.errors.extend(config.renderer_conflict(|number| format!("line {number}")));
    // The old settings are read, with a warning that they will stop
    // working, which names the line to write in their place.
    if let Some(value) = config.renderer() {
        warnings.extend(config.renderer_deprecation(value));
    }
    config.warnings = warnings;
    config
}
