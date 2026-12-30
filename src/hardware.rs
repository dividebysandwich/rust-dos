//! The processor, sound hardware, display adapter and expanded and upper
//! memory in place, as the settings ask for them. Changed settings reach
//! them only while no program runs, as one would lose track of the
//! hardware it set up, or when a save state is loaded, which brings its
//! own.

use crate::config::{DesktopDepth, Settings, SoundConfig};
use crate::cpu::{Cpu, CpuModel};
use crate::video::adapter::VideoSetup;

#[derive(Clone, Debug, PartialEq)]
pub struct Hardware {
    pub cpu: CpuModel,
    pub sound: SoundConfig,
    pub video: VideoSetup,
    /// Expanded memory, upper memory blocks and DOS's tables packed low.
    pub memory: (bool, bool, bool),
    /// The 3dfx card.
    pub voodoo: Option<crate::voodoo::Board>,
    /// The 3dfx card's gamma for Glide.
    pub gamma: Option<f32>,
    /// The guest environment variables the settings ask for.
    pub env: Vec<crate::env_inject::Rule>,
    /// The PowerVR card.
    pub powervr: Option<crate::powervr::Chip>,
    /// The ReelMagic card.
    pub reelmagic: bool,
    /// The Vérité's RISC.
    pub verite: crate::verite::VeriteSettings,
    /// The megabytes of memory a ToadForce has.
    pub toadforce_memory: u32,
    /// The identity the built-in Windows reports for a ToadForce.
    pub toadforce_identity: crate::win32::identity::ToadForceIdentity,
    /// The modes and the memory of the VESA BIOS.
    pub vesa: crate::video::vesa_setup::VesaSetup,
    /// The IPX driver and the LAN.
    pub network: crate::net::NetSettings,
    /// The serial ports.
    pub serial: crate::serial::SerialSettings,
    /// The printer, and the capture folder its files go in by default.
    pub printer: (crate::printer::PrinterSettings, std::path::PathBuf),
    /// The VFX1's card: its port, or None for none.
    pub vfx1: Option<u16>,
    /// The built-in Windows: on, off or on demand. Turned off under a
    /// program, it would take away the system directory's files the
    /// program uses and run the DOS stubs of the Windows programs it
    /// starts.
    pub win32: crate::config::Win32Mode,
}

/// The built-in Windows' `mode` (the `builtin_windows` setting).
fn set_win32(cpu: &mut Cpu, mode: crate::config::Win32Mode) {
    cpu.bus.win32.enabled = mode.runs_programs();
    cpu.bus.win32.on_demand = mode == crate::config::Win32Mode::Auto;
}

/// The built-in Windows' depth for the programs that start later, from
/// the `windows_color_depth` setting: only a change of the setting itself
/// replaces the depth, which Display Properties may have picked
/// (`sysparams::set_desktop_depth`), not the other settings'. A change
/// ends that pick (`Win32::depth_picked`).
pub fn apply_win32_depth(cpu: &mut Cpu, new: &Settings, old: &Settings) {
    if new.win32_depth != old.win32_depth {
        cpu.bus.win32.depth = new.win32_depth;
        cpu.bus.win32.depth_picked = false;
    }
}

/// Display Properties picked the desktop's depth
/// (`Bus::win32_depth_changed`): the frontend's `windows_color_depth`
/// setting takes it, so the settings window shows it and saves it if asked
/// to, and the pick lasts (`Win32::depth_picked`). A pick of the depth
/// `auto` or the setting itself gives already, such as True Color to undo a
/// program's ChangeDisplaySettings with `auto`, leaves the setting as it
/// is. True if the setting changed.
pub fn take_depth_pick(cpu: &mut Cpu, settings: &mut Settings) -> bool {
    if !std::mem::take(&mut cpu.bus.win32_depth_changed) {
        return false;
    }
    let picked = cpu.bus.win32.depth;
    let bpp = |depth| crate::win32::depth_bpp(cpu, depth);
    let own = [DesktopDepth::Adapter, picked].contains(&settings.win32_depth);
    if own && bpp(picked) == bpp(settings.win32_depth) {
        cpu.bus.win32.depth = settings.win32_depth;
        return false;
    }
    cpu.bus.win32.depth_picked = true;
    settings.win32_depth = picked;
    true
}

/// Settings put back in place of the frontend's `old` (as a game or an
/// almanac program ends, or the libretro core options change), `new`,
/// or those a game's profile is laid over as it starts: Display
/// Properties' pick stays in them, so only a depth line of the
/// profile's own replaces it. Not for the settings window's changes or
/// a change of the libretro core's Windows color depth option, where
/// the player sets the depth. The pick, if it was put in.
pub fn keep_depth_pick(cpu: &Cpu, new: &mut Settings, old: &Settings) -> Option<DesktopDepth> {
    if !cpu.bus.win32.depth_picked {
        return None;
    }
    new.win32_depth = old.win32_depth;
    Some(old.win32_depth)
}

