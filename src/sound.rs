//! Putting the configured sound hardware in place, for the rust-dos
//! program and the browser build alike.

use crate::config::{MidiSynth, SoundConfig};
use crate::cpu::Cpu;
use crate::gus::patch::PatchBank;

/// Install the configured sound hardware and the drive with the built-in
/// Ultrasound software, advertise them in the BLASTER, ULTRASND and
/// ULTRADIR environment variables, and give the MPU-401 its synthesizer.
/// With the configuration in place (`old`), only the parts that changed
/// are replaced, so a resident Ultrasound driver keeps its card when only
/// the Sound Blaster changes. Returns the problems.
pub fn apply_config(cpu: &mut Cpu, sound: &SoundConfig, old: Option<&SoundConfig>) -> Vec<String> {
    let mut warnings = Vec::new();
    // A changed configuration gets the checks the file's got.
    let mut sound = sound.clone();
    let mut old = old.cloned();
    if let Some(old) = &mut old {
        old.check();
        warnings.extend(sound.check().into_iter().map(|w| w.trim_start_matches("[sound]: ").to_string()));
    }
    let changed = |part: &dyn Fn(&SoundConfig) -> String| old.as_ref().is_none_or(|old| part(old) != part(&sound));

    let awe32 = |s: &SoundConfig| s.card().is_some_and(|sb| sb.model == crate::sb::SbModel::Awe32);
    if awe32(&sound) && changed(&|s| format!("{} {:?} {}", awe32(s), s.awe32rom, s.awe32ram)) {
        let rom = match load_awe32_rom(&sound) {
            Ok((rom, path)) => {
                cpu.bus.log_string(&format!("[CONFIG] AWE32 ROM {}", path.display()));
                rom
            }
            Err(e) => {
                warnings.push(format!("awe32rom: {}", e));
                std::sync::Arc::from([])
            }
        };
        cpu.bus.set_awe_setup(rom, sound.awe32ram);
    }
    if changed(&|s| format!("{:?} {:?}", s.card(), s.fm_chip())) {
        cpu.bus.configure_sound(sound.card(), sound.fm_chip());
        let blaster = sound.card().map(|sb| sb.blaster()).unwrap_or_default();
        cpu.set_env("BLASTER", &blaster);
    }
    let gus = sound.ultrasound();
    if changed(&|s| format!("{:?}", s.ultrasound().and_then(|g| g.drive)))
        && let Err(e) = cpu.bus.mount_ultrasnd(gus.as_ref().and_then(|g| g.drive))
    {
        warnings.push(format!("gusdrive: {}", e));
    }
    match &gus {
        Some(g) => {
            cpu.set_env("ULTRASND", &g.ultrasnd());
            cpu.set_env("ULTRADIR", &g.ultradir());
        }
        None => {
            cpu.set_env("ULTRASND", "");
            cpu.set_env("ULTRADIR", "");
        }
    }
    if changed(&|s| format!("{:?}", s.ultrasound().map(|g| (g.base, g.irq, g.dma)))) {
        cpu.bus.configure_gus(gus);
    }
    if changed(&|s| format!("{:?}", s.adlib_gold())) {
        cpu.bus.configure_adlib_gold(sound.adlib_gold());
    }
    if changed(&|s| s.lpt_dac.name().to_string()) {
        cpu.bus.configure_lpt_dac(sound.lpt_dac);
    }
    if changed(&|s| format!("{:?}", s.cms_chips())) {
        cpu.bus.configure_cms(sound.cms_chips());
    }
    if changed(&|s| s.tandy.name().to_string()) {
        cpu.bus.configure_tandy_sound(sound.tandy);
    }
    if changed(&|s| s.pit2_gate_at_start.to_string()) {
        cpu.bus.set_pit2_gate_at_start(sound.pit2_gate_at_start);
    }

    let midi = |s: &SoundConfig| {
        format!(
            "{:?} {:?} {} {} {:?} {:?} {:?} {:?} {} {}",
            s.midisynth,
            s.soundfont,
            s.gus.builtin(),
            s.gus.ultradir(),
            s.mt32roms,
            s.mt32model,
            s.mt32lib,
            s.sc55roms,
            s.sc55model,
            s.midiport
        )
    };
    if changed(&midi) {
        warnings.extend(start_midi(cpu, &sound));
    }
    warnings
}

