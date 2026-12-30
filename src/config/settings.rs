//! The settings in effect, and every setting as the file writes it.

use super::{
    AspectRatio, Config, DesktopDepth, DesktopSize, DosVersion, Filter, GlApi, Indeo3Dither,
    Section, SoundConfig, Win32Fonts, Win32Locale, Win32Mode, Win32Trace, WindowTimers,
    WindowsVersion,
};
use crate::cpu::{CoreMode, CpuModel};
use crate::diskio::DiskSettings;
use crate::joystick::JoystickSettings;
use crate::keylayout::LayoutSetting;
use crate::mixer::{Channel, MixerSettings};
use crate::mount::contract_home;
use crate::timer::CpuSpeed;
use crate::video::adapter::{Adapter, VideoSetup};
use crate::video::composite::CompositeSettings;
use crate::video::mono::Monochrome;
use crate::video::shader::{CrtSettings, Shader, Upscaler};
use std::path::{Path, PathBuf};

/// The settings in effect: the configuration with every value that is not
/// set filled in with its default.
#[derive(Debug, Clone, PartialEq)]
pub struct Settings {
    /// The settings somebody chose although they equal the default.
    pub chosen: super::Chosen,
    pub scale: u32,
    pub fullscreen: bool,
    pub aspect: AspectRatio,
    pub vrr: bool,
    /// How many times bigger the settings window and the overlays are
    /// drawn, 0 for auto (`ui_scale`, `config_ui::draw::zoom`).
    pub ui_scale: u8,
    /// The most frames a second a program may show, on any card
    /// (`fps_cap`).
    pub fps_cap: crate::frame_cap::Cap,
    pub filter: Filter,
    /// The OpenGL the window asks for first (`gl_api`).
    pub gl_api: GlApi,
    /// What scales the native picture 2x before the look (`upscaler`).
    pub upscaler: Upscaler,
    pub shader: Shader,
    /// The CRT look's own settings.
    pub crt: CrtSettings,
    pub monochrome: Monochrome,
    pub monitor_effects: crate::video::power::MonitorEffects,
    pub post: crate::post::PostMode,
    /// The CGA's composite monitor.
    pub composite: CompositeSettings,
    pub machine: Adapter,
    /// What draws the 3D cards; `voodoo_renderer()` and
    /// `toadforce_renderer()` give what draws each card.
    pub renderer: super::Renderer,
    /// The 3dfx card.
    pub voodoo: crate::voodoo::VoodooSettings,
    /// The PowerVR card, if there is one, and how it filters textures.
    pub powervr: Option<crate::powervr::Chip>,
    /// The ReelMagic MPEG-1 card (`reelmagic`).
    pub reelmagic: bool,
    pub powervr_filter: crate::powervr::tsp::Filter,
    /// The Rendition Vérité's RISC, its speed, board ROM and interrupt.
    pub verite: crate::verite::VeriteSettings,
    /// The megabytes of memory a ToadForce has.
    pub toadforce_memory: u32,
    /// How many times the card's resolution OpenGL draws a ToadForce's
    /// picture at.
    pub toadforce_scale: u32,
    /// The gamma a ToadForce's picture is shown with, after the card's
    /// own ramp, or None for none.
    pub toadforce_gamma: Option<f32>,
    /// The identity the built-in Windows reports for a ToadForce.
    pub toadforce_identity: crate::win32::identity::ToadForceIdentity,
    /// The modes and the memory of the VESA BIOS (`extra_vesa_modes`,
    /// `vesa_memory`).
    pub vesa: crate::video::vesa_setup::VesaSetup,
    /// Where screenshots and recordings go; relative to the working
    /// directory.
    pub capture_dir: PathBuf,
    /// Whether screenshots and video and animation recordings show the
    /// settings window and the performance overlay, or the picture alone.
    pub record_ui: bool,
    /// Whether screenshots and video recordings show the picture through
    /// the CRT shader, as the window does, or plain.
    pub record_shader: bool,
    pub cycles: CpuSpeed,
    /// The frame rate `cycles=auto` aims for, or None for the display's
    /// refresh rate.
    pub auto_fps: Option<u32>,
    /// `cycles=auto` gives a program that keeps an idling system busy all
    /// the host has (`autospeed`).
    pub auto_busy_os: bool,
    /// The processor as `cpu` sets it, or None while it isn't set: the
    /// machine then has `default_cpu`'s for its display adapter.
    /// `cpu_model` is the model either way.
    pub cpu: Option<CpuModel>,
    pub core: CoreMode,
    /// The FPU adds and subtracts as the host does (`fpu=fast`): faster,
    /// not exact (`Cpu::fpu_fast`).
    pub fpu_fast: bool,
    /// RAM in MB as `memsize` sets it, or None while it isn't set: the
    /// machine then has what `default_memsize` gives its CPU, its display
    /// adapter and `win32`. `memory_mb` is the size either way.
    pub memsize: Option<usize>,
    /// Expanded memory (EMS).
    pub ems: bool,
    /// Upper memory blocks.
    pub umb: bool,
    /// The DPMI host for DOS extenders.
    pub dpmi: bool,
    /// When the built-in Windows runs Win32 and Win16 programs
    /// (`builtin_windows`): on demand, always or never; see
    /// docs/builtin-windows.md.
    pub win32: Win32Mode,
    /// A host folder of Win32 DLLs (`windows_dll_folder`) that programs may
    /// load as guest code when no built-in DLL has the name, or when the
    /// built-in one is named in `windows_replaced_dlls` (lowercase, without
    /// ".dll").
    pub win32_dlls: Option<PathBuf>,
    pub win32_dlls_replace: Vec<String>,
    /// The version of Windows the built-in Windows is.
    pub win32_version: WindowsVersion,
    /// The depth of the built-in Windows' desktop.
    pub win32_depth: DesktopDepth,
    /// The size of the built-in Windows' desktop, if `windows_resolution`
    /// sets it: else the version's (`win32_desktop()`).
    pub win32_desktop: Option<DesktopSize>,
    /// The built-in Windows' system locale.
    pub win32_locale: Win32Locale,
    /// Where the built-in Windows reads the outlines of Arial, Times New
    /// Roman and Courier New from.
    pub win32_fonts: Win32Fonts,
    /// How the built-in Windows' Indeo 3 codec dithers to 8 bits.
    pub win32_indeo3_dither: Indeo3Dither,
    /// Which calls of its functions the log gets a line for.
    pub win32_trace: Win32Trace,
    /// The compatibility shims every program it starts gets: a set of
    /// an older Windows' (`win32::shims::SETS`), none by default.
    pub win32_shims: crate::win32::shims::Shims,
    /// When the window timers of Windows programs come, those that run too.
    pub window_timers: WindowTimers,
    /// DOS's tables packed below the first MCB, as DOS=HIGH leaves
    /// conventional memory, rather than spread out up to 64 KB.
    pub dos_high: bool,
    /// The DOS version programs are told.
    pub dos_version: DosVersion,
    /// DOS's console takes ANSI.SYS's escape sequences.
    pub ansi_sys: bool,
    /// A booted system's hard disks are ATA disks on the IDE channels too.
    pub ide_hard_disks: bool,
    /// A booted system has a CD-ROM drive even with no CD mounted.
    pub boot_cdrom: bool,
    /// A booted system has a floppy disk controller for its floppy drives.
    pub floppy_controller: bool,
    pub keyboard_layout: LayoutSetting,
    /// The mouse captured as it moves over the window while a program
    /// uses the mouse driver, and let go as the program's cursor leaves
    /// the screen.
    pub mouse_autocapture: bool,
    /// Relative mouse motion multiplied by 0.1 to 10.0 (default 1.0).
    pub mouse_sensitivity: f64,
    /// Say over the picture when the mouse is captured or let go.
    pub mouse_capture_messages: bool,
    /// The right mouse button held still for one and a half seconds opens the
    /// settings window.
    pub mouse_menu_hold: bool,
    /// A gamepad's Select and Start held together for a second open the
    /// settings window, and close it; the pad then moves through it.
    pub pad_menu_hold: bool,
    /// A gamepad's Select and R held together for a second open the
    /// on-screen keyboard, and close it (config_ui/osk.rs).
    pub pad_keyboard_hold: bool,
    /// Where the machine waits while the settings window is open: on
    /// every page, on all but the Mixer and Stats pages, or on none;
    /// never while in a LAN room.
    pub pause_in_settings: crate::config::PauseInSettings,
    /// When the emulator runs above normal priority on Windows
    /// (`priority`).
    pub priority: crate::priority::Priority,
    /// Whether the settings window opens at the programs a setup typed at
    /// the prompt installed in the built-in Windows.
    pub win32_setup_list: bool,
    /// Ask rust-dos.com at startup whether there is a newer version; never
    /// in a copy shipped with a game, whose settings window leaves it out.
    pub version_check: crate::version_check::Setting,
    /// Whether the start of a game looks it up in almanac.rust-dos.com
    /// (almanac.rs, almanac_note.rs).
    pub almanac: crate::almanac_note::Setting,
    /// Rewind with held Alt+F11, and the memory in MB its states may take.
    pub rewind: bool,
    pub rewind_memory: usize,
    /// The emulated time between rewind's states, in ms.
    pub rewind_interval_ms: u32,
    /// Skip the passes of busy-wait loops that change nothing (`idle`).
    pub idle_skip: bool,
    /// Let Windows' idle calls wait for the next event (not exact).
    pub idle_hint: bool,
    /// Apply the fixes for particular games (`game_fixes`): only those of
    /// `game_fixes_only` when it is a list (from a `game_fixes` list, or
    /// `none`), and none of those named in `game_fixes_off`.
    pub game_fixes: bool,
    pub game_fixes_only: Option<Vec<String>>,
    pub game_fixes_off: Vec<String>,
    /// Leave out the known wrappers beside a game (`wrappers`).
    pub bypass_wrappers: bool,
    /// Show a notice as a game starts with a configuration that its
    /// metadata calls known-good (`known_good_notice`, metadata.rs).
    pub known_good_notice: bool,
    pub sound: SoundConfig,
    pub disk: DiskSettings,
    pub mixer: MixerSettings,
    /// What plays the sound (`audio_output`), read at startup.
    pub audio_output: crate::audio::OutputChoice,
    /// The sound waiting for the host's sound device (`blocksize` and
    /// `prebuffer`).
    pub audio_buffer: crate::audio::AudioBuffer,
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
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            chosen: super::Chosen::default(),
            scale: 1,
            fullscreen: false,
            aspect: AspectRatio::None,
            vrr: false,
            ui_scale: 0,
            fps_cap: crate::frame_cap::DEFAULT,
            filter: Filter::Sharp,
            gl_api: GlApi::Auto,
            upscaler: Upscaler::None,
            shader: Shader::None,
            crt: CrtSettings::default(),
            monochrome: Monochrome::Off,
            monitor_effects: crate::video::power::MonitorEffects::Off,
            post: crate::post::PostMode::Off,
            composite: CompositeSettings::default(),
            machine: Adapter::Svga,
            renderer: Default::default(),
            voodoo: Default::default(),
            powervr: None,
            reelmagic: false,
            powervr_filter: Default::default(),
            verite: Default::default(),
            toadforce_memory: crate::toadforce::regs::DEFAULT_MEMORY >> 20,
            toadforce_scale: 1,
            toadforce_gamma: None,
            toadforce_identity: Default::default(),
            vesa: Default::default(),
            capture_dir: crate::hostdirs::portable()
                .map_or_else(|| PathBuf::from("capture"), |p| p.data.join("capture")),
            record_ui: false,
            record_shader: false,
            cycles: CpuSpeed::default(),
            auto_fps: None,
            auto_busy_os: true,
            cpu: None,
            core: CoreMode::Auto,
            fpu_fast: false,
            memsize: None,
            ems: true,
            umb: true,
            dpmi: true,
            win32: Win32Mode::Auto,
            win32_dlls: None,
            win32_dlls_replace: Vec::new(),
            win32_version: WindowsVersion::Win95,
            win32_depth: DesktopDepth::Adapter,
            win32_desktop: None,
            win32_locale: Win32Locale::EnUs,
            win32_fonts: Win32Fonts::Auto,
            win32_indeo3_dither: Indeo3Dither::Codec,
            win32_trace: Win32Trace::Collapsed,
            win32_shims: crate::win32::shims::Shims::NONE,
            window_timers: WindowTimers::default(),
            dos_high: true,
            dos_version: DosVersion::default(),
            ansi_sys: true,
            ide_hard_disks: true,
            boot_cdrom: true,
            floppy_controller: true,
            keyboard_layout: LayoutSetting::Auto,
            mouse_autocapture: true,
            mouse_sensitivity: 1.0,
            mouse_capture_messages: true,
            mouse_menu_hold: true,
            pad_menu_hold: true,
            pad_keyboard_hold: true,
            pause_in_settings: crate::config::PauseInSettings::All,
            priority: crate::priority::Priority::Auto,
            win32_setup_list: true,
            // A Linux distribution brings its users the new versions.
            version_check: if cfg!(feature = "distro") {
                crate::version_check::Setting::Off
            } else {
                crate::version_check::Setting::On
            },
            almanac: crate::almanac_note::Setting::DEFAULT,
            rewind: false,
            rewind_memory: 256,
            rewind_interval_ms: 2000,
            idle_skip: true,
            idle_hint: false,
            game_fixes: true,
            game_fixes_only: None,
            game_fixes_off: Vec::new(),
            bypass_wrappers: true,
            known_good_notice: true,
            sound: SoundConfig::default(),
            disk: DiskSettings::default(),
            mixer: MixerSettings::default(),
            audio_output: crate::audio::OutputChoice::default(),
            audio_buffer: crate::audio::AudioBuffer::default(),
            joystick: JoystickSettings::default(),
            network: crate::net::NetSettings::default(),
            serial: crate::serial::SerialSettings::default(),
            printer: crate::printer::PrinterSettings::default(),
            achievements: Default::default(),
            shell: Default::default(),
            vr: Default::default(),
            vfx1: Default::default(),
            hotkeys: Default::default(),
        }
    }
}