/// A game has started from `prepared`, its profile laid over `base` with
/// Display Properties' pick in it if `kept` (`keep_depth_pick`): a
/// `windows_color_depth` line of the profile's own (`own_depth`) set the
/// depth again, which ends the pick, the same depth included. The settings
/// the window saves the profile from, with the base's depth where the
/// profile took the pick, so that saving writes the pick into it.
pub fn profile_started(
    cpu: &mut Cpu,
    prepared: &Settings,
    base: &Settings,
    kept: bool,
    own_depth: bool,
) -> Settings {
    let mut saved = prepared.clone();
    if own_depth {
        cpu.bus.win32.depth_picked = false;
    } else if kept {
        saved.win32_depth = base.win32_depth;
    }
    saved
}

/// The RAM made the size `memory` gives, as a game's profile starts or
/// ends at the prompt: launched from the Games page, or dropped on the
/// window or the program's icon, a game would otherwise run on the
/// memory the machine started with (#2910). The memory that stays keeps
/// what it holds, DOS and the programs kept resident in it included.
///
/// The size changes only at the prompt, and shrinks only as far as
/// nothing is held above the new end, by XMS, expanded memory or the
/// DPMI host. Returns why the size stayed, for a warning, if it did.
pub fn resize_memory(cpu: &mut Cpu, memory: &crate::config::Memory) -> Option<String> {
    let mb = cpu.bus.ram().len() >> 20;
    if memory.mb == mb {
        cpu.bus.memory_derived = memory.derived;
        return None;
    }
    if !cpu.shell_idle() {
        let why = match cpu.bus.boot {
            Some(_) => "a system booted from a disk runs",
            None => "a program is running",
        };
        return Some(format!("the memory stays {} MB, not {} MB: {}", mb, memory.mb, why));
    }
    let held = cpu.bus.xms.used_end() as usize;
    if held > memory.mb << 20 {
        let held_mb = held.div_ceil(1 << 20);
        return Some(format!(
            "the memory stays {} MB, not {} MB: resident programs hold memory up to {} MB",
            mb, memory.mb, held_mb
        ));
    }
    cpu.bus.resize_ram(memory.mb);
    cpu.forget_caches();
    memory.tell(&mut cpu.bus);
    None
}

/// The settings of `wanted` that the program takes only as it starts,
/// where they differ from those it runs with (`running`): the OpenGL its
/// window asked for, the sound output it opened and what the headset's
/// context was made for. A game's profile with them is warned about, as
/// they wait for the program to start again, even with `--game`, which
/// starts the game once the window and the sound are open.
pub fn restart_settings(running: &Settings, wanted: &Settings) -> Vec<&'static str> {
    let mut names = Vec::new();
    if wanted.gl_api != running.gl_api {
        names.push("gl_api");
    }
    if wanted.audio_output != running.audio_output {
        names.push("audio_output");
    }
    if wanted.vr.graphics != running.vr.graphics {
        names.push("[vr] graphics");
    }
    if wanted.vr.foveation != running.vr.foveation {
        names.push("[vr] foveation");
    }
    names
}

/// The settings a running machine takes at once, as the settings change
/// from `old` to `new`: the emulation core, the DOS and Windows the
/// programs that start next find (DPMI, the built-in Windows' version,
/// desktop, locale, DLLs and fonts), the disks, mixer, game port, shell,
/// the 3D cards' texture filtering, the ToadForce's gamma and the other
/// settings that aren't the machine's hardware (`Hardware::apply`, which
/// waits for the prompt). Each host (the program and the libretro core)
/// applies its settings through this, so that a game profile's settings
/// reach the machine the same way in both (#3227). What only a host has
/// (its window, audio device, keyboard, pacing) it applies itself.
pub fn apply_running(cpu: &mut Cpu, new: &Settings, old: &Settings) {
    if new.core != old.core {
        cpu.core = new.core;
    }
    cpu.set_fpu_fast(new.fpu_fast);
    cpu.bus.observe.enabled = new.idle_skip;
    cpu.bus.idle_hint = new.idle_hint;
    cpu.bus.game_fixes = new.game_fixes;
    cpu.bus.game_fixes_only = new.game_fixes_only.clone();
    cpu.bus.game_fixes_off = new.game_fixes_off.clone();
    cpu.bus.bypass_wrappers = new.bypass_wrappers;
    // Programs look for the host as they start. The built-in Windows is
    // the machine's (`Hardware::apply`), which waits for the program
    // running to end.
    cpu.bus.dpmi.enabled = new.dpmi;
    cpu.bus.win32.guest_dlls = new.win32_dlls.clone();
    cpu.bus.win32.guest_replace = new.win32_dlls_replace.clone();
    cpu.bus.win32.version = new.win32_version;
    apply_win32_depth(cpu, new, old);
    cpu.bus.win32.desktop = new.win32_desktop();
    cpu.bus.win32.locale = new.win32_locale;
    cpu.bus.win32.shims = new.win32_shims;
    cpu.bus.win32.window_timers = new.window_timers;
    cpu.bus.win32.outlines.set(&new.win32_fonts);
    cpu.bus.win32.indeo3_dither = new.win32_indeo3_dither;
    if new.win32_trace != old.win32_trace {
        crate::win32::trace::set_level(cpu, new.win32_trace);
    }
    crate::win32::dll_files::sync(&mut cpu.bus);
    // Glide's DOS overlay, once downloaded.
    crate::voodoo::overlay::provide(&mut cpu.bus);
    cpu.bus.set_voodoo_texture_sampling(new.voodoo.texture_sampling);
    cpu.bus.glide.file = new.voodoo.glide_file;
    cpu.bus.set_powervr_filter(new.powervr_filter);
    cpu.bus.set_toadforce_gamma(new.toadforce_gamma);
    cpu.bus.ide_hard_disks = new.ide_hard_disks;
    cpu.bus.boot_cdrom = new.boot_cdrom;
    cpu.bus.floppy_controller = new.floppy_controller;
    cpu.bus.ansi_sys = new.ansi_sys;
    if new.dos_version != old.dos_version {
        crate::dos_data::set_version(&mut cpu.bus, new.dos_version);
    }
    if new.disk != old.disk {
        cpu.bus.set_disk_settings(new.disk);
    }
    if new.mixer != old.mixer {
        cpu.bus.set_mixer(new.mixer);
    }
    if new.joystick != old.joystick {
        cpu.bus.set_joystick(new.joystick);
    }
    if new.composite != old.composite {
        cpu.bus.vga.set_composite(new.composite);
    }
    if new.shell != old.shell {
        crate::cmdline::configure(cpu, &new.shell);
    }
}