/// Give the MPU-401 the synthesizer `sound` asks for, in place of the one
/// it has. Returns the problems.
fn start_midi(cpu: &mut Cpu, sound: &SoundConfig) -> Vec<String> {
    let mut warnings = Vec::new();
    cpu.bus.mpu.remove_synth();
    let soundfont = match sound.midisynth {
        MidiSynth::SoundFont => true,
        MidiSynth::Auto => sound.soundfont.is_some(),
        MidiSynth::Gus | MidiSynth::Mt32 | MidiSynth::Sc55 | MidiSynth::Host | MidiSynth::None => false,
    };
    if sound.midisynth == MidiSynth::Mt32 {
        match start_mt32(cpu, sound) {
            Ok(what) => cpu.bus.log_string(&format!("[CONFIG] MIDI on the {}", what)),
            Err(e) => warnings.push(format!("midisynth=mt32: {}", e)),
        }
    } else if sound.midisynth == MidiSynth::Sc55 {
        match crate::sc55::Sc55::open(sound.sc55roms.as_deref(), &sound.sc55model, crate::opl::RATE) {
            Ok(synth) => {
                let what = cpu.bus.mpu.load_sc55(synth);
                cpu.bus.log_string(&format!("[CONFIG] MIDI on the Sound Canvas {}", what));
            }
            Err(e) => warnings.push(format!("midisynth=sc55: {}", e)),
        }
    } else if sound.midisynth == MidiSynth::Host {
        match start_host(cpu, sound) {
            Ok(name) => cpu.bus.log_string(&format!("[CONFIG] MIDI out of the host's port {}", name)),
            Err(e) => warnings.push(format!("midisynth=host: {}", e)),
        }
    } else if soundfont {
        match &sound.soundfont {
            Some(path) => match cpu.bus.mpu.load_soundfont(path) {
                Ok(()) => cpu
                    .bus
                    .log_string(&format!("[CONFIG] General MIDI with SoundFont {}", path.display())),
                Err(e) => warnings.push(format!("soundfont: {}", e)),
            },
            None => warnings.push("midisynth=soundfont needs a soundfont setting".to_string()),
        }
    } else if sound.midisynth != MidiSynth::None {
        // The built-in patches whether or not their drive is there.
        let bank = if sound.gus.builtin() {
            Ok((PatchBank::builtin(), "built into rust-dos".to_string()))
        } else {
            crate::ultrasnd::patch_bank(&cpu.bus.disk, &sound.gus.ultradir()).map(|(bank, dir)| (bank, format!("in {}", dir)))
        };
        match bank {
            Ok((bank, place)) => {
                cpu.bus
                    .log_string(&format!("[CONFIG] General MIDI with the Ultrasound patches {}", place));
                cpu.bus.mpu.load_gus_patches(bank);
            }
            Err(e) if sound.midisynth == MidiSynth::Gus => warnings.push(format!("midisynth=gus: {}", e)),
            Err(e) => cpu.bus.log_string(&format!(
                "[CONFIG] No General MIDI synthesizer (no soundfont, and {})",
                e
            )),
        }
    }
    warnings
}

/// Notices music made for a Roland MT-32 that something else plays: the
/// notes are right, but the instruments are others. Some players want it
/// so, and a program that runs is told of once.
#[derive(Default)]
pub struct Mt32Music {
    told: bool,
}

impl Mt32Music {
    /// Look at what programs sent, each frame. Returns a title and a line
    /// that say what plays the MT-32's music in its place, the first time
    /// the program started from the prompt sends some. A port of the host
    /// may well have an MT-32 behind it, so that isn't told.
    pub fn poll(&mut self, cpu: &mut Cpu) -> Option<(String, &'static str)> {
        let news = cpu.bus.mpu.take_news();
        if cpu.shell_idle() {
            self.told = false;
        }
        if self.told || !(news.mt32_setup || news.midi && started_for_mt32(cpu)) {
            return None;
        }
        let synth = match cpu.bus.mpu.synth_name() {
            "gus" => "the Ultrasound patches",
            "soundfont" => "the SoundFont",
            "sc55" => "the Sound Canvas",
            _ => return None,
        };
        self.told = true;
        let title = format!("Roland MT-32 music, playing on {}", synth);
        cpu.bus.log_string(&format!("[MIDI] {}", title));
        Some((title, "For the original sound, choose MT-32 in the Sound settings"))
    }
}

