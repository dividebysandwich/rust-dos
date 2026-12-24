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
    let gus = sound.ultrasound().map(crate::ultrasnd::installed);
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
            "{:?} {:?} {} {} {:?} {:?} {:?} {} {}",
            s.midisynth,
            s.soundfont,
            s.gus.builtin(),
            s.gus.ultradir(),
            s.mt32roms,
            s.mt32model,
            s.sc55roms,
            s.sc55model,
            s.midiport
        )
    };
    if !changed(&midi) {
        return warnings;
    }
    cpu.bus.mpu.remove_synth();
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
    } else if sound.midisynth != MidiSynth::None {
        match general_midi(cpu, &sound, &mut warnings) {
            Ok(what) => cpu
                .bus
                .log_string(&format!("[CONFIG] General MIDI with {}", what)),
            Err(why) => {
                cpu.bus
                    .log_string(&format!("[CONFIG] No General MIDI synthesizer ({})", why));
                cpu.bus.mpu.lack_synth(NO_SYNTH.to_string());
            }
        }
    }
    warnings
}

/// What a user is told whose game plays MIDI that nothing can play.
const NO_SYNTH: &str = "This game plays MIDI music, and there are no instruments for it. Install a General MIDI \
                        SoundFont (on Debian the package timgm6mb-soundfont) or pick one in the settings";

/// Start the General MIDI synthesizer that `midisynth` asks for, or where
/// its instruments aren't there the next best, with a warning if the user
/// chose them. Returns what plays, for the log, or why nothing does.
fn general_midi(
    cpu: &mut Cpu,
    sound: &SoundConfig,
    warnings: &mut Vec<String>,
) -> Result<String, String> {
    let chosen = sound.midisynth;
    if chosen != MidiSynth::Gus
        && let Some(path) = &sound.soundfont
    {
        match cpu.bus.mpu.load_soundfont(path) {
            Ok(()) => return Ok(format!("SoundFont {}", path.display())),
            Err(e) => warnings.push(format!("soundfont: {}", e)),
        }
    }
    // The system's before the patches for one who wants a SoundFont, and
    // after them for the others.
    if chosen == MidiSynth::SoundFont
        && let Some(what) = system_soundfont(cpu)
    {
        return Ok(what);
    }
    let error = match patches(cpu, sound) {
        Ok((bank, place)) => {
            cpu.bus.mpu.load_gus_patches(bank);
            if chosen == MidiSynth::SoundFont && sound.soundfont.is_none() {
                warnings.push("midisynth=soundfont needs a soundfont setting".to_string());
            }
            return Ok(format!("the Ultrasound patches {}", place));
        }
        Err(e) => e,
    };
    match chosen {
        MidiSynth::Gus => warnings.push(format!("midisynth=gus: {}", error)),
        MidiSynth::SoundFont if sound.soundfont.is_none() => {
            warnings.push("midisynth=soundfont needs a soundfont setting".to_string())
        }
        _ => {}
    }
    if chosen != MidiSynth::SoundFont
        && let Some(what) = system_soundfont(cpu)
    {
        return Ok(what);
    }
    Err(format!("no soundfont, and {}", error))
}

/// The Ultrasound patches: the user's own or the built-in ones, whether or
/// not their drive is there, else those in ULTRADIR. And where they are,
/// for the log.
fn patches(cpu: &Cpu, sound: &SoundConfig) -> Result<(PatchBank, String), String> {
    let in_dos = |dir: &str| {
        crate::ultrasnd::patch_bank(&cpu.bus.disk, dir)
            .map(|(bank, dir)| (bank, format!("in {}", dir)))
    };
    if !sound.gus.builtin() {
        return in_dos(&sound.gus.ultradir());
    }
    // Where ULTRADIR points when there is no software for the drive.
    crate::ultrasnd::bank().or_else(|e| in_dos("C:\\ULTRASND").map_err(|_| e))
}

/// Play the first General MIDI SoundFont of the system's that loads, in a
/// build without the Gravis patches. Returns what plays, for the log.
fn system_soundfont(cpu: &mut Cpu) -> Option<String> {
    if cfg!(feature = "gravis-patches") {
        return None;
    }
    for path in SYSTEM_SOUNDFONTS.iter().map(std::path::Path::new) {
        if !path.is_file() {
            continue;
        }
        match cpu.bus.mpu.load_soundfont(path) {
            Ok(()) => return Some(format!("the system's SoundFont {}", path.display())),
            Err(e) => cpu.bus.log_string(&format!(
                "[CONFIG] The system's SoundFont can't be used: {}",
                e
            )),
        }
    }
    None
}

/// Where Linux distributions put a General MIDI SoundFont for every
/// program: Debian's alternative that its SoundFont packages provide and
/// two of those packages' own files, then Fedora's and Arch's folder.
const SYSTEM_SOUNDFONTS: [&str; 5] = [
    "/usr/share/sounds/sf2/default-GM.sf2",
    "/usr/share/sounds/sf2/FluidR3_GM.sf2",
    "/usr/share/sounds/sf2/TimGM6mb.sf2",
    "/usr/share/soundfonts/default.sf2",
    "/usr/share/soundfonts/FluidR3_GM.sf2",
];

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
    // The library is the one the user's own configuration names.
    let library = crate::config::host_code().mt32lib;
    let roms = sound.mt32roms.as_deref();
    let (model, rate) = (sound.mt32model, crate::opl::RATE);
    let synth = crate::mt32::Mt32::open(roms, model, library.as_deref(), rate)?;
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