/// Set up a new machine's hardware as `settings` ask for it: the
/// processor, display adapter, 3dfx card, disks, mixer, game port,
/// keyboard layout (with `host_layout` the host keyboard's for auto),
/// expanded and upper memory, DPMI, DOS version, sound cards, network and
/// serial ports. Returns the problems with the settings.
pub fn configure(cpu: &mut Cpu, settings: &Settings, host_layout: &'static crate::keylayout::Layout) -> Vec<String> {
    cpu.model = settings.cpu_model();
    cpu.bus.cpu_derived = settings.cpu.is_none();
    for line in settings.cpu_lines() {
        cpu.bus.log_string(&line);
    }
    cpu.set_tsc_speed(settings.cycles);
    cpu.core = settings.core;
    cpu.post_mode = settings.post;
    cpu.set_fpu_fast(settings.fpu_fast);
    cpu.bus.observe.enabled = settings.idle_skip;
    cpu.bus.idle_hint = settings.idle_hint;
    cpu.bus.game_fixes = settings.game_fixes;
    cpu.bus.game_fixes_only = settings.game_fixes_only.clone();
    cpu.bus.game_fixes_off = settings.game_fixes_off.clone();
    cpu.bus.bypass_wrappers = settings.bypass_wrappers;
    cpu.bus.toadforce_memory = settings.toadforce_memory << 20;
    cpu.bus.toadforce_identity = settings.toadforce_identity;
    cpu.bus.vesa = settings.vesa.clone();
    crate::video::bios::install(&mut cpu.bus, settings.video_setup());
    cpu.bus.set_video_card(cpu.model);
    cpu.bus.set_toadforce_gamma(settings.toadforce_gamma);
    cpu.bus.configure_voodoo(settings.voodoo_board());
    cpu.bus.set_voodoo_texture_sampling(settings.voodoo.texture_sampling);
    cpu.bus.glide.file = settings.voodoo.glide_file;
    cpu.bus.set_fps_cap(settings.fps_cap);
    cpu.set_env_rules(settings.environment());
    crate::voodoo::overlay::provide(&mut cpu.bus);
    cpu.bus.configure_reelmagic(settings.reelmagic);
    cpu.bus.configure_powervr(settings.powervr);
    cpu.bus.set_powervr_filter(settings.powervr_filter);
    let mut warnings = cpu.bus.configure_verite(&settings.verite);
    cpu.bus.set_disk_settings(settings.disk);
    cpu.bus.set_mixer(settings.mixer);
    cpu.bus.set_joystick(settings.joystick);
    cpu.bus.vga.set_composite(settings.composite);
    cpu.bus.kbd.layout = settings.keyboard_layout.layout(host_layout);
    warnings.extend(cpu.set_dos_high(settings.dos_high).err());
    warnings.extend(cpu.set_upper_memory(settings.ems, settings.umb).err());
    cpu.bus.dpmi.enabled = settings.dpmi;
    set_win32(cpu, settings.win32);
    cpu.bus.win32.guest_dlls = settings.win32_dlls.clone();
    cpu.bus.win32.guest_replace = settings.win32_dlls_replace.clone();
    cpu.bus.win32.version = settings.win32_version;
    cpu.bus.win32.depth = settings.win32_depth;
    cpu.bus.win32.desktop = settings.win32_desktop();
    cpu.bus.win32.locale = settings.win32_locale;
    cpu.bus.win32.shims = settings.win32_shims;
    cpu.bus.win32.window_timers = settings.window_timers;
    cpu.bus.win32.outlines.set(&settings.win32_fonts);
    cpu.bus.win32.indeo3_dither = settings.win32_indeo3_dither;
    crate::win32::trace::set_level(cpu, settings.win32_trace);
    crate::win32::dll_files::sync(&mut cpu.bus);
    crate::dos_data::set_version(&mut cpu.bus, settings.dos_version);
    cpu.bus.ansi_sys = settings.ansi_sys;
    cpu.bus.ide_hard_disks = settings.ide_hard_disks;
    cpu.bus.boot_cdrom = settings.boot_cdrom;
    cpu.bus.floppy_controller = settings.floppy_controller;
    warnings.extend(crate::sound::apply_config(cpu, &settings.sound, None));
    cpu.bus.configure_network(&settings.network);
    cpu.bus.configure_serial(&settings.serial);
    cpu.bus.configure_printer(&settings.printer, &settings.capture_dir);
    cpu.bus.configure_vfx1(&settings.vfx1);
    warnings
}

