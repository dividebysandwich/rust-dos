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
    if !changed(&midi) {
        return warnings;
    }
    cpu.bus.mpu.remove_synth();
    let soundfont = match sound.midisynth {
        MidiSynth::SoundFont => true,
        MidiSynth::Auto => sound.soundfont.is_some(),
        MidiSynth::Gus | MidiSynth::Mt32 | MidiSynth::Sc55 | MidiSynth::Host | MidiSynth::None => false,
    };
    if sound.midisynth == MidiSynth::Mt32 {
        match start_mt32(cpu, &sound) {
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
        match start_host(cpu, &sound) {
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
    /// What plays the MT-32's music in its place, the first time the
    /// program started from the prompt sends some. A port of the host may
    /// well have an MT-32 behind it, so it isn't told.
    pub fn poll(&mut self, cpu: &mut Cpu) -> Option<&'static str> {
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
        Some(synth)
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
pub fn silent_module(cpu: &Cpu, sound: &SoundConfig) -> Option<&'static str> {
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