/// Parse the host mouse motion multiplier, rejecting non-finite values too.
pub fn parse_mouse_sensitivity(value: &str) -> Result<f64, String> {
    value.trim().parse::<f64>().ok()
        .filter(|n| (0.1..=10.0).contains(n))
        .ok_or_else(|| format!("invalid mouse_sensitivity '{}' (0.1 to 10.0)", value))
}

impl Settings {

    /// Scale relative host mouse motion, leaving absolute positioning alone.
    pub fn mouse_motion(&self, dx: f64, dy: f64) -> (f64, f64) {
        (dx * self.mouse_sensitivity, dy * self.mouse_sensitivity)
    }

    /// The display adapter and monitor programs see: with `monochrome`, a
    /// VGA's or EGA's monitor is monochrome too (a CGA's stays colour).
    pub fn video_setup(&self) -> VideoSetup {
        let mono_monitor = match self.machine {
            Adapter::Cga | Adapter::Tandy | Adapter::Pcjr => false,
            Adapter::Hercules => true,
            _ => self.monochrome != Monochrome::Off,
        };
        VideoSetup { adapter: self.machine, mono_monitor }
    }

    /// The 3dfx card the machine has: the display adapter itself with
    /// `machine=svga_voodoo3` or `svga_banshee`, which leaves no room for
    /// the add-on card `voodoo` asks for; otherwise that one, if any.
    pub fn voodoo_board(&self) -> Option<crate::voodoo::Board> {
        self.machine.voodoo_board().or(self.voodoo.board())
    }