impl Hardware {
    /// The hardware `settings` ask for, as a machine started with them has
    /// it.
    pub fn of(settings: &Settings) -> Self {
        Self {
            cpu: settings.cpu_model(),
            sound: settings.sound.clone(),
            video: settings.video_setup(),
            memory: (settings.ems, settings.umb, settings.dos_high),
            voodoo: settings.voodoo.board(),
            gamma: settings.voodoo.gamma,
            env: settings.environment(),
            powervr: settings.powervr,
            reelmagic: settings.reelmagic,
            verite: settings.verite.clone(),
            toadforce_memory: settings.toadforce_memory,
            toadforce_identity: settings.toadforce_identity,
            vesa: settings.vesa.clone(),
            network: settings.network.clone(),
            serial: settings.serial.clone(),
            printer: (settings.printer.clone(), settings.capture_dir.clone()),
            vfx1: settings.vfx1.enabled.then_some(settings.vfx1.port),
            win32: settings.win32,
        }
    }

    /// `settings` with this hardware, which differs from theirs while a
    /// change waits for the program running to end.
    pub fn settings(&self, settings: &Settings) -> Settings {
        let mut monochrome = settings.monochrome;
        if settings.video_setup().mono_monitor != self.video.mono_monitor {
            monochrome = if self.video.mono_monitor { crate::video::mono::Monochrome::White } else { Default::default() };
        }
        // `cpu` stays unset while the model the machine has is the
        // default for its display adapter.
        let cpu = match settings.cpu {
            None if crate::config::default_cpu(self.video.adapter) == self.cpu => None,
            _ => Some(self.cpu),
        };
        Settings {
            cpu,
            sound: self.sound.clone(),
            machine: self.video.adapter,
            monochrome,
            ems: self.memory.0,
            umb: self.memory.1,
            dos_high: self.memory.2,
            voodoo: crate::voodoo::VoodooSettings {
                enabled: self.voodoo.is_some(),
                board: self.voodoo.unwrap_or(settings.voodoo.board),
                gamma: self.gamma,
                ..settings.voodoo
            },
            powervr: self.powervr,
            reelmagic: self.reelmagic,
            verite: self.verite.clone(),
            toadforce_memory: self.toadforce_memory,
            toadforce_identity: self.toadforce_identity,
            vesa: self.vesa.clone(),
            network: self.network.clone(),
            serial: self.serial.clone(),
            printer: self.printer.0.clone(),
            vfx1: crate::vfx1::Vfx1Settings {
                enabled: self.vfx1.is_some(),
                port: self.vfx1.unwrap_or(settings.vfx1.port),
                ..settings.vfx1
            },
            win32: self.win32,
            ..settings.clone()
        }
    }

    pub fn differs(&self, settings: &Settings) -> bool {
        *self != Self::of(settings)
    }