/// Whether the program running is one known to have been started with
/// music for the MT-32, for a game that plays the MT-32's own sounds:
/// nothing it sends tells it from General MIDI. That is The Secret of
/// Monkey Island from floppies (EGA and VGA, in any language: `000.LFL`
/// is its index, which the CD version doesn't have), with R on its
/// command line.
fn started_for_mt32(cpu: &mut Cpu) -> bool {
    let psp = cpu.current_psp;
    if crate::mcb::read_name(&mut cpu.bus, psp.wrapping_sub(1)) != "MONKEY" {
        return false;
    }
    let tail = psp as u32 * 16 + 0x80;
    let length = cpu.bus.guest_read_8(tail).min(126) as u32;
    let line: Vec<u8> = (1..=length).map(|i| cpu.bus.guest_read_8(tail + i)).collect();
    line.split(|b| b.is_ascii_whitespace()).any(|word| word.eq_ignore_ascii_case(b"r"))
        && cpu.bus.disk.is_file("000.LFL")
}

/// What to tell the player when the module `sound` asks for doesn't play,
/// so that a game set up for it is silent: the reason is in the log, which
/// a player of a game that starts by itself doesn't see.
fn silent_module(cpu: &Cpu, sound: &SoundConfig) -> Option<&'static str> {
    let playing = cpu.bus.mpu.synth_name();
    match sound.midisynth {
        MidiSynth::Mt32 if playing != "mt32" => {
            Some("The MT-32 can't play: no MIDI music (see Sound in the settings)")
        }
        MidiSynth::Sc55 if playing != "sc55" => {
            Some("The Sound Canvas can't play: no MIDI music (see Sound in the settings)")
        }
        _ => None,
    }
}

/// Whether the ROMs of the module `sound` asks for are there.
fn module_found(sound: &SoundConfig) -> bool {
    match sound.midisynth {
        #[cfg(not(target_arch = "wasm32"))]
        MidiSynth::Mt32 => {
            let (roms, lib) = (sound.mt32roms.as_deref(), sound.mt32lib.as_deref());
            crate::mt32::find(roms, sound.mt32model, lib).is_ok()
        }
        MidiSynth::Sc55 => {
            crate::sc55::rom::find(sound.sc55roms.as_deref(), &sound.sc55model).is_some()
        }
        _ => false,
    }
}

/// Watches for a module that can't play (`silent_module`), for a frontend
/// to tell the player once. A player who then puts the ROMs in the folder
/// the settings window names changes no setting, so the module is tried
/// again as the window closes.
#[derive(Default)]
pub struct SilentModule {
    /// What the player was told, for as long as it holds.
    told: Option<&'static str>,
    /// Whether the settings window was open the last time.
    window: bool,
}

impl SilentModule {
    /// Look at the module, each frame: `sound` is what the machine has,
    /// and `window` whether the settings window is open, which the message
    /// waits for. Returns what to tell the player.
    pub fn poll(
        &mut self,
        cpu: &mut Cpu,
        sound: &SoundConfig,
        window: bool,
    ) -> Option<&'static str> {
        let was_open = std::mem::replace(&mut self.window, window);
        if window {
            return None;
        }
        if was_open && silent_module(cpu, sound).is_some() && module_found(sound) {
            for warning in start_midi(cpu, sound) {
                cpu.bus.log_string(&format!("[CONFIG] Warning: {}", warning));
            }
            // A program that runs has set the module up already.
            cpu.bus.mpu.after_load();
        }
        let silent = silent_module(cpu, sound);
        if silent == self.told {
            return None;
        }
        self.told = silent;
        silent
    }
}

/// The AWE32's ROM, from the configured place or the usual ones, and
/// where it came from.
fn load_awe32_rom(sound: &SoundConfig) -> Result<(std::sync::Arc<[i16]>, std::path::PathBuf), String> {
    use crate::awe32::rom;
    let path = rom::find(sound.awe32rom.as_deref()).ok_or_else(|| match &sound.awe32rom {
        Some(path) => format!("no {} at {}; the ROM's General MIDI sounds are silent", rom::FILE_NAME, path.display()),
        None => format!(
            "no {} found; General MIDI sounds are silent",
            rom::FILE_NAME
        ),
    })?;
    Ok((rom::load(&path)?, path))
}

/// Give the MPU-401 munt's MT-32 with the configured ROMs. Returns what
/// plays.
#[cfg(not(target_arch = "wasm32"))]
fn start_mt32(cpu: &mut Cpu, sound: &SoundConfig) -> Result<String, String> {
    let synth =
        crate::mt32::Mt32::open(sound.mt32roms.as_deref(), sound.mt32model, sound.mt32lib.as_deref(), crate::opl::RATE)?;
    Ok(cpu.bus.mpu.load_mt32(synth))
}