    /// What draws for a 3dfx card (`renderer`).
    pub fn voodoo_renderer(&self) -> super::Renderer {
        self.renderer
    }

    /// What draws a ToadForce's triangles (`renderer`).
    pub fn toadforce_renderer(&self) -> super::Renderer {
        self.renderer
    }

    /// The guest environment variables every setting asks for. A name two
    /// settings give takes the value of the later one.
    pub fn environment(&self) -> Vec<crate::env_inject::Rule> {
        let mut rules = Vec::new();
        rules.extend(self.voodoo.environment());
        rules.extend(self.vfx1.environment());
        rules
    }

    pub fn from_config(config: &Config) -> Self {
        let default = Self::default();
        let mut settings = Self {
            chosen: Default::default(),
            scale: config.scale.unwrap_or(default.scale),
            fullscreen: config.fullscreen.unwrap_or(default.fullscreen),
            aspect: config.aspect.unwrap_or(default.aspect),
            vrr: config.vrr.unwrap_or(default.vrr),
            ui_scale: config.ui_scale.unwrap_or(default.ui_scale),
            fps_cap: config.fps_cap.unwrap_or(default.fps_cap),
            filter: config.filter.unwrap_or(default.filter),
            gl_api: config.gl_api.unwrap_or(default.gl_api),
            upscaler: config.upscaler().unwrap_or(default.upscaler),
            shader: config.shader.unwrap_or(default.shader),
            crt: CrtSettings {
                curvature: config.crt_curvature.unwrap_or(default.crt.curvature),
                glow: config.crt_glow.unwrap_or(default.crt.glow),
            },
            monochrome: config.monochrome.unwrap_or(default.monochrome),
            monitor_effects: config.monitor_effects.unwrap_or(default.monitor_effects),
            post: config.post.unwrap_or(default.post),
            composite: CompositeSettings {
                mode: config.composite.unwrap_or(default.composite.mode),
                era: config.composite_era.unwrap_or(default.composite.era),
            },
            machine: config.machine.unwrap_or(default.machine),
            renderer: config.renderer().unwrap_or(default.renderer),
            voodoo: crate::voodoo::VoodooSettings {
                enabled: config.voodoo.unwrap_or(default.voodoo.enabled),
                board: {
                    // The memory asked for on the chip asked for, or the
                    // one the memory comes with.
                    let memory = config.voodoo_memory.unwrap_or(default.voodoo.board);
                    let model = config.voodoo_model.unwrap_or(memory.model());
                    crate::voodoo::Board::of(model, memory.megabytes())
                },
                texture_sampling: config.voodoo_texture_sampling.unwrap_or(default.voodoo.texture_sampling),
                scale: config.voodoo_scale.unwrap_or(default.voodoo.scale),
                scale_shader: config.voodoo_scale_shader.unwrap_or(default.voodoo.scale_shader),
                msaa: config.voodoo_msaa.unwrap_or(default.voodoo.msaa),
                anisotropy: config.voodoo_anisotropy.unwrap_or(default.voodoo.anisotropy),
                gamma: config.voodoo_gamma.unwrap_or(default.voodoo.gamma),
                dither: config.voodoo_dither.unwrap_or(default.voodoo.dither),
                gpu_reads: config
                    .voodoo_readback_gpu
                    .unwrap_or(default.voodoo.gpu_reads),
                glide_file: config.voodoo_glide_file.unwrap_or(default.voodoo.glide_file),
            },
            powervr: config.powervr.unwrap_or(default.powervr),
            reelmagic: config.reelmagic.unwrap_or(default.reelmagic),
            powervr_filter: config.powervr_filter.unwrap_or(default.powervr_filter),
            verite: crate::verite::VeriteSettings {
                risc: config.verite_risc.unwrap_or(default.verite.risc),
                mhz: config.verite_mhz.unwrap_or(default.verite.mhz),
                rom: config.verite_rom.clone().or(default.verite.rom),
                irq: config.verite_irq.unwrap_or(default.verite.irq),
            },
            toadforce_memory: config.toadforce_memory.unwrap_or(default.toadforce_memory),
            toadforce_scale: config.toadforce_scale.unwrap_or(default.toadforce_scale),
            toadforce_gamma: config.toadforce_gamma.unwrap_or(default.toadforce_gamma),
            toadforce_identity: config.toadforce_identity.unwrap_or(default.toadforce_identity),
            vesa: crate::video::vesa_setup::VesaSetup {
                modes: config.extra_vesa_modes.clone().unwrap_or(default.vesa.modes),
                memory: config.vesa_memory.unwrap_or(default.vesa.memory),
            },
            capture_dir: config.capture_dir.clone().unwrap_or(default.capture_dir),
            record_ui: config.record_ui.unwrap_or(default.record_ui),
            record_shader: config.record_shader.unwrap_or(default.record_shader),
            cycles: config.cycles.unwrap_or(default.cycles),
            auto_fps: config.auto_fps.unwrap_or(default.auto_fps),
            auto_busy_os: config.auto_busy_os.unwrap_or(default.auto_busy_os),
            cpu: config.cpu,
            core: config.core.unwrap_or(default.core),
            fpu_fast: config.fpu_fast.unwrap_or(default.fpu_fast),
            memsize: config
                .memsize
                .map(|mb| mb.min(config.cpu_model().max_memsize())),
            ems: config.ems.unwrap_or(default.ems),
            umb: config.umb.unwrap_or(default.umb),
            dpmi: config.dpmi.unwrap_or(default.dpmi),
            win32: config.win32.unwrap_or(default.win32),
            win32_dlls: config.win32_dlls.clone().or(default.win32_dlls),
            win32_dlls_replace: config
                .win32_dlls_replace
                .clone()
                .unwrap_or(default.win32_dlls_replace),
            win32_version: config.win32_version.unwrap_or(default.win32_version),
            win32_depth: config.win32_depth.unwrap_or(default.win32_depth),
            win32_desktop: config.win32_desktop.unwrap_or(default.win32_desktop),
            win32_locale: config.win32_locale.unwrap_or(default.win32_locale),
            win32_fonts: config.win32_fonts.clone().unwrap_or(default.win32_fonts),
            win32_indeo3_dither: config
                .win32_indeo3_dither
                .unwrap_or(default.win32_indeo3_dither),
            win32_trace: config.win32_trace.unwrap_or(default.win32_trace),
            win32_shims: config.win32_shims.unwrap_or(default.win32_shims),
            window_timers: config.window_timers.unwrap_or(default.window_timers),
            dos_high: config.dos_high.unwrap_or(default.dos_high),
            dos_version: config.dos_version.unwrap_or(default.dos_version),
            ansi_sys: config.ansi_sys.unwrap_or(default.ansi_sys),
            ide_hard_disks: config.ide_hard_disks.unwrap_or(default.ide_hard_disks),
            boot_cdrom: config.boot_cdrom.unwrap_or(default.boot_cdrom),
            floppy_controller: config.floppy_controller.unwrap_or(default.floppy_controller),
            mouse_autocapture: config.mouse_autocapture.unwrap_or(default.mouse_autocapture),
            mouse_sensitivity: config.mouse_sensitivity.unwrap_or(default.mouse_sensitivity),
            mouse_capture_messages: config.mouse_capture_messages.unwrap_or(default.mouse_capture_messages),
            mouse_menu_hold: config.mouse_menu_hold.unwrap_or(default.mouse_menu_hold),
            pad_menu_hold: config.pad_menu_hold.unwrap_or(default.pad_menu_hold),
            pad_keyboard_hold: config.pad_keyboard_hold.unwrap_or(default.pad_keyboard_hold),
            pause_in_settings: config.pause_in_settings.unwrap_or(default.pause_in_settings),
            priority: config.priority.unwrap_or(default.priority),
            win32_setup_list: config.win32_setup_list.unwrap_or(default.win32_setup_list),
            version_check: config.version_check.unwrap_or(default.version_check),
            almanac: config
                .almanac
                .or((config.almanac_auto == Some(true))
                    .then_some(crate::almanac_note::Setting::Apply))
                .unwrap_or(default.almanac),
            rewind: config.rewind.unwrap_or(default.rewind),
            rewind_memory: config.rewind_memory.unwrap_or(default.rewind_memory),
            rewind_interval_ms: config.rewind_interval.unwrap_or(default.rewind_interval_ms),
            idle_skip: config.idle_skip.unwrap_or(default.idle_skip),
            idle_hint: config.idle_hint.unwrap_or(default.idle_hint),
            game_fixes: config.game_fixes.unwrap_or(default.game_fixes),
            game_fixes_only: config.game_fixes_only.clone(),
            game_fixes_off: config.game_fixes_off.clone().unwrap_or(default.game_fixes_off),
            bypass_wrappers: config.bypass_wrappers.unwrap_or(default.bypass_wrappers),
            known_good_notice: config.known_good_notice.unwrap_or(default.known_good_notice),
            keyboard_layout: config.keyboard_layout.unwrap_or(default.keyboard_layout),
            sound: config.sound.clone(),
            disk: config.disk,
            mixer: config.mixer,
            audio_output: config.audio_output,
            audio_buffer: config.audio_buffer,
            joystick: config.joystick,
            network: config.network.clone(),
            serial: config.serial.clone(),
            printer: config.printer.clone(),
            achievements: config.achievements.clone(),
            shell: config.shell,
            vr: config.vr.clone(),
            vfx1: config.vfx1,
            hotkeys: config.hotkeys.clone(),
        };
        settings.chosen = super::Chosen::of(&config.named, &settings);
        settings
    }
}

