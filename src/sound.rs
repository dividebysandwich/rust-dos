//! Putting the configured sound hardware in place, for the rust-dos
//! program and the browser build alike.

use crate::config::{MidiSynth, SoundConfig};
use crate::cpu::Cpu;
use crate::gus::builtin::INSTALLED;
use crate::gus::patch::PatchBank;

/// Install the configured sound hardware and the drive with the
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
    // The user may have put the software in place, or taken it away, since
    // the last time: its drive comes and goes with ULTRADIR.
    let missing = sound.ultrasound().is_some_and(|g| g.builtin())
        && gus.as_ref().is_some_and(|g| g.drive.is_none());
    let moved = std::mem::replace(&mut cpu.bus.ultrasnd_missing, missing) != missing;
    if (moved || changed(&|s| format!("{:?}", s.ultrasound().and_then(|g| g.drive))))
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
    if let Some(module) = Module::of(&sound) {
        match module.start(cpu, &sound) {
            Ok(what) => cpu.bus.log_string(&format!("[CONFIG] MIDI on the {}", what)),
            Err(silence) => {
                warnings.push(format!("midisynth={}: {}", module.setting(), silence.reason));
                cpu.bus.mpu.lack_synth(module.title(), &silence.detail);
            }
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
                cpu.bus.mpu.lack_synth(NO_SYNTH, GET_SYNTH);
            }
        }
    }
    warnings
}

/// The emulated MIDI modules, which need ROMs that rust-dos doesn't come
/// with. Nothing else plays in place of one that can't.
#[derive(Clone, Copy)]
enum Module {
    Mt32,
    Sc55,
}

/// Why a module can't play.
struct Silence {
    /// In full, for the log.
    reason: String,
    /// What to tell the user, under the module's `title`.
    detail: String,
}

impl Module {
    /// The one that `sound` asks for.
    fn of(sound: &SoundConfig) -> Option<Self> {
        match sound.midisynth {
            MidiSynth::Mt32 => Some(Self::Mt32),
            MidiSynth::Sc55 => Some(Self::Sc55),
            _ => None,
        }
    }

    /// What `midisynth` calls it.
    fn setting(self) -> &'static str {
        match self {
            Self::Mt32 => "mt32",
            Self::Sc55 => "sc55",
        }
    }

    /// What a user is told whose game plays MIDI that it can't play.
    fn title(self) -> &'static str {
        match self {
            Self::Mt32 => "This game plays MIDI music, and the MT-32 can't play it",
            Self::Sc55 => "This game plays MIDI music, and the Sound Canvas can't play it",
        }
    }

    /// Give the MPU-401 the module as `sound` has it, in place of what it
    /// has. Returns what plays, for the log. Where the module can't play,
    /// the MPU-401 stays as it is.
    fn start(self, cpu: &mut Cpu, sound: &SoundConfig) -> Result<String, Silence> {
        match self {
            Self::Mt32 => start_mt32(cpu, sound),
            Self::Sc55 => {
                let (roms, model) = (sound.sc55roms.as_deref(), &sound.sc55model);
                let synth = crate::sc55::Sc55::open(roms, model, crate::opl::RATE);
                let synth = synth.map_err(|reason| {
                    let problem = match crate::sc55::rom::find(roms, model) {
                        Some(_) => "The Sound Canvas ROMs can't be used",
                        None => "No Sound Canvas ROMs found",
                    };
                    let detail = format!("{problem} (F1 on Sound Canvas ROMs in the settings helps)");
                    Silence { reason, detail }
                })?;
                cpu.bus.mpu.remove_synth();
                Ok(format!("Sound Canvas {}", cpu.bus.mpu.load_sc55(synth)))
            }
        }
    }
}

/// Try the module `sound` asks for again where it couldn't play, for a
/// user who has put its ROMs in place since: that changes no setting. A
/// frontend calls this as the settings window closes, which names their
/// folders.
pub fn look_for_module(cpu: &mut Cpu, sound: &SoundConfig) {
    if let Some(module) = Module::of(sound)
        && cpu.bus.mpu.synth_name() == "none"
    {
        // The reason is in the log already.
        let _ = start_late(cpu, sound, module);
    }
}