    /// Put the settings' hardware in place. Returns the problems with it.
    pub fn apply(&mut self, cpu: &mut Cpu, settings: &Settings) -> Vec<String> {
        // Another model, or a set one that a ToadForce coming or going
        // makes a match for the card or not (`Settings::cpu_lines`).
        if settings.cpu_model() != self.cpu
            || settings.machine.is_toadforce() != self.video.adapter.is_toadforce()
        {
            for line in settings.cpu_lines() {
                cpu.bus.log_string(&line);
            }
        }
        cpu.model = settings.cpu_model();
        cpu.bus.cpu_derived = settings.cpu.is_none();
        cpu.set_tsc_speed(settings.cycles);
        let mut warnings = if settings.sound != self.sound {
            cpu.bus.log_string("[CONFIG] The sound settings changed");
            crate::sound::apply_config(cpu, &settings.sound, Some(&self.sound))
        } else {
            Vec::new()
        };
        // Another display adapter: its BIOS data, and the text mode it
        // starts in, keeping what the screen shows.
        let setup = settings.video_setup();
        if settings.toadforce_memory != self.toadforce_memory {
            let line = format!("[CONFIG] A ToadForce has {} MB", settings.toadforce_memory);
            cpu.bus.log_string(&line);
            cpu.bus.toadforce_memory = settings.toadforce_memory << 20;
            // A card that is there now is replaced, in the mode the VGA
            // had.
            cpu.bus.fit_toadforce();
        }
        if settings.toadforce_identity != self.toadforce_identity {
            let identity = settings.toadforce_identity.describe();
            cpu.bus.log_string(&format!("[CONFIG] A ToadForce reports itself as {identity}"));
            cpu.bus.toadforce_identity = settings.toadforce_identity;
        }
        let vesa = settings.vesa != self.vesa;
        if vesa {
            cpu.bus.log_string(&format!(
                "[CONFIG] The VESA BIOS's extra modes: {}, its memory: {}",
                settings.vesa.modes_text(),
                settings.vesa.memory_text()
            ));
            cpu.bus.vesa = settings.vesa.clone();
        }
        if vesa || settings.toadforce_memory != self.toadforce_memory {
            cpu.bus.fit_vesa();
        }
        if setup != self.video {
            let monitor = if setup.mono() { "monochrome" } else { "colour" };
            cpu.bus.log_string(&format!(
                "[CONFIG] The display is now {} with a {} monitor",
                setup.adapter.describe(),
                monitor
            ));
            crate::video::bios::switch(cpu, setup);
        }
        let voodoo = settings.voodoo_board();
        if voodoo != self.video.adapter.voodoo_board().or(self.voodoo) {
            match voodoo {
                Some(board) => cpu.bus.log_string(&format!("[CONFIG] A 3dfx {}", board.describe())),
                None => cpu.bus.log_string("[CONFIG] No 3dfx card"),
            }
            cpu.bus.configure_voodoo(voodoo);
        }
        cpu.bus.set_voodoo_texture_sampling(settings.voodoo.texture_sampling);
        cpu.bus.glide.file = settings.voodoo.glide_file;
        cpu.bus.set_fps_cap(settings.fps_cap);
        // A ToadForce made again above starts without the screen's gamma.
        cpu.bus.set_toadforce_gamma(settings.toadforce_gamma);
        let env = settings.environment();
        if env != self.env {
            cpu.set_env_rules(env);
        }
        if settings.reelmagic != self.reelmagic {
            let card = if settings.reelmagic { "A" } else { "No" };
            cpu.bus.log_string(&format!("[CONFIG] {card} ReelMagic card"));
            cpu.bus.configure_reelmagic(settings.reelmagic);
        }
        if settings.powervr != self.powervr {
            match settings.powervr {
                Some(chip) => cpu.bus.log_string(&format!("[CONFIG] A PowerVR {}", chip.name().to_ascii_uppercase())),
                None => cpu.bus.log_string("[CONFIG] No PowerVR card"),
            }
            cpu.bus.configure_powervr(settings.powervr);
        }
        // A card made again above starts without the setting's filtering.
        cpu.bus.set_powervr_filter(settings.powervr_filter);
        if settings.verite != self.verite {
            cpu.bus.log_string(&format!(
                "[CONFIG] The Vérité's RISC: {}, {} MHz",
                settings.verite.risc.name(),
                settings.verite.mhz
            ));
            warnings.extend(cpu.bus.configure_verite(&settings.verite));
        }
        if (settings.ems, settings.umb, settings.dos_high) != self.memory {
            let on_off = |on| if on { "on" } else { "off" };
            cpu.bus.log_string(&format!(
                "[CONFIG] EMS {}, upper memory {}, DOS high {}",
                on_off(settings.ems),
                on_off(settings.umb),
                on_off(settings.dos_high)
            ));
            warnings.extend(cpu.set_dos_high(settings.dos_high).err());
            warnings.extend(cpu.set_upper_memory(settings.ems, settings.umb).err());
        }
        if settings.network != self.network {
            cpu.bus.log_string("[CONFIG] The network settings changed");
            cpu.bus.configure_network(&settings.network);
        }
        if settings.serial != self.serial {
            cpu.bus.log_string("[CONFIG] The serial ports changed");
            cpu.bus.configure_serial(&settings.serial);
        }
        if (&settings.printer, &settings.capture_dir) != (&self.printer.0, &self.printer.1) {
            cpu.bus.log_string("[CONFIG] The printer changed");
            cpu.bus.configure_printer(&settings.printer, &settings.capture_dir);
        }
        let vfx1 = settings.vfx1.enabled.then_some(settings.vfx1.port);
        if vfx1 != self.vfx1 {
            cpu.bus.log_string("[CONFIG] The VFX1 changed");
            cpu.bus.configure_vfx1(&settings.vfx1);
        }
        if settings.win32 != self.win32 {
            use crate::config::Win32Mode;
            let state = match settings.win32 {
                Win32Mode::Auto => "on demand",
                Win32Mode::On => "on",
                Win32Mode::Off => "off",
            };
            cpu.bus.log_string(&format!("[CONFIG] The built-in Windows is {state}"));
            set_win32(cpu, settings.win32);
            crate::win32::dll_files::sync(&mut cpu.bus);
        }
        // The card's bus time, for another card or processor.
        cpu.bus.set_video_card(cpu.model);
        *self = Self::of(settings);
        warnings
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::video::adapter::Adapter;
    use std::cell::RefCell;
    use std::rc::Rc;

    /// The processor lines `apply` logs on a machine set up with `from`
    /// when the settings become `to`.
    fn cpu_lines_logged(from: &Settings, to: &Settings) -> Vec<String> {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        let mut hardware = Hardware::of(from);
        let lines = Rc::new(RefCell::new(Vec::new()));
        let sink = lines.clone();
        cpu.bus.log_hook = Some(Box::new(move |line: &str| {
            sink.borrow_mut().push(line.to_string());
        }));
        hardware.apply(&mut cpu, to);
        let is_cpu = |line: &String| {
            ["(cpu)", "(the default", "cpu sets"].iter().any(|s| line.contains(s))
        };
        lines.take().into_iter().filter(is_cpu).collect()
    }

    #[test]
    fn the_built_in_windows_goes_in_and_out_with_the_machines_hardware() {
        use crate::config::Win32Mode;
        let off = Settings { win32: Win32Mode::Off, ..Settings::default() };
        let on = Settings { win32: Win32Mode::On, ..Settings::default() };
        let auto = Settings::default();
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        let mut hardware = Hardware::of(&off);
        assert!(hardware.differs(&on));
        // Until it goes in, the machine's settings keep it off: those are
        // what a failed load puts back (`savestate::machine::roll_back`).
        assert_eq!(hardware.settings(&on).win32, Win32Mode::Off);
        hardware.apply(&mut cpu, &on);
        assert!(cpu.bus.win32.enabled);
        assert!(!hardware.differs(&on));
        // Its files come with it, and go with it.
        let shown = |cpu: &Cpu| cpu.bus.disk.is_system_entry("C:\\WINDOWS\\SYSTEM\\KERNEL32.DLL");
        assert!(shown(&cpu));
        hardware.apply(&mut cpu, &off);
        assert!(!cpu.bus.win32.enabled);
        assert!(!shown(&cpu));
        // Off, its programs aren't there for EXEC either.
        let notepad = "C:\\WINDOWS\\NOTEPAD.EXE";
        assert!(!cpu.bus.disk.is_program_file(notepad));
        // On demand, Windows programs start, and the files wait for one:
        // C:\WINDOWS isn't there, but EXEC finds its programs, which start
        // the built-in Windows.
        hardware.apply(&mut cpu, &auto);
        assert!(cpu.bus.win32.enabled && cpu.bus.win32.on_demand);
        assert!(!shown(&cpu));
        assert!(!cpu.bus.disk.is_system_entry("C:\\WINDOWS"));
        assert!(!cpu.bus.disk.is_file(notepad));
        assert!(cpu.bus.disk.is_program_file(notepad));
        assert!(cpu.bus.disk.is_program_file("C:\\WINDOWS\\SYSTEM\\REGSVR32.EXE"));
        assert!(cpu.bus.disk.program_data("C:\\WINDOWS\\WIN.INI").is_none());
        hardware.apply(&mut cpu, &on);
        assert!(!cpu.bus.win32.on_demand);
        assert!(shown(&cpu));
        assert!(cpu.bus.disk.is_file(notepad));
    }

    #[test]
    fn a_toadforce_coming_or_going_logs_the_processor() {
        let cpu_486 = |machine| Settings {
            cpu: Some(CpuModel::I486),
            machine,
            ..Settings::default()
        };
        // The card changed to a ToadForce with cpu=486 kept: the model is
        // the same, and the warning is logged.
        let lines = cpu_lines_logged(&cpu_486(Adapter::Vga), &cpu_486(Adapter::ToadForce));
        assert_eq!(lines.len(), 2, "{lines:?}");
        assert_eq!(lines[0], "[CONFIG] A 486 (cpu)");
        assert!(lines[1].contains("expect a Pentium II or better"), "{lines:?}");
        // And back: the 486 again, with no warning.
        let lines = cpu_lines_logged(&cpu_486(Adapter::ToadForce), &cpu_486(Adapter::Vga));
        assert_eq!(lines, ["[CONFIG] A 486 (cpu)"]);
        // Nothing for the processor where neither it nor the card changes.
        let lines = cpu_lines_logged(&cpu_486(Adapter::Vga), &cpu_486(Adapter::Vga));
        assert!(lines.is_empty(), "{lines:?}");
    }

    #[test]
    fn a_powervr_card_filters_as_the_settings_ask() {
        use crate::powervr::tsp::Filter;
        let off = Settings::default();
        let card = |powervr_filter| Settings {
            powervr: Some(crate::powervr::Chip::Pcx2),
            powervr_filter,
            ..Settings::default()
        };
        let filter = |cpu: &Cpu| cpu.bus.powervr.as_ref().map(|p| p.shader.filter);
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        let mut hardware = Hardware::of(&off);
        // The card that comes in filters as the settings ask at once.
        hardware.apply(&mut cpu, &card(Filter::Point));
        assert_eq!(filter(&cpu), Some(Filter::Point));
        // A changed setting, such as a game profile's, reaches the card
        // there while a program runs, in either host.
        apply_running(&mut cpu, &card(Filter::Bilinear), &card(Filter::Point));
        assert_eq!(filter(&cpu), Some(Filter::Bilinear));
    }

    /// A machine where Display Properties picked 256 colors over the
    /// `auto` of `settings`, which the frontend took.
    fn picked_8(settings: &mut Settings) -> Box<Cpu> {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        assert!(!take_depth_pick(&mut cpu, settings));
        crate::win32::user32::sysparams::set_desktop_depth(&mut cpu, DesktopDepth::Palette);
        assert!(take_depth_pick(&mut cpu, settings));
        assert_eq!(settings.win32_depth, DesktopDepth::Palette);
        cpu
    }

    /// Display Properties' pick becomes the frontend's setting and lasts
    /// through settings put back from before it (a game's or an almanac
    /// program's end, libretro's options); the settings window's change
    /// ends it, and then they put the depth back.
    #[test]
    fn display_properties_pick_lasts_through_settings_put_back() {
        let before = Settings::default();
        let mut settings = before.clone();
        let mut cpu = picked_8(&mut settings);
        let mut back = before.clone();
        assert_eq!(
            keep_depth_pick(&cpu, &mut back, &settings),
            Some(DesktopDepth::Palette)
        );
        apply_running(&mut cpu, &back, &settings);
        assert_eq!(cpu.bus.win32.depth, DesktopDepth::Palette);
        // A second pick lasts as the first did.
        crate::win32::user32::sysparams::set_desktop_depth(&mut cpu, DesktopDepth::HighColor);
        assert!(take_depth_pick(&mut cpu, &mut back));
        let mut again = before.clone();
        keep_depth_pick(&cpu, &mut again, &back);
        apply_running(&mut cpu, &again, &back);
        assert_eq!(cpu.bus.win32.depth, DesktopDepth::HighColor);
        // The window sets `auto`, the depth from before the picks.
        apply_running(&mut cpu, &before, &again);
        assert_eq!(cpu.bus.win32.depth, DesktopDepth::Adapter);
        assert!(!cpu.bus.win32.depth_picked);
        let mut back = Settings {
            win32_depth: DesktopDepth::HighColor,
            ..before.clone()
        };
        assert_eq!(keep_depth_pick(&cpu, &mut back, &before), None);
        assert_eq!(back.win32_depth, DesktopDepth::HighColor);
    }

    /// A game's profile is laid over the pick: one without a depth line
    /// keeps it, and saving the profile from the game writes it; one with
    /// a line of its own, the pick's depth included, ends it, and saving
    /// can take that line back to `auto`.
    #[test]
    fn a_game_profile_is_laid_over_display_properties_pick() {
        let path = std::path::Path::new("/cfg/games");
        let base = Settings::default();
        let mut settings = base.clone();
        let start = |cpu: &mut Cpu, settings: &Settings, text: &str| {
            let mut over = base.clone();
            let pick = keep_depth_pick(cpu, &mut over, settings);
            let prepared = crate::games::prepare("game", &over, text, path, None).unwrap();
            apply_running(cpu, &prepared.settings, settings);
            let saved = profile_started(
                cpu,
                &prepared.settings,
                &base,
                pick.is_some(),
                prepared.own_win32_depth,
            );
            (prepared.settings, saved)
        };
        let mut cpu = picked_8(&mut settings);
        let plain = "[game]\nname=Game\n[autoexec]\nGAME\n";
        let (game, saved) = start(&mut cpu, &settings, plain);
        assert_eq!(game.win32_depth, DesktopDepth::Palette);
        assert_eq!(saved.win32_depth, DesktopDepth::Adapter);
        assert!(cpu.bus.win32.depth_picked);
        for line in ["auto", "8"] {
            let mut settings = base.clone();
            let mut cpu = picked_8(&mut settings);
            let own =
                format!("[game]\nname=Game\n[emulator]\nwindows_color_depth={line}\n[autoexec]\nGAME\n");
            let (game, saved) = start(&mut cpu, &settings, &own);
            assert_eq!(saved.win32_depth, game.win32_depth, "{line}");
            assert!(!cpu.bus.win32.depth_picked, "{line}");
            // The game's end puts the configuration's depth back.
            let mut back = base.clone();
            keep_depth_pick(&cpu, &mut back, &game);
            apply_running(&mut cpu, &back, &game);
            assert_eq!(cpu.bus.win32.depth, DesktopDepth::Adapter, "{line}");
        }
    }

    /// A pick while a game whose profile sets a depth runs lasts past
    /// the game's end, which puts back settings with another depth.
    #[test]
    fn a_pick_during_a_game_with_a_depth_lasts_past_its_end() {
        let base = Settings::default();
        let game = Settings {
            win32_depth: DesktopDepth::HighColor,
            ..base.clone()
        };
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        apply_running(&mut cpu, &game, &base);
        let mut settings = game.clone();
        crate::win32::user32::sysparams::set_desktop_depth(&mut cpu, DesktopDepth::Palette);
        assert!(take_depth_pick(&mut cpu, &mut settings));
        let mut back = base.clone();
        keep_depth_pick(&cpu, &mut back, &settings);
        apply_running(&mut cpu, &back, &settings);
        assert_eq!(cpu.bus.win32.depth, DesktopDepth::Palette);
    }

    /// True Color picked to undo a program's ChangeDisplaySettings with
    /// `auto` set, which gives True Color already: `auto` stays.
    #[test]
    fn a_pick_of_the_settings_own_depth_leaves_the_setting() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        let mut settings = Settings::default();
        crate::win32::user32::sysparams::set_desktop_depth(&mut cpu, DesktopDepth::TrueColor32);
        assert!(!take_depth_pick(&mut cpu, &mut settings));
        assert_eq!(settings.win32_depth, DesktopDepth::Adapter);
        assert_eq!(cpu.bus.win32.depth, DesktopDepth::Adapter);
        assert!(!cpu.bus.win32.depth_picked);
    }