/// The processor of a machine whose `cpu` isn't set, from its display
/// adapter: a 486, or with a ToadForce a Pentium III. The ToadForce's games
/// (2000 to 2002) were written for a Pentium II or better, and a card of
/// its class was never sold for a 486; `cycles=auto` takes its least speed
/// from the model (`CpuModel::auto_least`).
pub fn default_cpu(machine: Adapter) -> CpuModel {
    if machine.is_toadforce() { CpuModel::PentiumIII } else { CpuModel::I486 }
}

impl Settings {
    /// The machine's processor: `cpu` where it is set, else `default_cpu`
    /// of the display adapter.
    pub fn cpu_model(&self) -> CpuModel {
        self.cpu.unwrap_or_else(|| default_cpu(self.machine))
    }

    /// The size of the built-in Windows' desktop: `windows_resolution`
    /// where it is set, else the version's (`DesktopSize::for_version`).
    pub fn win32_desktop(&self) -> DesktopSize {
        self.win32_desktop
            .unwrap_or(DesktopSize::for_version(self.win32_version))
    }

    /// Whether `cpu` sets a model the display adapter's games don't run on:
    /// one older than the Pentium II beside a ToadForce. The log warns of
    /// it (`cpu_lines`), and the settings window unsets it when the card is
    /// changed to one it doesn't suit.
    pub fn cpu_below_card(&self) -> bool {
        self.cpu.is_some_and(|cpu| self.machine.is_toadforce() && cpu < CpuModel::PentiumII)
    }