/// Start `module` for a program that may have set it up already.
fn start_late(cpu: &mut Cpu, sound: &SoundConfig, module: Module) -> Result<(), Silence> {
    let what = module.start(cpu, sound)?;
    cpu.bus.log_string(&format!("[MIDI] MIDI on the {what}"));
    cpu.bus.mpu.after_load();
    Ok(())
}

/// What a user is told whose game plays MIDI that nothing can play.
const NO_SYNTH: &str = "This game plays MIDI music, and there are no instruments for it";

/// And what to do about it. Only a build without the Gravis patches looks
/// for the system's SoundFont, when it starts (`system_soundfont`).
const GET_SYNTH: &str = if cfg!(feature = "gravis-patches") {
    "Pick a SoundFont in the settings"
} else {
    "Install a General MIDI SoundFont (on Debian the package timgm6mb-soundfont) and start \
     rust-dos again, or pick one in the settings"
};

/// Start the General MIDI synthesizer that `midisynth` asks for, or where
/// its instruments aren't there the next best, with a warning if the user
/// chose them: the SoundFont picked in the settings, the patches, then the
/// system's SoundFont. Returns what plays, for the log, or why nothing
/// does.
fn general_midi(
    cpu: &mut Cpu,
    sound: &SoundConfig,
    warnings: &mut Vec<String>,
) -> Result<String, String> {
    let chosen = sound.midisynth;
    // After the patches for one who asks for those (below).
    if chosen != MidiSynth::Gus
        && let Some(what) = picked_soundfont(cpu, sound, warnings)
    {
        return Ok(what);
    }
    // The system's before the patches for one who wants a SoundFont, and
    // after them for the others.
    if chosen == MidiSynth::SoundFont {
        if let Some(what) = system_soundfont(cpu) {
            return Ok(what);
        }
        if sound.soundfont.is_none() {
            warnings.push("midisynth=soundfont needs a soundfont setting".to_string());
        }
    }
    let error = match patches(cpu, sound) {
        Ok((bank, place)) => {
            cpu.bus.mpu.load_gus_patches(bank);
            return Ok(format!("the Ultrasound patches {}", place));
        }
        Err(e) => e,
    };
    if chosen == MidiSynth::Gus {
        warnings.push(format!("midisynth=gus: {}", error));
        if let Some(what) = picked_soundfont(cpu, sound, warnings) {
            return Ok(what);
        }
    }
    if chosen != MidiSynth::SoundFont
        && let Some(what) = system_soundfont(cpu)
    {
        return Ok(what);
    }
    Err(format!("no soundfont, and {}", error))
}

/// Play the SoundFont picked in the settings, if there is one and it
/// loads: a warning says why it doesn't. Returns what plays, for the log.
fn picked_soundfont(
    cpu: &mut Cpu,
    sound: &SoundConfig,
    warnings: &mut Vec<String>,
) -> Option<String> {
    let path = sound.soundfont.as_ref()?;
    match cpu.bus.mpu.load_soundfont(path) {
        Ok(()) => Some(format!("SoundFont {}", path.display())),
        Err(e) => {
            warnings.push(format!("soundfont: {}", e));
            None
        }
    }
}