#[cfg(target_arch = "wasm32")]
fn start_mt32(_: &mut Cpu, _: &SoundConfig) -> Result<String, String> {
    Err("the browser has no MT-32".to_string())
}

/// Send the MPU-401's MIDI out of the configured port of the host. Returns
/// the port's name.
#[cfg(all(feature = "hostmidi", not(target_arch = "wasm32")))]
fn start_host(cpu: &mut Cpu, sound: &SoundConfig) -> Result<String, String> {
    let port = crate::midiout::HostMidi::open(&sound.midiport)?;
    Ok(cpu.bus.mpu.open_host(port))
}

#[cfg(not(all(feature = "hostmidi", not(target_arch = "wasm32"))))]
fn start_host(_: &mut Cpu, _: &SoundConfig) -> Result<String, String> {
    Err("this build has no MIDI out of the host (the `hostmidi` feature)".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A machine with a program running, as DOS leaves it: its name in
    /// the memory block before its PSP, and its command line.
    fn running(name: &str, arguments: &str, root: &std::path::Path) -> Box<Cpu> {
        let mut cpu = Cpu::new(root.to_path_buf());
        apply_config(&mut cpu, &SoundConfig::default(), None);
        cpu.current_psp = 0x2000;
        crate::mcb::name_program(&mut cpu.bus, 0x2000, name);
        cpu.set_command_tail(0x2000, arguments);
        cpu
    }

    /// The floppy versions of The Secret of Monkey Island send an MT-32
    /// nothing but notes, so only how it was started tells. It is told
    /// once, and not with AdLib's music, the CD version or another game.
    #[test]
    fn monkey_island_started_for_an_mt32_is_told_once() {
        let floppy = crate::test_dir::path("mt32-music-floppy");
        let cd = crate::test_dir::path("mt32-music-cd");
        std::fs::create_dir_all(&floppy).unwrap();
        std::fs::create_dir_all(&cd).unwrap();
        std::fs::write(floppy.join("000.LFL"), b"index").unwrap();
        let told = |name, arguments, root| {
            let mut cpu = running(name, arguments, root);
            let mut music = Mt32Music::default();
            assert_eq!(music.poll(&mut cpu), None, "{} sent nothing yet", name);
            [0; 2].map(|_| {
                cpu.bus.mpu.write_data(0xB0);
                music.poll(&mut cpu).map(|(title, _)| title)
            })
        };
        let title = "Roland MT-32 music, playing on the Ultrasound patches";
        let once = [Some(title.to_string()), None];
        assert_eq!(told("MONKEY.EXE", "r", &floppy), once);
        assert_eq!(told("MONKEY.EXE", "e R", &floppy), once);
        assert_eq!(told("MONKEY.EXE", "a", &floppy), [None, None]);
        assert_eq!(told("MONKEY.EXE", "r", &cd), [None, None]);
        assert_eq!(told("OTHER.EXE", "r", &floppy), [None, None]);
    }

    /// A game that starts from the window's launch choices starts after
    /// the window was open: the message waits for it to close, comes once,
    /// and comes again only after another synthesizer. The library isn't
    /// there on any computer, whether it has munt and ROMs or not.
    #[test]
    fn a_silent_module_is_told_once_the_window_is_closed() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        let silent = SoundConfig {
            midisynth: MidiSynth::Mt32,
            mt32lib: Some(std::path::PathBuf::from("no-such-munt")),
            ..SoundConfig::default()
        };
        let other = SoundConfig {
            midisynth: MidiSynth::None,
            ..SoundConfig::default()
        };
        let mut watch = SilentModule::default();
        assert_eq!(
            watch.poll(&mut cpu, &silent, true),
            None,
            "the window is open"
        );
        let told = watch.poll(&mut cpu, &silent, false);
        assert!(
            told.is_some_and(|text| text.contains("MT-32")),
            "{:?}",
            told
        );
        assert_eq!(watch.poll(&mut cpu, &silent, false), None, "told already");
        assert_eq!(watch.poll(&mut cpu, &silent, true), None);
        assert_eq!(
            watch.poll(&mut cpu, &silent, false),
            None,
            "told before the window opened"
        );
        assert_eq!(watch.poll(&mut cpu, &other, false), None);
        assert_eq!(
            watch.poll(&mut cpu, &silent, false),
            told,
            "asked for again"
        );
    }
}