    /// A machine at the prompt with `mb` MB of memory.
    fn at_prompt(mb: usize) -> Box<Cpu> {
        let mut cpu = Cpu::with_memory(std::path::PathBuf::from("."), mb);
        cpu.load_shell();
        assert!(cpu.shell_idle());
        cpu
    }

    /// The extended memory the machine reports, in KB: the CMOS's
    /// configured and found sizes, INT 15h AH=88h's and XMS's free memory.
    fn reported_kb(cpu: &mut Cpu) -> [u32; 4] {
        let mut cmos = |index: u8| {
            cpu.bus.cmos.write_index(index);
            cpu.bus.cmos.read_data() as u32
        };
        let configured = cmos(0x17) | cmos(0x18) << 8;
        let found = cmos(0x30) | cmos(0x31) << 8;
        let int15 = crate::interrupts::int15::extended_kb(&cpu.bus) as u32;
        let xms = cpu.bus.xms.free_kb(cpu.bus.ram().len() as u32).1;
        [configured, found, int15, xms]
    }

    /// A game launched at the prompt of a machine with less memory, as
    /// one from the Games page or dropped on the program is: the machine
    /// takes the profile's memsize, and DOS's memory stays as it was but
    /// for the size it records (#2910, The Fallen on 16 MB failed to
    /// start).
    #[test]
    fn a_game_profile_brings_its_memory() {
        let mut cpu = at_prompt(16);
        let text = "[game]\nwindows=builtin\n[emulator]\ncpu=pentium_iii\nmemsize=512\n\
                    [autoexec]\nds9.exe\n";
        let base = Settings::default();
        let dir = std::path::Path::new(".");
        let prepared = crate::games::prepare("ds9", &base, text, dir, None).unwrap();
        let mut low: Vec<u8> = cpu.bus.ram()[..0x10_0000].to_vec();
        // The List of Lists has the new size of the extended memory.
        let size = crate::dos_data::address(crate::dos_data::SYSVARS) + 0x45;
        low[size..size + 2].fill(0xFF);
        cpu.bus.write_8(0xF0_0000, 0x5A);
        assert_eq!(resize_memory(&mut cpu, &prepared.settings.memory()), None);
        assert_eq!(cpu.bus.ram().len(), 512 << 20);
        assert_eq!(cpu.bus.ram()[..0x10_0000], low[..], "DOS's memory kept");
        assert_eq!(cpu.bus.read_8(0xF0_0000), 0x5A);
        let extended = (511 * 1024) as u32;
        let [configured, found, int15, xms] = reported_kb(&mut cpu);
        // The CMOS's 16 bits top out at FFFFh KB.
        assert_eq!((configured, found, int15), (0xFFFF, 0xFFFF, extended));
        assert!(xms > extended - 1024, "XMS has the new memory free: {xms} KB");
        assert!(!cpu.bus.memory_derived);
        // The game's end puts the configuration's size back.
        assert_eq!(resize_memory(&mut cpu, &base.memory()), None);
        assert_eq!(cpu.bus.ram().len(), base.memory_mb() << 20);
        assert_eq!(reported_kb(&mut cpu)[..3], [15 * 1024; 3]);
        assert!(cpu.bus.memory_derived);
    }

