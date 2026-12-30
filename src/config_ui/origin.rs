//! Where each setting's value comes from while a game plays: which ones
//! its profile sets itself, which aren't saved yet, and which are the main
//! configuration's, with the key that leaves one to it again.

use super::draw::{self, Grid};
use super::item::Item;
use super::{ConfigUi, Host, Page};
use crate::config::{self, SettingKey, Settings};

/// The columns of the words `draw_origins` writes after a value.
const WORD: usize = 9;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Origin {
    /// The main configuration's value, or no game plays.
    Main,
    /// The game's profile sets it, or changes it with another setting.
    Game,
    /// Saving will write it into the profile, or take its line out.
    Unsaved,
}

impl Item {
    /// The settings of the configuration file that the row shows, none for
    /// a row that sets nothing.
    pub(super) fn keys(self) -> Vec<SettingKey> {
        use Item::*;
        let (section, keys): (&'static str, &[&'static str]) = match self {
            Volume(channel) => return vec![("mixer", channel.key())],
            VrSeat(axis) => return vec![("vr", crate::vr::SEAT_AXES[axis as usize])],
            SerialPort(n) => (
                "serial",
                &["serial1", "serial2", "serial3", "serial4"][n as usize..=n as usize],
            ),
            SerialIrq(n) => (
                "serial",
                &["serial1irq", "serial2irq", "serial3irq", "serial4irq"][n as usize..=n as usize],
            ),
            Scale => ("emulator", &["scale"]),
            Fullscreen => ("emulator", &["fullscreen"]),
            Aspect => ("emulator", &["aspect"]),
            Vrr => ("emulator", &["vrr"]),
            UiScale => ("emulator", &["ui_scale"]),
            FpsCap => ("emulator", &["fps_cap"]),
            Filter => ("emulator", &["filter"]),
            Upscaler => ("emulator", &["upscaler"]),
            Shader => ("emulator", &["shader"]),
            CrtCurvature => ("emulator", &["crt_curvature"]),
            CrtGlow => ("emulator", &["crt_glow"]),
            Monochrome => ("emulator", &["monochrome"]),
            MonitorEffects => ("emulator", &["monitor_effects"]),
            Post => ("emulator", &["post"]),
            Composite => ("emulator", &["composite"]),
            CompositeEra => ("emulator", &["composite_era"]),
            Cycles => ("emulator", &["cycles"]),
            AutoFps => ("emulator", &["auto_fps"]),
            AutoBusyOs => ("emulator", &["auto_busy_os"]),
            Core => ("emulator", &["core"]),
            Fpu => ("emulator", &["fpu"]),
            Cpu => ("emulator", &["cpu"]),
            Machine => ("emulator", &["machine"]),
            Renderer => ("emulator", &["renderer"]),
            Voodoo => ("emulator", &["voodoo"]),
            VoodooMemory => ("emulator", &["voodoo_model", "voodoo_memory"]),
            VoodooScale => ("emulator", &["voodoo_scale"]),
            VoodooScaleShader => ("emulator", &["voodoo_scale_shader"]),
            VoodooMsaa => ("emulator", &["voodoo_msaa"]),
            VoodooDither => ("emulator", &["voodoo_dither"]),
            VoodooGlideFile => ("emulator", &["voodoo_glide_file"]),
            VoodooAnisotropy => ("emulator", &["voodoo_anisotropy"]),
            VoodooTextureSampling => ("emulator", &["voodoo_texture_sampling"]),
            VoodooGamma => ("emulator", &["voodoo_gamma"]),
            PowerVr => ("emulator", &["powervr"]),
            ReelMagic => ("emulator", &["reelmagic"]),
            PowerVrFilter => ("emulator", &["powervr_filter"]),
            VeriteRisc => ("emulator", &["verite_risc"]),
            VeriteMhz => ("emulator", &["verite_mhz"]),
            VeriteRom => ("emulator", &["verite_rom"]),
            VeriteIrq => ("emulator", &["verite_irq"]),
            ToadForceMemory => ("emulator", &["toadforce_memory"]),
            ToadForceScale => ("emulator", &["toadforce_scale"]),
            ToadForceGamma => ("emulator", &["toadforce_gamma"]),
            ToadForceIdentity => ("emulator", &["toadforce_identity"]),
            VesaModes => ("emulator", &["extra_vesa_modes"]),
            VesaMemory => ("emulator", &["vesa_memory"]),
            Memsize => ("emulator", &["memsize"]),
            Ems => ("emulator", &["ems"]),
            Umb => ("emulator", &["umb"]),
            DosHigh => ("emulator", &["dos_high"]),
            Dpmi => ("emulator", &["dpmi"]),
            Win32 => ("emulator", &["builtin_windows"]),
            Win32Version => ("emulator", &["windows_version"]),
            Win32Locale => ("emulator", &["windows_locale"]),
            Win32Desktop => ("emulator", &["windows_resolution"]),
            Win32Depth => ("emulator", &["windows_color_depth"]),
            Win32SetupList => ("emulator", &["open_games_after_setup"]),
            DosVersion => ("emulator", &["dos_version"]),
            AnsiSys => ("emulator", &["ansi_sys"]),
            IdeHardDisks => ("emulator", &["ide_hard_disks"]),
            BootCdrom => ("emulator", &["boot_cdrom"]),
            FloppyController => ("emulator", &["floppy_controller"]),
            KeyboardLayout => ("emulator", &["keyboard_layout"]),
            MouseSensitivity => ("emulator", &["mouse_sensitivity"]),
            MouseAutocapture => ("emulator", &["mouse_autocapture"]),
            MouseCaptureMessages => ("emulator", &["mouse_capture_messages"]),
            MouseMenuHold => ("emulator", &["mouse_menu_hold"]),
            PadMenuHold => ("emulator", &["pad_menu_hold"]),
            PadKeyboardHold => ("emulator", &["pad_keyboard_hold"]),
            PauseInSettings => ("emulator", &["pause_in_settings"]),
            Priority => ("emulator", &["priority"]),
            VersionCheck => ("emulator", &["version_check"]),
            Almanac => ("emulator", &["almanac_auto_lookup"]),
            GameFixes => ("emulator", &["game_fixes"]),
            BypassWrappers => ("emulator", &["bypass_wrappers"]),
            KnownGoodNotice => ("emulator", &["known_good_notice"]),
            Rewind => ("emulator", &["rewind"]),
            RewindMemory => ("emulator", &["rewind_memory"]),
            RewindInterval => ("emulator", &["rewind_interval"]),
            HardDiskSpeed => ("emulator", &["hard_disk_speed"]),
            FloppyDiskSpeed => ("emulator", &["floppy_disk_speed"]),
            CdSpeed => ("emulator", &["cd_speed"]),
            CaptureDir => ("emulator", &["capture_dir"]),
            RecordUi => ("emulator", &["record_ui"]),
            RecordShader => ("emulator", &["record_shader"]),
            VrMode => ("vr", &["mode"]),
            VrScene => ("vr", &["scene"]),
            VrControllers => ("vr", &["controllers"]),
            VrSpatialAudio => ("vr", &["spatial_audio"]),
            VrScreenFit => ("vr", &["screen_fit"]),
            VrQuality => ("vr", &["quality"]),
            VrAmbientOcclusion => ("vr", &["ambient_occlusion"]),
            VrMsaa => ("vr", &["msaa"]),
            VrScreenGlow => ("vr", &["screen_glow"]),
            VrSceneScale => ("vr", &["scene_scale"]),
            VrSeatTurn => ("vr", &["seat_turn"]),
            VrKeyboard => ("vr", &["keyboard"]),
            VrTime => ("vr", &["time"]),
            VrTimeSpeed => ("vr", &["time_speed"]),
            VrLatitude => ("vr", &["latitude"]),
            VrWeather => ("vr", &["weather"]),
            VrWeatherSound => ("vr", &["weather_sound"]),
            VrLightning => ("vr", &["lightning"]),
            VrResolution => ("vr", &["resolution"]),
            VrFoveation => ("vr", &["foveation"]),
            VrRefresh => ("vr", &["refresh"]),
            VrGraphics => ("vr", &["graphics"]),
            Vfx1 => ("vfx1", &["enabled"]),
            Vfx1Port => ("vfx1", &["port"]),
            Vfx1Stereo => ("vfx1", &["stereo"]),
            Vfx1SwapEyes => ("vfx1", &["swap_eyes"]),
            Vfx1ViewSize => ("vfx1", &["view_size"]),
            Vfx1Steer => ("vfx1", &["steer"]),
            Vfx1StereoBios => ("vfx1", &["stereo_bios"]),
            SbType => ("sound", &["sbtype"]),
            SbPorts => ("sound", &["sbbase", "irq", "dma", "hdma"]),
            SbBase => ("sound", &["sbbase"]),
            SbIrq => ("sound", &["irq"]),
            SbDma => ("sound", &["dma"]),
            SbHdma => ("sound", &["hdma"]),
            Awe32Rom => ("sound", &["awe32rom"]),
            Awe32Ram => ("sound", &["awe32ram"]),
            Opl => ("sound", &["opl", "adlibgold"]),
            Gus => ("sound", &["gus"]),
            GusPorts => ("sound", &["gusbase", "gusirq", "gusdma"]),
            GusBase => ("sound", &["gusbase"]),
            GusIrq => ("sound", &["gusirq"]),
            GusDma => ("sound", &["gusdma"]),
            GusDrive => ("sound", &["gusdrive"]),
            UltraDir => ("sound", &["ultradir"]),
            Midi => ("sound", &["midisynth"]),
            SoundFont => ("sound", &["soundfont"]),
            Mt32Roms => ("sound", &["mt32roms"]),
            Mt32Model => ("sound", &["mt32model"]),
            Sc55Roms => ("sound", &["sc55roms"]),
            Sc55Model => ("sound", &["sc55model"]),
            MidiPort => ("sound", &["midiport"]),
            LptDac => ("sound", &["lpt_dac"]),
            TandySound => ("sound", &["tandy"]),
            Pit2GateAtStart => ("sound", &["pit2_gate_at_start"]),
            Cms => ("sound", &["cms"]),
            HardDiskNoise => ("sound", &["hard_disk_noise"]),
            FloppyDiskNoise => ("sound", &["floppy_disk_noise"]),
            Joystick => ("joystick", &["joysticktype"]),
            Deadzone => ("joystick", &["deadzone"]),
            PadMode => ("joystick", &["pad"]),
            PadMouse => ("joystick", &["padmouse"]),
            SpeakerFilter => ("mixer", &["speaker_filter"]),
            SbFilter => ("mixer", &["sb_filter"]),
            SbCoupling => ("mixer", &["sb_coupling"]),
            Reverb => ("mixer", &["reverb"]),
            Chorus => ("mixer", &["chorus"]),
            ReverbMix => ("mixer", &["reverb_mix"]),
            ChorusMix => ("mixer", &["chorus_mix"]),
            AudioBlocksize => ("mixer", &["blocksize"]),
            AudioPrebuffer => ("mixer", &["prebuffer"]),
            Ipx => ("network", &["ipx"]),
            IpxIrq => ("network", &["ipxirq"]),
            IpxFrame => ("network", &["ipxframe"]),
            Ne2000 => ("network", &["ne2000"]),
            NicBase => ("network", &["nicbase"]),
            NicIrq => ("network", &["nicirq"]),
            MacAddr => ("network", &["macaddr"]),
            Online => ("network", &["online"]),
            Relay => ("network", &["relay"]),
            Player => ("network", &["player"]),
            Lan => ("network", &["lan"]),
            LanHost => ("network", &["lanhost"]),
            Room => ("network", &["room"]),
            Password => ("network", &["password"]),
            Uart => ("serial", &["uart"]),
            MouseType => ("serial", &["mousetype"]),
            ModemListen => ("serial", &["modemlisten"]),
            ModemTelnet => ("serial", &["modemtelnet"]),
            PrinterOutput => ("printer", &["output"]),
            PrinterPaper => ("printer", &["paper"]),
            PrinterDpi => ("printer", &["dpi"]),
            PrinterMultipage => ("printer", &["multipage"]),
            PrinterTimeout => ("printer", &["timeout"]),
            MoreSettings => return vec![],
            ShellSuggestions => ("shell", &["autosuggest"]),
            ShellColors => ("shell", &["colors"]),
            SaveShellHistory => ("shell", &["save_history"]),
            // On the Hotkeys page, which marks the keys changed itself.
            HotkeyProfile => return Vec::new(),
            VrCenter | VrMarkKeyboard | VoodooOverlay | PortableMode | AlmanacFetch
            | AlmanacReport | Awe32Download | Sc55Download | Autoexec | PadButtons | Rooms
            | Phonebook => {
                return Vec::new();
            }
        };
        keys.iter().map(|&key| (section, key)).collect()
    }
}