    /// A line for the log on the processor a machine with these settings
    /// starts with, and where it comes from, and a second where `cpu` sets
    /// a model the card's games don't run on (`cpu_below_card`). That line
    /// says how to get the card's default: a configuration file saved from
    /// the settings window before the model followed the card has `cpu=486`.
    pub fn cpu_lines(&self) -> Vec<String> {
        let cpu = self.cpu_model();
        let mut lines = vec![match self.cpu {
            Some(_) => format!("[CONFIG] A {} (cpu)", cpu.describe()),
            None if self.machine.is_toadforce() => {
                format!("[CONFIG] A {} (the default with a ToadForce)", cpu.describe())
            }
            None => format!("[CONFIG] A {} (the default)", cpu.describe()),
        }];
        if self.cpu_below_card() {
            lines.push(format!(
                "[CONFIG] cpu sets a {} with a ToadForce: its games expect a Pentium II \
                 or better, and without the cpu line the machine has a {}",
                cpu.describe(),
                default_cpu(self.machine).describe()
            ));
        }
        lines
    }
}

/// The least RAM in MB a machine for Windows games has by default: what
/// most Windows 98 games asked for. Midtown Madness doesn't start with
/// 16 MB, and has touched 31 MB by its menu.
const WINDOWS_MEMORY_MB: usize = 64;

/// The RAM in MB of a machine whose `memsize` isn't set, from its CPU and
/// its display adapter: what a machine of the CPU's years came with. Up to
/// a Pentium that is `DEFAULT_MEMORY_MB` (16), which runs DOS programs,
/// some of which fail with more. A Pentium MMX, K6-2 or Pentium Pro has
/// 32, a Pentium II 64 and a Pentium III 128. A ToadForce, whose games
/// (2000 to 2002) recommend 128 MB, brings any CPU to 128, or to the most
/// the CPU takes (`CpuModel::max_memsize`: 64 with a 386). A machine that
/// starts with the built-in Windows on (`builtin_windows=true`, or a
/// profile's `windows=builtin`) has `WINDOWS_MEMORY_MB` at least. With
/// `auto` it starts as a DOS machine, and its RAM can't change when a
/// Windows program is run.
pub fn default_memsize(cpu: CpuModel, machine: Adapter, win32: Win32Mode) -> usize {
    let by_cpu = match cpu {
        CpuModel::I386 | CpuModel::I486 | CpuModel::Pentium => crate::bus::DEFAULT_MEMORY_MB,
        CpuModel::PentiumMmx | CpuModel::K6_2 | CpuModel::PentiumPro => 32,
        CpuModel::PentiumII => 64,
        CpuModel::PentiumIII => 128,
    };
    let by_card = if machine.is_toadforce() { 128 } else { 0 };
    let by_system = if win32 == Win32Mode::On { WINDOWS_MEMORY_MB } else { 0 };
    by_cpu.max(by_card).max(by_system).min(cpu.max_memsize())
}

impl Settings {
    /// The machine's RAM in MB: `memsize` where it is set, else
    /// `default_memsize` of the CPU, the display adapter and `win32`; no
    /// more than the CPU takes.
    pub fn memory_mb(&self) -> usize {
        self.memsize
            .unwrap_or_else(|| default_memsize(self.cpu_model(), self.machine, self.win32))
            .min(self.cpu_model().max_memsize())
    }