/// What to tell the user on the screen since the last call, each a title
/// over details: the machine's `notices`, and that a program plays MIDI
/// which nothing plays. `sound` is what the machine has. ULTRADIR may be
/// on a drive mounted since `apply_config` looked there, such as a game's
/// own C:, and a module's ROMs may have been put in place, so the patches
/// or the module of `sound` are looked for once more first, and play from
/// here on if they are there.
pub fn take_notices(cpu: &mut Cpu, sound: &SoundConfig) -> Vec<(String, String)> {
    if let Some((title, mut detail)) = cpu.bus.mpu.take_unheard() {
        let plays = if let Some(module) = Module::of(sound) {
            let late = start_late(cpu, sound, module);
            late.map_err(|silence| detail = silence.detail).is_ok()
        } else if let Ok((bank, place)) = patches(cpu, sound) {
            cpu.bus.log_string(&format!(
                "[MIDI] General MIDI with the Ultrasound patches {place}"
            ));
            cpu.bus.mpu.remove_synth();
            cpu.bus.mpu.load_gus_patches(bank);
            // The instruments the program has picked by now.
            cpu.bus.mpu.after_load();
            true
        } else {
            false
        };
        if !plays {
            cpu.bus.log_string(&format!("[MIDI] {title}. {detail}"));
            cpu.bus.notices.push((title, detail));
        }
    }
    std::mem::take(&mut cpu.bus.notices)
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
    crate::ultrasnd::bank().or_else(|e| in_dos(INSTALLED).map_err(|_| e))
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
/// Not Debian's compressed ones (`/usr/share/sounds/sf3`), which would add
/// seconds to each start.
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
fn start_mt32(cpu: &mut Cpu, sound: &SoundConfig) -> Result<String, Silence> {
    // The library is the one the user's own configuration names.
    let library = crate::config::host_code().mt32lib;
    let roms = sound.mt32roms.as_deref();
    let (model, rate) = (sound.mt32model, crate::opl::RATE);
    let synth = crate::mt32::Mt32::open(roms, model, library.as_deref(), rate);
    let synth = synth.map_err(|problem| Silence {
        detail: format!("{} (F1 on MT-32 ROMs in the settings helps)", problem.short()),
        reason: problem.to_string(),
    })?;
    cpu.bus.mpu.remove_synth();
    Ok(cpu.bus.mpu.load_mt32(synth))
}

#[cfg(target_arch = "wasm32")]
fn start_mt32(_: &mut Cpu, _: &SoundConfig) -> Result<String, Silence> {
    let reason = "the browser has no MT-32".to_string();
    Err(Silence { detail: "The browser has no MT-32".to_string(), reason })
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

// Of a build with the patches: what one without them plays depends on the
// SoundFonts of the system it is tested on.
#[cfg(all(test, feature = "gravis-patches"))]
mod tests {
    use super::*;

    /// A SoundFont that doesn't load gives way to the patches, with a
    /// warning, instead of leaving games without music.
    #[test]
    fn the_patches_play_for_a_soundfont_that_does_not_load() {
        let root = crate::test_dir::path("sound-soundfont");
        std::fs::create_dir_all(&root).unwrap();
        let mut cpu = Cpu::new(root.clone());
        let sound = SoundConfig {
            soundfont: Some(root.join("none.sf2")),
            ..SoundConfig::default()
        };
        let warnings = apply_config(&mut cpu, &sound, None);
        assert_eq!(cpu.bus.mpu.synth_name(), "gus");
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        assert!(warnings[0].starts_with("soundfont: "), "{warnings:?}");
    }

    /// Without any instruments, the first note a program plays is told of
    /// on the screen, with advice that this build follows.
    #[test]
    fn a_note_without_instruments_is_told_of() {
        let root = crate::test_dir::path("sound-none");
        std::fs::create_dir_all(&root).unwrap();
        let mut cpu = Cpu::new(root);
        let mut sound = SoundConfig::default();
        sound.gus.drive = None;
        apply_config(&mut cpu, &sound, None);
        assert_eq!(cpu.bus.mpu.synth_name(), "none");
        assert!(take_notices(&mut cpu, &sound).is_empty());
        for byte in [0x90, 0x3C, 0x40] {
            cpu.bus.mpu.write_data(byte);
        }
        let told = (NO_SYNTH.to_string(), GET_SYNTH.to_string());
        assert_eq!(take_notices(&mut cpu, &sound), [told]);
        assert!(!GET_SYNTH.contains("Install"), "{GET_SYNTH}");
    }

    fn play_a_note(cpu: &mut Cpu) {
        for byte in [0x90, 0x3C, 0x40] {
            cpu.bus.mpu.write_data(byte);
        }
    }

    /// Where the chosen module has no ROMs, the first note is told of
    /// once, by that module's name, also where General MIDI has no
    /// instruments either. The folder is empty, so no computer plays,
    /// whether it has munt and ROMs or not.
    #[test]
    fn a_note_for_a_module_without_roms_is_told_of_once() {
        for (midisynth, name) in [(MidiSynth::Mt32, "MT-32"), (MidiSynth::Sc55, "Sound Canvas")] {
            let root = crate::test_dir::path(&format!("sound-no-{name}"));
            let roms = root.join("roms");
            std::fs::create_dir_all(&roms).unwrap();
            let mut cpu = Cpu::new(root);
            let mut sound = SoundConfig {
                midisynth,
                mt32roms: Some(roms.clone()),
                sc55roms: Some(roms),
                ..SoundConfig::default()
            };
            sound.gus.drive = None;
            let warnings = apply_config(&mut cpu, &sound, None);
            assert_eq!(warnings.len(), 1, "{warnings:?}");
            assert!(take_notices(&mut cpu, &sound).is_empty(), "no note yet");
            play_a_note(&mut cpu);
            let told = take_notices(&mut cpu, &sound);
            let [(title, detail)] = &told[..] else {
                panic!("{told:?}")
            };
            assert!(title.contains(name), "{title}");
            assert!(detail.contains(&format!("F1 on {name} ROMs")), "{detail}");
            // Neither the notes after it nor the settings window closing
            // with the ROMs still missing tell it again.
            look_for_module(&mut cpu, &sound);
            play_a_note(&mut cpu);
            assert!(take_notices(&mut cpu, &sound).is_empty());
            // The next program's first note does.
            cpu.bus.mpu.reset();
            play_a_note(&mut cpu);
            assert_eq!(take_notices(&mut cpu, &sound), told);
        }
    }

    /// The MT-32's ROMs, put in their folder while rust-dos runs, play
    /// from the next first note or once the settings window closes, and
    /// nothing is told of then. Needs munt and the ROMs
    /// (`RUST_DOS_MT32_ROMS`), and skips itself without them.
    #[test]
    fn mt32_roms_put_there_later_play() {
        let Some(from) = std::env::var_os("RUST_DOS_MT32_ROMS").map(std::path::PathBuf::from) else {
            eprintln!("skipped: no RUST_DOS_MT32_ROMS");
            return;
        };
        let model = crate::config::Mt32Model::Auto;
        if let Err(problem) = crate::mt32::find(Some(&from), model, None) {
            eprintln!("skipped: {problem}");
            return;
        }
        for window in [false, true] {
            let root = crate::test_dir::path(&format!("sound-later-roms-{window}"));
            let roms = root.join("roms");
            std::fs::create_dir_all(&roms).unwrap();
            let mut cpu = Cpu::new(root);
            let sound = SoundConfig {
                midisynth: MidiSynth::Mt32,
                mt32roms: Some(roms.clone()),
                ..SoundConfig::default()
            };
            apply_config(&mut cpu, &sound, None);
            assert_eq!(cpu.bus.mpu.synth_name(), "none");
            if window {
                // Told of already in the program that runs.
                play_a_note(&mut cpu);
                assert_eq!(take_notices(&mut cpu, &sound).len(), 1);
            }
            for file in std::fs::read_dir(&from).unwrap().flatten() {
                if file.path().is_file() {
                    std::fs::copy(file.path(), roms.join(file.file_name())).unwrap();
                }
            }
            if window {
                look_for_module(&mut cpu, &sound);
            } else {
                play_a_note(&mut cpu);
                assert!(take_notices(&mut cpu, &sound).is_empty());
            }
            assert_eq!(cpu.bus.mpu.synth_name(), "mt32");
            // Nor in the next program, which the module plays for.
            cpu.bus.mpu.reset();
            play_a_note(&mut cpu);
            assert!(take_notices(&mut cpu, &sound).is_empty());
        }
    }

    /// The patches on a C: mounted after the configuration was put in
    /// place, as a game's profile mounts its own, play once a program
    /// plays a note.
    #[test]
    fn patches_on_a_drive_mounted_later_play() {
        let root = crate::test_dir::path("sound-later");
        let game = root.join("game");
        std::fs::create_dir_all(game.join("ULTRASND/MIDI")).unwrap();
        std::fs::create_dir_all(root.join("c")).unwrap();
        let ini = "[Melodic Bank 0]\r\n0=mine\r\n";
        std::fs::write(game.join("ULTRASND/ULTRASND.INI"), ini).unwrap();
        std::fs::write(game.join("ULTRASND/MIDI/MINE.PAT"), b"a patch").unwrap();
        let mut cpu = Cpu::new(root.join("c"));
        let mut sound = SoundConfig::default();
        sound.gus.drive = None;
        apply_config(&mut cpu, &sound, None);
        assert_eq!(cpu.bus.mpu.synth_name(), "none");
        let opts = crate::disk::MountOptions::default();
        cpu.bus.mount_drive(2, &game, opts, true).unwrap();
        for byte in [0x90, 0x3C, 0x40] {
            cpu.bus.mpu.write_data(byte);
        }
        assert!(take_notices(&mut cpu, &sound).is_empty());
        assert_eq!(cpu.bus.mpu.synth_name(), "gus");
    }
}