impl ConfigUi {
    /// The settings that saving leaves to the main configuration: those
    /// `follow_configuration` was asked for that weren't changed since, on
    /// their rows (`changed`) or outside the window.
    pub(super) fn inherited(&self) -> Vec<SettingKey> {
        let Some(layer) = self
            .profile_layer
            .as_ref()
            .filter(|_| !self.inherit.is_empty())
        else {
            return Vec::new();
        };
        // Another of the game's settings can limit the main value, which
        // then isn't the one `following` gave.
        let home = self.home.as_deref();
        let followed = config::with_keys_of(&self.settings, &layer.base, &self.inherit, home);
        let changed = config::changed_keys(&self.settings, &followed, home);
        self.inherit
            .iter()
            .copied()
            .filter(|key| !changed.contains(key))
            .collect()
    }

    /// Where the values of the rows `items` come from.
    pub(super) fn origins(&self, items: &[Item]) -> Vec<Origin> {
        let Some(layer) = &self.profile_layer else {
            return vec![Origin::Main; items.len()];
        };
        let mut unsaved = config::changed_keys(&self.settings, &layer.saved, self.home.as_deref());
        unsaved.extend(
            self.inherited()
                .into_iter()
                .filter(|key| layer.own.contains(key)),
        );
        items
            .iter()
            .map(|item| {
                let keys = item.keys();
                if keys.iter().any(|key| unsaved.contains(key)) {
                    Origin::Unsaved
                } else if keys.iter().any(|k| {
                    [&layer.own, &layer.implied, &layer.affected]
                        .iter()
                        .any(|set| set.contains(k))
                }) {
                    Origin::Game
                } else {
                    Origin::Main
                }
            })
            .collect()
    }