    /// The RAM a machine with these settings starts with.
    pub fn memory(&self) -> Memory {
        let cpu = self.cpu_model().describe();
        let source = match self.memsize {
            Some(_) => "memsize".to_string(),
            None if self.machine.is_toadforce() => {
                format!("the default for a {} with a ToadForce", cpu)
            }
            None if default_memsize(self.cpu_model(), self.machine, Win32Mode::Auto)
                < self.memory_mb() =>
            {
                format!("the default for a {} with the built-in Windows on", cpu)
            }
            None => format!("the default for a {}", cpu),
        };
        Memory { mb: self.memory_mb(), derived: self.memsize.is_none(), source }
    }
}

/// The RAM a machine starts with, and where its size comes from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Memory {
    /// The size in MB.
    pub mb: usize,
    /// Whether `memsize` isn't set, so the size is `default_memsize`'s.
    pub derived: bool,
    /// "memsize", or "the default for a Pentium II".
    pub source: String,
}

impl Memory {
    /// Tell the machine made with this memory where its size comes from:
    /// a line in the log, and `Bus::memory_derived` for the debug server.
    pub fn tell(&self, bus: &mut crate::bus::Bus) {
        bus.memory_derived = self.derived;
        bus.log_string(&format!("[CONFIG] {} MB of memory ({})", self.mb, self.source));
    }
}