    /// A game's profile that asks for another sound output is told that
    /// it waits for the next start; the settings the machine takes at
    /// once aren't.
    #[test]
    fn a_profile_hears_which_settings_wait_for_a_restart() {
        let running = Settings::default();
        let profile = "[emulator]\nmachine=svga_voodoo3\nmemsize=64\n[mixer]\naudio_output=null\n\
                       [autoexec]\ngame.exe\n";
        let dir = std::path::Path::new(".");
        let prepared = crate::games::prepare("g", &running, profile, dir, None).unwrap();
        assert_eq!(restart_settings(&running, &prepared.settings), ["audio_output"]);
        assert!(restart_settings(&running, &running).is_empty());
    }

    /// The memory shrinks only as far as nothing is held above the new
    /// end: an expanded memory page at the top of 64 MB keeps it.
    #[test]
    fn memory_held_at_the_top_keeps_the_size() {
        let mut cpu = at_prompt(64);
        let end = cpu.bus.ram().len() as u32;
        let page = cpu.bus.xms.take_page(end).unwrap();
        let small = Settings { memsize: Some(16), ..Settings::default() }.memory();
        let kept = resize_memory(&mut cpu, &small).expect("a warning");
        assert!(kept.contains("stays 64 MB"), "{kept}");
        assert_eq!(cpu.bus.ram().len(), 64 << 20);
        cpu.bus.xms.release_page(page);
        assert_eq!(resize_memory(&mut cpu, &small), None);
        assert_eq!(cpu.bus.ram().len(), 16 << 20);
    }
}