    fn origin(&self, item: Item) -> Origin {
        self.origins(&[item])[0]
    }

    /// Whether `item` can be left to the main configuration: the game has
    /// a value of its own, which nothing else in its profile gives it.
    pub(super) fn can_follow(&self, item: Item) -> bool {
        self.origin(item) != Origin::Main && self.following(item).is_ok()
    }

    /// The settings as the game has them once `item` is left to the main
    /// configuration, or why that changes nothing. Another of the game's
    /// settings can limit the value: `cpu=386` takes 64 MB of `memsize`.
    fn following(&self, item: Item) -> Result<Settings, &'static str> {
        let layer = self
            .profile_layer
            .as_ref()
            .ok_or("No game's profile is running")?;
        let keys = item.keys();
        if let Some(key) = keys.iter().find(|key| layer.implied.contains(key)) {
            return Err(match *key {
                ("emulator", "builtin_windows") => {
                    "windows=builtin in the game's profile sets this"
                }
                _ => "With the almanac's settings this is the default or the game's own",
            });
        }
        let home = self.home.as_deref();
        let settings = config::with_keys_of(&self.settings, &layer.base, &keys, home);
        let changes = !config::changed_keys(&settings, &self.settings, home).is_empty();
        if changes || keys.iter().any(|key| layer.own.contains(key)) {
            return Ok(settings);
        }
        let differ = config::changed_keys(&settings, &layer.base, home);
        if keys.iter().any(|key| differ.contains(key)) {
            return Err("Another of the game's settings rules out the main value");
        }
        Ok(settings)
    }

    /// Give `item` the main configuration's value, which it follows from
    /// the next save on.
    pub(super) fn follow_configuration(&mut self, item: Item, host: &mut dyn Host) {
        let keys = item.keys();
        if self.profile_layer.is_none() || keys.is_empty() {
            return;
        }
        if self.origin(item) == Origin::Main {
            return self.info("This is the main configuration's value already");
        }
        match self.following(item) {
            Ok(settings) => self.settings = settings,
            Err(why) => return self.error(why),
        }
        // `changed` takes the row's settings out of `inherit`.
        self.changed(item, host);
        self.inherit.extend(keys);
        if self.status.is_none() && self.origin(item) == Origin::Unsaved {
            let home = self.home.as_deref();
            let base = self.profile_layer.as_ref().map(|layer| &layer.base);
            let limited = base.is_some_and(|base| {
                let differ = config::changed_keys(&self.settings, base, home);
                item.keys().iter().any(|key| differ.contains(key))
            });
            self.info(if limited {
                "F2 takes this out of the profile; another setting limits the main value"
            } else {
                "The main configuration's value; F2 takes the game's out of its profile"
            });
        }
    }

    /// Mark the rows of `items` shown in the grid rows `content` whose
    /// values, in the columns `cols`, aren't the main configuration's: in
    /// a colour of their own, and in words where there is room. The others
    /// that nobody chose say so.
    pub(super) fn draw_origins(
        &self,
        g: &mut Grid,
        content: std::ops::Range<usize>,
        items: &[Item],
        cols: (usize, usize),
    ) {
        let (start, end) = cols;
        let unchosen = self.settings.unchosen();
        let origins = self.origins(items).into_iter().enumerate();
        for ((i, origin), row) in origins.skip(self.scroll).zip(content) {
            // The value being typed has the columns to itself.
            if self.edit.is_some() && i == self.row {
                continue;
            }
            let (color, word) = match origin {
                Origin::Main => {
                    let mut keys = items[i].keys().into_iter();
                    if !self.has_default(items[i]) || !keys.all(|key| unchosen.contains(&key)) {
                        continue;
                    }
                    (draw::DIM, "default")
                }
                Origin::Game => (draw::OWN, "this game"),
                Origin::Unsaved => (draw::NOTE, "not saved"),
            };
            // A small picture's rows have no columns for the value.
            if origin != Origin::Main {
                g.recolor(start, row, end.saturating_sub(start), draw::BRIGHT, color);
            }
            let at = end.saturating_sub(WORD);
            if at > start && g.blank(at - 1, row, WORD + 1) {
                g.text_to(at, row, word, color, end);
            }
        }
    }

    /// Another setting is selected: while a game plays, what the status
    /// line said of the last one makes way for where this one's value
    /// comes from (`origin_note`).
    pub(super) fn selected_another(&mut self) {
        if self.profile_layer.is_some() && self.item().is_some() {
            self.status = None;
        }
    }

    /// What the status line says of the selected setting, if its value
    /// isn't the main configuration's.
    pub(super) fn origin_note(&self) -> Option<String> {
        let layer = self.profile_layer.as_ref()?;
        if matches!(self.page, Page::Drives | Page::Games) {
            return None;
        }
        let item = self.item()?;
        let says = match self.origin(item) {
            Origin::Main => return None,
            Origin::Game => "This game's value",
            Origin::Unsaved => "Not saved yet (F2)",
        };
        let main = item.value(&layer.base, self.home.as_deref());
        Some(format!("{says}. Main configuration: {main}"))
    }
}