/// Every setting as the file writes it: section, key and value, or None
/// for a setting that is not set.
pub(super) fn entries(settings: &Settings, home: Option<&Path>) -> Vec<(Section, &'static str, Option<String>)> {
    use Section::{Emulator, Sound};
    let yes_no = |on: bool| Some(if on { "true" } else { "false" }.to_string());
    let sound = &settings.sound;
    let (sb, gus) = (&sound.sb, &sound.gus);
    let mixer = Channel::ALL
        .map(|channel| (Section::Mixer, channel.key(), Some(settings.mixer.level(channel).to_string())));
    let mut entries = vec![
        (Emulator, "scale", Some(settings.scale.to_string())),
        (Emulator, "fullscreen", yes_no(settings.fullscreen)),
        (Emulator, "aspect", Some(settings.aspect.name().to_string())),
        (Emulator, "vrr", yes_no(settings.vrr)),
        (Emulator, "ui_scale", Some(ui_scale_name(settings.ui_scale))),
        (Emulator, "fps_cap", Some(crate::frame_cap::name(settings.fps_cap))),
        (Emulator, "filter", Some(settings.filter.name().to_string())),
        (Emulator, "gl_api", Some(settings.gl_api.name().to_string())),
        (Emulator, "upscaler", Some(settings.upscaler.name().to_string())),
        (Emulator, "shader", Some(settings.shader.name().to_string())),
        (Emulator, "crt_curvature", Some(settings.crt.curvature.to_string())),
        (Emulator, "crt_glow", Some(settings.crt.glow.to_string())),
        (Emulator, "monochrome", Some(settings.monochrome.name().to_string())),
        (Emulator, "monitor_effects", Some(settings.monitor_effects.name().to_string())),
        (Emulator, "post", Some(settings.post.name().to_string())),
        (Emulator, "composite", Some(settings.composite.mode.name().to_string())),
        (Emulator, "composite_era", Some(settings.composite.era.name().to_string())),
        (Emulator, "machine", Some(settings.machine.name().to_string())),
        (Emulator, "renderer", Some(settings.renderer.name().to_string())),
        (Emulator, "voodoo", yes_no(settings.voodoo.enabled)),
        (Emulator, "voodoo_model", Some(settings.voodoo.board.model().name().to_string())),
        (Emulator, "voodoo_memory", Some(settings.voodoo.board.megabytes().to_string())),
        (Emulator, "voodoo_texture_sampling", Some(settings.voodoo.texture_sampling.name().to_string())),
        (Emulator, "voodoo_scale", Some(settings.voodoo.scale.to_string())),
        (Emulator, "voodoo_scale_shader", yes_no(settings.voodoo.scale_shader)),
        (Emulator, "voodoo_dither", yes_no(settings.voodoo.dither)),
        (
            Emulator,
            "voodoo_readback",
            Some(if settings.voodoo.gpu_reads { "gpu" } else { "exact" }.to_string()),
        ),
        (Emulator, "voodoo_glide_file", Some(settings.voodoo.glide_file.name().to_string())),
        (Emulator, "voodoo_msaa", Some(match settings.voodoo.msaa {
            1 => "off".to_string(),
            n => n.to_string(),
        })),
        (Emulator, "voodoo_anisotropy", Some(match settings.voodoo.anisotropy {
            1 => "off".to_string(),
            n => n.to_string(),
        })),
        (Emulator, "voodoo_gamma", Some(settings.voodoo.gamma.map_or("off".to_string(), |g| g.to_string()))),
        (Emulator, "reelmagic", yes_no(settings.reelmagic)),
        (Emulator, "powervr", Some(settings.powervr.map_or("off", |chip| chip.name()).to_string())),
        (Emulator, "powervr_filter", Some(settings.powervr_filter.name().to_string())),
        (Emulator, "verite_risc", Some(settings.verite.risc.name().to_string())),
        (Emulator, "verite_mhz", Some(settings.verite.mhz.to_string())),
        (Emulator, "verite_rom", settings.verite.rom.as_deref().map(|p| contract_home(p, home))),
        (Emulator, "verite_irq", Some(settings.verite.irq.to_string())),
        (Emulator, "toadforce_memory", Some(settings.toadforce_memory.to_string())),
        (Emulator, "toadforce_scale", Some(settings.toadforce_scale.to_string())),
        (
            Emulator,
            "toadforce_gamma",
            Some(
                settings
                    .toadforce_gamma
                    .map_or("off".to_string(), |g| g.to_string()),
            ),
        ),
        (Emulator, "toadforce_identity", Some(settings.toadforce_identity.name().to_string())),
        (Emulator, "extra_vesa_modes", Some(settings.vesa.modes_text())),
        (Emulator, "vesa_memory", Some(settings.vesa.memory_text())),
        (Emulator, "capture_dir", Some(contract_home(&settings.capture_dir, home))),
        (Emulator, "record_ui", yes_no(settings.record_ui)),
        (Emulator, "record_shader", yes_no(settings.record_shader)),
        (
            Emulator,
            "cycles",
            Some(settings.cycles.to_string()),
        ),
        (Emulator, "auto_fps", Some(crate::timer::auto_fps_text(settings.auto_fps))),
        (Emulator, "auto_busy_os", yes_no(settings.auto_busy_os)),
        (
            Emulator,
            "cpu",
            settings.cpu.map(|cpu| {
                match cpu {
                    CpuModel::I386 => "386",
                    CpuModel::I486 => "486",
                    CpuModel::Pentium => "pentium",
                    CpuModel::PentiumMmx => "pentium_mmx",
                    CpuModel::K6_2 => "k6_2",
                    CpuModel::PentiumPro => "pentium_pro",
                    CpuModel::PentiumII => "pentium_ii",
                    CpuModel::PentiumIII => "pentium_iii",
                }
                .to_string()
            }),
        ),
        (Emulator, "core", Some(settings.core.name().to_string())),
        (Emulator, "fpu", Some(if settings.fpu_fast { "fast" } else { "exact" }.to_string())),
        (Emulator, "memsize", settings.memsize.map(|mb| mb.to_string())),
        (Emulator, "ems", yes_no(settings.ems)),
        (Emulator, "umb", yes_no(settings.umb)),
        (Emulator, "dpmi", yes_no(settings.dpmi)),
        (Emulator, "builtin_windows", Some(settings.win32.name().to_string())),
        (
            Emulator,
            "windows_dll_folder",
            settings.win32_dlls.as_deref().map(|p| contract_home(p, home)),
        ),
        (
            Emulator,
            "windows_replaced_dlls",
            Some(settings.win32_dlls_replace.join(",")).filter(|names| !names.is_empty()),
        ),
        (Emulator, "open_games_after_setup", yes_no(settings.win32_setup_list)),
        (Emulator, "windows_version", Some(settings.win32_version.name().to_string())),
        (Emulator, "windows_color_depth", Some(settings.win32_depth.name().to_string())),
        (Emulator, "windows_resolution", settings.win32_desktop.map(|d| d.name().to_string())),
        (Emulator, "windows_locale", Some(settings.win32_locale.name().to_string())),
        (Emulator, "windows_fonts", Some(settings.win32_fonts.name(home))),
        (
            Emulator,
            "windows_indeo3_dither",
            Some(settings.win32_indeo3_dither.name().to_string()),
        ),
        (Emulator, "windows_call_log", Some(settings.win32_trace.name().to_string())),
        (
            Emulator,
            "windows_shims",
            crate::win32::shims::name_of(settings.win32_shims).map(str::to_string),
        ),
        (Emulator, "window_timers", Some(settings.window_timers.name().to_string())),
        (Emulator, "dos_high", yes_no(settings.dos_high)),
        (Emulator, "dos_version", Some(settings.dos_version.name())),
        (Emulator, "ansi_sys", yes_no(settings.ansi_sys)),
        (Emulator, "ide_hard_disks", yes_no(settings.ide_hard_disks)),
        (Emulator, "boot_cdrom", yes_no(settings.boot_cdrom)),
        (Emulator, "floppy_controller", yes_no(settings.floppy_controller)),
        (Emulator, "keyboard_layout", Some(settings.keyboard_layout.name().to_string())),
        (Emulator, "mouse_autocapture", yes_no(settings.mouse_autocapture)),
        (Emulator, "mouse_sensitivity", Some(settings.mouse_sensitivity.to_string())),
        (Emulator, "mouse_capture_messages", yes_no(settings.mouse_capture_messages)),
        (Emulator, "mouse_menu_hold", yes_no(settings.mouse_menu_hold)),
        (Emulator, "pad_menu_hold", yes_no(settings.pad_menu_hold)),
        (Emulator, "pad_keyboard_hold", yes_no(settings.pad_keyboard_hold)),
        (Emulator, "pause_in_settings", Some(settings.pause_in_settings.name().to_string())),
        (Emulator, "priority", Some(settings.priority.name().to_string())),
        (Emulator, "version_check", Some(settings.version_check.name().to_string())),
        (Emulator, "almanac_auto_lookup", Some(settings.almanac.name().to_string())),
        (Emulator, "rewind", yes_no(settings.rewind)),
        (Emulator, "rewind_memory", Some(settings.rewind_memory.to_string())),
        (Emulator, "rewind_interval", Some((f64::from(settings.rewind_interval_ms) / 1000.0).to_string())),
        (Emulator, "idle_skip", yes_no(settings.idle_skip)),
        (Emulator, "idle_hint", yes_no(settings.idle_hint)),
        (Emulator, "bypass_wrappers", yes_no(settings.bypass_wrappers)),
        (Emulator, "known_good_notice", yes_no(settings.known_good_notice)),
        (
            Emulator,
            "game_fixes",
            match &settings.game_fixes_only {
                Some(only) if settings.game_fixes && only.is_empty() => Some("none".to_string()),
                Some(only) if settings.game_fixes => Some(only.join(",")),
                _ => yes_no(settings.game_fixes),
            },
        ),
        (
            Emulator,
            "game_fixes_off",
            Some(settings.game_fixes_off.join(",")).filter(|names| !names.is_empty()),
        ),
        (Emulator, "hard_disk_speed", Some(settings.disk.hard_disk_speed.name().to_string())),
        (Emulator, "floppy_disk_speed", Some(settings.disk.floppy_disk_speed.name().to_string())),
        (Emulator, "cd_pregap", Some(settings.disk.cd_pregap.name().to_string())),
        (Emulator, "cd_speed", Some(settings.disk.cd_speed.name())),
        (Sound, "sbtype", Some(sound.sb_type_name().to_string())),
        (Sound, "sbbase", Some(format!("{:X}", sb.base))),
        (Sound, "irq", Some(sb.irq.to_string())),
        (Sound, "dma", Some(sb.dma8.to_string())),
        (Sound, "hdma", Some(sb.dma16.to_string())),
        (Sound, "opl", Some(sound.opl.map_or("auto", |chip| chip.name()).to_string())),
        (Sound, "cms", yes_no(sound.cms)),
        (Sound, "awe32rom", sound.awe32rom.as_deref().map(|p| contract_home(p, home))),
        (Sound, "awe32ram", Some(sound.awe32ram.to_string())),
        (Sound, "soundfont", sound.soundfont.as_deref().map(|p| contract_home(p, home))),
        (Sound, "gus", yes_no(gus.enabled)),
        (Sound, "gusbase", Some(format!("{:X}", gus.base))),
        (Sound, "gusirq", Some(gus.irq.to_string())),
        (Sound, "gusdma", Some(gus.dma.to_string())),
        (
            Sound,
            "gusdrive",
            Some(gus.drive.map_or("none".to_string(), |d| crate::disk::drive_letter(d).to_string())),
        ),
        (Sound, "ultradir", gus.ultradir.clone()),
        (Sound, "midisynth", Some(sound.midisynth.name().to_string())),
        (Sound, "mt32roms", sound.mt32roms.as_deref().map(|p| contract_home(p, home))),
        (Sound, "mt32model", Some(sound.mt32model.name().to_string())),
        (Sound, "mt32lib", sound.mt32lib.as_deref().map(|p| contract_home(p, home))),
        (Sound, "sc55roms", sound.sc55roms.as_deref().map(|p| contract_home(p, home))),
        (Sound, "sc55model", Some(sound.sc55model.clone())),
        (Sound, "midiport", (!sound.midiport.is_empty()).then(|| sound.midiport.clone())),
        (Sound, "adlibgold", yes_no(sound.adlibgold_installed)),
        (Sound, "adlibgoldbase", Some(format!("{:X}", sound.adlibgold.base))),
        (Sound, "adlibgoldirq", Some(sound.adlibgold.irq.to_string())),
        (Sound, "adlibgolddma", Some(sound.adlibgold.dma.to_string())),
        (Sound, "adlibgoldsurround", yes_no(sound.adlibgold.surround)),
        (Sound, "lpt_dac", Some(sound.lpt_dac.name().to_string())),
        (Sound, "tandy", Some(sound.tandy.name().to_string())),
        (Sound, "pit2_gate_at_start", yes_no(sound.pit2_gate_at_start)),
        (Sound, "hard_disk_noise", Some(settings.disk.hard_disk_noise.name().to_string())),
        (Sound, "floppy_disk_noise", Some(settings.disk.floppy_disk_noise.name().to_string())),
    ];
    entries.extend(mixer);
    let on_off = |on: bool| Some(if on { "on" } else { "off" }.to_string());
    entries.extend([
        (Section::Mixer, "speaker_filter", on_off(settings.mixer.speaker_filter)),
        (Section::Mixer, "sb_filter", Some(settings.mixer.sb_filter.name().to_string())),
        (Section::Mixer, "sb_coupling", on_off(settings.mixer.sb_coupling)),
        (Section::Mixer, "reverb", Some(settings.mixer.reverb.name().to_string())),
        (Section::Mixer, "reverb_mix", Some(settings.mixer.reverb_mix.to_string())),
        (Section::Mixer, "chorus", Some(settings.mixer.chorus.name().to_string())),
        (Section::Mixer, "chorus_mix", Some(settings.mixer.chorus_mix.to_string())),
        (Section::Mixer, "audio_output", Some(settings.audio_output.name().to_string())),
        (Section::Mixer, "blocksize", Some(settings.audio_buffer.blocksize.to_string())),
        (Section::Mixer, "prebuffer", Some(settings.audio_buffer.prebuffer.to_string())),
    ]);
    entries.extend([
        (Section::Joystick, "joysticktype", Some(settings.joystick.kind.name().to_string())),
        (Section::Joystick, "deadzone", Some(settings.joystick.deadzone.to_string())),
        (Section::Joystick, "pad", Some(settings.joystick.pad.name().to_string())),
        (Section::Joystick, "padmouse", on_off(settings.joystick.pad_mouse)),
    ]);
    entries.extend(settings.network.entries().into_iter().map(|(key, value)| (Section::Network, key, value)));
    entries.extend(settings.serial.entries().into_iter().map(|(key, value)| (Section::Serial, key, value)));
    entries.extend(settings.printer.entries(home).into_iter().map(|(key, value)| (Section::Printer, key, value)));
    entries.extend(settings.achievements.entries().into_iter().map(|(key, value)| (Section::Achievements, key, value)));
    entries.extend(settings.shell.entries().into_iter().map(|(key, value)| (Section::Shell, key, value)));
    entries.extend(settings.vr.entries().into_iter().map(|(key, value)| (Section::Vr, key, value)));
    let vfx1 = settings.vfx1.entries().into_iter();
    entries.extend(vfx1.map(|(key, value)| (Section::Vfx1, key, value)));
    let hotkeys = settings.hotkeys.entries().into_iter();
    entries.extend(hotkeys.map(|(key, value)| (Section::Hotkeys, key, value)));
    entries
}

/// The names in a list setting: separated by commas or spaces, without
/// quotes, lowercase.
fn names(value: &str) -> impl Iterator<Item = String> + '_ {
    value
        .split([',', ' ', '\t'])
        .map(|name| name.trim().trim_matches('"').to_ascii_lowercase())
}

/// The fix names of a `game_fixes_off` list: separated by commas or
/// spaces, lowercase.
pub fn fix_names(value: &str) -> Vec<String> {
    names(value).filter(|name| !name.is_empty()).collect()
}

/// The DLL names of a `windows_replaced_dlls` list: separated by commas or
/// spaces, lowercase, without ".dll".
pub fn dll_names(value: &str) -> Vec<String> {
    names(value)
        .map(|name| name.strip_suffix(".dll").map(str::to_string).unwrap_or(name))
        .filter(|name| !name.is_empty())
        .collect()
}

/// `ui_scale`'s value as the configuration writes it.
pub fn ui_scale_name(scale: u8) -> String {
    match scale {
        0 => "auto".to_string(),
        n => n.to_string(),
    }
}
