//! Save state files, as the slots keep them: `RDOSSTAT`, the format, a
//! header saying what was saved, when, and of which machine (JSON), a
//! small picture of the screen (PNG), and the machine's state (see
//! machine.rs), deflated.
//!
//! The desktop keeps a game's slots in `states/<game>` beside the
//! configuration file, and those of the machine without a game in
//! `states/dos`; the web page keeps the same bytes in its browser storage.

use crate::config::Settings;
use crate::cpu::Cpu;
use crate::video::Frame;
use flate2::Compression;
use flate2::read::DeflateDecoder;
use flate2::write::DeflateEncoder;
use serde::{Deserialize, Serialize};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

pub const MAGIC: &[u8; 8] = b"RDOSSTAT";
/// The version of the file's layout (not of the machine's state, whose
/// sections have their own).
pub const FORMAT: u16 = 1;
/// The slots a game has.
pub const SLOTS: u8 = 9;
/// The size of the picture of the screen.
pub const THUMBNAIL: (u32, u32) = (160, 100);

/// What a saved state is of.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Header {
    /// The rust-dos that saved it.
    pub version: String,
    /// When, in local time: `YYYY-MM-DD HH:MM:SS`.
    pub saved: String,
    /// The game that was launched from its profile, if one was: its id
    /// and name.
    pub game: Option<String>,
    pub game_name: Option<String>,
    /// The program that ran, as DOS started it (`KEEN4E.EXE`); empty at
    /// the prompt.
    pub program: String,
    /// The machine's hardware settings, as configuration text (see
    /// `machine_text`).
    pub machine: String,
    /// Its memory in MB, which the machine loading it must have.
    pub memsize: usize,
    /// Its emulated time.
    pub emulated_ns: u64,
    /// The media of its mounted drives (see media.rs); none in a state
    /// saved before they were recorded.
    #[serde(default)]
    pub media: Option<Vec<super::media::Medium>>,
    /// Saved in deterministic mode: the date and time its clock started
    /// at (`YYYY-MM-DD HH:MM:SS`). The machine's clock is that plus
    /// emulated time, so a machine with another start, or not in the
    /// mode, reads another time from the state.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub deterministic: Option<String>,
}

/// A slot file: the header, the picture and the state.
pub fn encode(header: &Header, thumbnail: &[u8], state: &[u8]) -> Vec<u8> {
    let json = serde_json::to_vec(header).expect("the header is JSON");
    let mut out = Vec::with_capacity(state.len() / 4);
    out.extend_from_slice(MAGIC);
    out.extend_from_slice(&FORMAT.to_le_bytes());
    for part in [&json[..], thumbnail] {
        out.extend_from_slice(&(part.len() as u32).to_le_bytes());
        out.extend_from_slice(part);
    }
    let mut deflate = DeflateEncoder::new(out, Compression::fast());
    deflate.write_all(state).expect("writing to memory");
    deflate.finish().expect("writing to memory")
}

/// The header and the picture of a slot file, and where its state starts.
pub fn read_header(data: &[u8]) -> Result<(Header, &[u8], usize), String> {
    let bad = || "not a rust-dos save state".to_string();
    if data.get(..8) != Some(&MAGIC[..]) {
        return Err(bad());
    }
    let format = u16::from_le_bytes(data.get(8..10).ok_or_else(bad)?.try_into().unwrap());
    if format != FORMAT {
        return Err(format!("a save state of a newer rust-dos (format {})", format));
    }
    let mut at = 10;
    let mut part = || -> Result<&[u8], String> {
        let len = u32::from_le_bytes(data.get(at..at + 4).ok_or_else(bad)?.try_into().unwrap()) as usize;
        let bytes = data.get(at + 4..at + 4 + len).ok_or_else(bad)?;
        at += 4 + len;
        Ok(bytes)
    };
    let json = part()?;
    let thumbnail = part()?;
    let header = serde_json::from_slice(json).map_err(|e| format!("a damaged save state: {}", e))?;
    Ok((header, thumbnail, at))
}

/// The header and the machine's state of a slot file.
pub fn decode(data: &[u8]) -> Result<(Header, Vec<u8>), String> {
    let (header, _, at) = read_header(data)?;
    let mut state = Vec::with_capacity(header.memsize << 20);
    DeflateDecoder::new(&data[at..]).read_to_end(&mut state).map_err(|e| format!("a damaged save state: {}", e))?;
    Ok((header, state))
}

/// The settings of the hardware a state is of, as configuration text:
/// the processor, the memory, the sound, the display adapter, the modes
/// and the memory of its VESA BIOS, its monitor and the identity a
/// ToadForce reports, the network card, the built-in Windows, and the
/// speed. What differs from the defaults is written, and whether there is
/// a network card or the built-in Windows, the extra VESA modes, a
/// ToadForce's identity and the processor always: the model the machine
/// has, set or derived (`Settings::cpu_model`), as the default depends on
/// the display adapter and on the rust-dos that saved the state. Another
/// adapter reports no ToadForce identity, so its state has none.
pub fn machine_text(settings: &Settings) -> String {
    use crate::win32::identity::ToadForceIdentity;
    let mut hardware =
        Settings { cpu: Some(settings.cpu_model()), ..with_machine(&Settings::default(), settings) };
    let mut baseline = Settings::default();
    baseline.network.ne2000 = !hardware.network.ne2000;
    baseline.vesa.modes.higher = !hardware.vesa.modes.higher;
    baseline.win32 = match hardware.win32 {
        crate::config::Win32Mode::Off => crate::config::Win32Mode::On,
        _ => crate::config::Win32Mode::Off,
    };
    if hardware.machine.is_toadforce() {
        baseline.toadforce_identity = match hardware.toadforce_identity {
            ToadForceIdentity::Own => ToadForceIdentity::GeForce4Mx,
            _ => ToadForceIdentity::Own,
        };
    } else {
        hardware.toadforce_identity = baseline.toadforce_identity;
    }
    crate::config::values_text(&baseline, &hardware)
}

/// `settings` with the hardware settings `text` (see `machine_text`) has.
/// A state saved before they recorded the network card keeps the card
/// `settings` have, and one saved before they recorded the built-in
/// Windows keeps whether `settings` have it. So does one saved before they
/// recorded the VESA BIOS's modes and memory with those, and a state of an
/// adapter that takes neither. One saved before they always recorded the
/// processor has no `cpu` for the 486, the default then whatever the
/// display adapter. A ToadForce state saved before they recorded its
/// identity is of a ToadForce that reported its own, the only identity
/// then. A state of another adapter keeps the identity `settings` have,
/// which its program never saw.
pub fn machine_settings(text: &str, settings: &Settings) -> Settings {
    let config = crate::config::parse(text, Path::new("."), None);
    let mut from = Settings::from_config(&config);
    if from.cpu.is_none() {
        from.cpu = Some(crate::cpu::CpuModel::I486);
    }
    let recorded = entries(text);
    if !from.machine.is_toadforce() {
        from.toadforce_identity = settings.toadforce_identity;
    } else if !recorded.contains_key("emulator.toadforce_identity") {
        from.toadforce_identity = crate::win32::identity::ToadForceIdentity::Own;
    }
    if !recorded.contains_key("network.ne2000") {
        let network = &settings.network;
        (from.network.ne2000, from.network.nic_base, from.network.nic_irq) =
            (network.ne2000, network.nic_base, network.nic_irq);
    }
    if !recorded.contains_key("emulator.builtin_windows") {
        from.win32 = settings.win32;
    }
    let vesa = recorded.contains_key("emulator.extra_vesa_modes");
    if !vesa || !from.machine.takes_vesa_modes() {
        from.vesa = settings.vesa.clone();
    }
    with_machine(settings, &from)
}

/// How the hardware settings `text` (see `machine_text`) differ from the
/// hardware of `settings`, a sentence each naming the setting: empty if
/// they are the same. The memory isn't among them: a `memsize` that isn't
/// set gives a size that depends on the CPU, the display adapter and the
/// rust-dos that saved the state, so `memory_difference` compares the
/// sizes themselves. What a state saved before they recorded it leaves to
/// the machine (`machine_settings`: the network card, the built-in
/// Windows, the VESA BIOS's modes) is no difference, as a plain load keeps
/// the machine's.
pub fn machine_differences(text: &str, settings: &Settings) -> Vec<String> {
    // Both as this rust-dos writes them, whatever wrote the state's.
    let state = entries(&machine_text(&machine_settings(text, settings)));
    let now = entries(&machine_text(settings));
    let mut keys: Vec<&String> =
        state.keys().chain(now.keys()).filter(|k| *k != "emulator.memsize").collect();
    keys.sort_unstable();
    keys.dedup();
    let shown = |v: Option<&String>| v.map_or_else(|| "the default".to_string(), |v| v.clone());
    keys.into_iter()
        .filter(|k| state.get(*k) != now.get(*k))
        .map(|k| format!("{}: the state has {}, this machine has {}", k, shown(state.get(k)), shown(now.get(k))))
        .collect()
}

/// How the memory of a state (`Header::memsize`) differs from the RAM
/// this machine has, both in MB, if it does.
pub fn memory_difference(state_mb: usize, now_mb: usize) -> Option<String> {
    (state_mb != now_mb)
        .then(|| format!("memory: the state has {} MB, this machine has {} MB", state_mb, now_mb))
}

/// How the deterministic mode of a state (its clock's start time, None
/// outside the mode) differs from this machine's, if it does.
pub fn mode_difference(state: Option<&str>, now: Option<&str>) -> Option<String> {
    let shown = |start: Option<&str>| start.map_or_else(|| "no deterministic mode".to_string(), |s| format!("a clock started at {}", s));
    (state != now).then(|| format!("deterministic: the state has {}, this machine has {}", shown(state), shown(now)))
}

/// The `section.key` and value of each setting in configuration text.
fn entries(text: &str) -> std::collections::BTreeMap<String, String> {
    let mut section = String::new();
    let mut out = std::collections::BTreeMap::new();
    for line in text.lines().map(str::trim) {
        if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            section = name.trim().to_ascii_lowercase();
        } else if let Some((key, value)) = line.split_once('=')
            && !line.starts_with(['#', ';'])
        {
            // A state saved before a setting was renamed names it by its
            // old name (`config::OLD_NAMES`).
            let key = key.trim().to_ascii_lowercase();
            let key = crate::config::renamed(&section, &key);
            out.insert(format!("{section}.{key}"), value.trim().to_string());
        }
    }
    out
}

/// The settings a machine has once the state of `header` is loaded into
/// one with `settings`: the state's hardware (`machine_settings`) and its
/// memory size, which the state brings whatever `memsize` or its default
/// would give (bus/state.rs). `memsize` stays as `settings` have it, set
/// or not, where that gives the state's size on the state's hardware, so
/// a load doesn't set a `memsize` nobody chose; otherwise it is the
/// state's size. `cpu` stays unset the same way where the state's model is
/// the default for the state's display adapter (`default_cpu`).
///
/// A state doesn't put the network card in, which would give its programs
/// the host's network: one that has it needs the player's `ne2000`.
pub fn loaded_settings(header: &Header, settings: &Settings) -> Result<Settings, String> {
    let mut hardware = machine_settings(&header.machine, settings);
    if hardware.network.ne2000 && !settings.network.ne2000 {
        return Err("the state has a network card, and this machine's is off: turn on ne2000 \
                    under [network] (the settings window's Network page) and load it again"
            .to_string());
    }
    if settings.cpu.is_none() && hardware.cpu == Some(crate::config::default_cpu(hardware.machine)) {
        hardware.cpu = None;
    }
    // No more than the state's CPU takes, as the settings window cuts it
    // when the CPU changes.
    hardware.memsize = settings.memsize.map(|mb| mb.min(hardware.cpu_model().max_memsize()));
    if hardware.memory_mb() != header.memsize {
        hardware.memsize = Some(header.memsize);
    }
    Ok(hardware)
}

/// `base` with the hardware settings of `from`.
fn with_machine(base: &Settings, from: &Settings) -> Settings {
    Settings {
        machine: from.machine,
        voodoo: crate::voodoo::VoodooSettings { enabled: from.voodoo.enabled, board: from.voodoo.board, ..base.voodoo },
        powervr: from.powervr,
        reelmagic: from.reelmagic,
        monochrome: from.monochrome,
        // What the built-in Windows reported to the state's program, which
        // the bus doesn't save (`Bus::toadforce_identity`).
        toadforce_identity: from.toadforce_identity,
        // The state brings the modes and the memory themselves
        // (`Vbe::save_modes`).
        vesa: from.vesa.clone(),
        // Whether the state's Windows programs run on the built-in Windows,
        // with its system files on C: (`win32::dll_files`).
        win32: from.win32,
        cycles: from.cycles,
        cpu: from.cpu,
        memsize: from.memsize,
        ems: from.ems,
        umb: from.umb,
        dos_high: from.dos_high,
        sound: from.sound.clone(),
        network: crate::net::NetSettings {
            ne2000: from.network.ne2000,
            nic_base: from.network.nic_base,
            nic_irq: from.network.nic_irq,
            ..base.network.clone()
        },
        ..base.clone()
    }
}

/// A small picture of `frame`, as PNG.
pub fn thumbnail(frame: &Frame) -> Vec<u8> {
    let (w, h) = THUMBNAIL;
    let mut small = Frame::new(w, h);
    if frame.width > 0 && frame.height > 0 {
        // Each pixel the average of the frame's pixels it covers.
        for y in 0..h {
            let (y0, y1) = (y * frame.height / h, ((y + 1) * frame.height / h).max(y * frame.height / h + 1));
            for x in 0..w {
                let (x0, x1) = (x * frame.width / w, ((x + 1) * frame.width / w).max(x * frame.width / w + 1));
                let mut sum = [0u32; 3];
                for sy in y0..y1 {
                    for sx in x0..x1 {
                        let i = ((sy * frame.width + sx) * 4) as usize;
                        for (total, &value) in sum.iter_mut().zip(&frame.rgba[i..i + 3]) {
                            *total += value as u32;
                        }
                    }
                }
                let n = (y1 - y0) * (x1 - x0);
                let o = ((y * w + x) * 4) as usize;
                for (pixel, total) in small.rgba[o..o + 3].iter_mut().zip(sum) {
                    *pixel = (total / n) as u8;
                }
            }
        }
    }
    crate::capture::png::encode(&small).unwrap_or_default()
}

/// The header of a state saved now of `cpu`, with `settings`, while the
/// game `game` (id and name) plays.
pub fn header(cpu: &Cpu, settings: &Settings, game: Option<(&str, &str)>) -> Header {
    Header {
        version: env!("CARGO_PKG_VERSION").to_string(),
        saved: crate::hosttime::now().format("%Y-%m-%d %H:%M:%S").to_string(),
        game: game.map(|(id, _)| id.to_string()),
        game_name: game.map(|(_, name)| name.to_string()),
        program: cpu.program.clone(),
        machine: machine_text(settings),
        memsize: cpu.bus.ram().len() >> 20,
        emulated_ns: cpu.bus.clock.now_ns(),
        media: Some(super::media::of(cpu)),
        // The front end sets it in deterministic mode.
        deterministic: None,
    }
}

/// Why a state of `header` can't be loaded into a machine with `memsize`
/// MB, if it can't, for a front end that can't let the memory change its
/// size: one that gave its address out (libretro's memory map).
pub fn refusal(header: &Header, memsize: usize) -> Option<String> {
    (header.memsize != memsize).then(|| {
        format!("it is of a machine with {} MB of memory, this one has {} MB (memsize)", header.memsize, memsize)
    })
}

/// The folder of the slots of `game`, or of the machine without a game,
/// in `states`.
pub fn slot_dir(states: &Path, game: Option<&str>) -> PathBuf {
    states.join(game.unwrap_or("dos"))
}

/// The file of slot `slot` (1 to `SLOTS`) in `dir`.
pub fn slot_path(dir: &Path, slot: u8) -> PathBuf {
    dir.join(format!("slot{}.state", slot))
}

/// The header and picture of each filled slot in `dir`.
pub fn list(dir: &Path) -> Vec<(u8, Header, Vec<u8>)> {
    (1..=SLOTS)
        .filter_map(|slot| {
            let data = std::fs::read(slot_path(dir, slot)).ok()?;
            let (header, thumbnail, _) = read_header(&data).ok()?;
            Some((slot, header, thumbnail.to_vec()))
        })
        .collect()
}

/// The header of the slot file at `path`, if there is one: read from the
/// start of the file, without its state. A `check_files` save's header
/// lists the files of its folder drives, so it can be long.
pub fn read_file_header(path: &Path) -> Option<Header> {
    let mut file = std::fs::File::open(path).ok()?;
    let mut start = vec![0u8; 14];
    file.read_exact(&mut start).ok()?;
    // Not the rest of a file that isn't a state.
    if start[..8] != MAGIC[..] {
        return None;
    }
    let json = u32::from_le_bytes(start[10..14].try_into().unwrap()) as u64;
    // The JSON, then an empty picture in place of the file's.
    file.take(json).read_to_end(&mut start).ok()?;
    start.extend_from_slice(&0u32.to_le_bytes());
    read_header(&start).ok().map(|(header, _, _)| header)
}

/// `header` as the debug server's replies show it: a folder drive's
/// `files` (see media.rs), which can be thousands, are left out and
/// counted in `files_recorded`, and its overlay's `overlay_files` in
/// `overlay_files_recorded`.
pub fn reply_header(header: &Header) -> serde_json::Value {
    let mut value = serde_json::to_value(header).expect("the header is JSON");
    if let Some(media) = value.get_mut("media").and_then(serde_json::Value::as_array_mut) {
        for medium in media.iter_mut().filter_map(serde_json::Value::as_object_mut) {
            if let Some(files) = medium.remove("files") {
                medium.insert("files_recorded".into(), files.as_array().map_or(0, Vec::len).into());
            }
            if let Some(files) = medium.remove("overlay_files") {
                medium.insert("overlay_files_recorded".into(), files.as_array().map_or(0, Vec::len).into());
            }
        }
    }
    value
}

/// The contents of the save state file at `path`. A missing file is an
/// error that names it.
pub fn read_file(path: &Path) -> Result<Vec<u8>, String> {
    std::fs::read(path).map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => format!("no save state at {}", path.display()),
        _ => format!("{}: {}", path.display(), e),
    })
}

/// Write a slot file, replacing the old one in one step.
pub fn write_file(path: &Path, data: &[u8]) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {}", dir.display(), e))?;
    }
    let partial = path.with_extension("partial");
    std::fs::write(&partial, data).map_err(|e| format!("{}: {}", partial.display(), e))?;
    std::fs::rename(&partial, path).map_err(|e| format!("{}: {}", path.display(), e))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cpu::CpuModel;
    use crate::video::adapter::Adapter;

    #[test]
    fn a_slot_file_reads_back() {
        let header = Header { version: "1".into(), program: "KEEN4E.EXE".into(), memsize: 16, ..Default::default() };
        let state: Vec<u8> = (0..100_000u32).map(|i| (i % 251) as u8).collect();
        let data = encode(&header, b"picture", &state);
        let (read, picture, _) = read_header(&data).unwrap();
        assert_eq!((read, picture), (header.clone(), &b"picture"[..]));
        assert_eq!(decode(&data).unwrap(), (header, state));
        assert!(decode(b"RDOSSTAT\x02\x00").unwrap_err().contains("newer"));
        assert!(decode(b"something else").is_err());
    }

    #[test]
    fn a_missing_state_file_is_named() {
        let path = std::env::temp_dir().join("rust-dos-no-such-dir").join("missing.state");
        let error = read_file(&path).unwrap_err();
        assert_eq!(error, format!("no save state at {}", path.display()));
    }

    #[test]
    fn the_hardware_settings_come_back() {
        let mut settings = Settings { machine: Adapter::Cga, cpu: Some(CpuModel::I386), memsize: Some(8), ems: false, ..Default::default() };
        settings.sound.gus.enabled = false;
        settings.scale = 3;
        settings.reelmagic = true;
        let text = machine_text(&settings);
        let current = Settings { scale: 2, ..Default::default() };
        let loaded = machine_settings(&text, &current);
        assert_eq!((loaded.machine, loaded.cpu, loaded.memsize, loaded.ems), (Adapter::Cga, Some(CpuModel::I386), Some(8), false));
        assert_eq!(loaded.sound, settings.sound);
        assert_eq!(loaded.scale, 2, "the display's settings stay");
        // The ReelMagic card comes and goes with the state.
        assert!(loaded.reelmagic);
        assert!(!machine_settings(&machine_text(&current), &settings).reelmagic);
        // A ToadForce's identity is always written and comes back, and a
        // header from before the setting is of a card that reported its
        // own.
        use crate::win32::identity::ToadForceIdentity;
        for identity in ToadForceIdentity::ALL {
            let toadforce = Settings {
                machine: Adapter::ToadForce,
                toadforce_identity: identity,
                ..Default::default()
            };
            let text = machine_text(&toadforce);
            let line = format!("toadforce_identity={}", identity.name());
            assert!(text.contains(&line), "{text}");
            let other = ToadForceIdentity::ALL
                .into_iter()
                .find(|&i| i != identity)
                .unwrap();
            let current = Settings {
                toadforce_identity: other,
                ..current.clone()
            };
            assert_eq!(
                machine_settings(&text, &current).toadforce_identity,
                identity
            );
        }
        let old = "[emulator]
machine=svga_toadforce
";
        assert_eq!(
            machine_settings(old, &current).toadforce_identity,
            ToadForceIdentity::Own
        );
        // Another adapter's state, old or new, has no identity, and keeps
        // the machine's: its program was told of no ToadForce.
        let own = Settings {
            toadforce_identity: ToadForceIdentity::Own,
            ..settings.clone()
        };
        assert!(!machine_text(&own).contains("toadforce_identity"));
        assert!(!machine_text(&Settings::default()).contains("toadforce_identity"));
        let identity = machine_settings(&text, &current).toadforce_identity;
        assert_eq!(identity, current.toadforce_identity);
        let kept = Settings {
            toadforce_identity: ToadForceIdentity::Own,
            ..current.clone()
        };
        assert_eq!(
            machine_settings(&text, &kept).toadforce_identity,
            ToadForceIdentity::Own
        );
        let s3 = Settings {
            machine: Adapter::S3,
            ..Default::default()
        };
        let old = "[emulator]
machine=svga_s3
";
        assert_eq!(machine_differences(old, &s3), Vec::<String>::new());
    }

    /// A state's memory is its own: the default for its CPU and card,
    /// which may have been another when it was saved, doesn't change it.
    #[test]
    fn a_state_keeps_its_memory_size_whatever_the_default() {
        // Saved with 16 MB on a Pentium III with a ToadForce and no
        // `memsize`, as before the default came from the machine.
        let saved =
            Settings { machine: Adapter::ToadForce, cpu: Some(CpuModel::PentiumIII), ..Default::default() };
        assert_eq!(saved.memory_mb(), 128);
        let header = Header { machine: machine_text(&saved), memsize: 16, ..Default::default() };
        assert!(!header.machine.contains("memsize"), "{}", header.machine);
        let loaded = loaded_settings(&header, &Settings::default()).unwrap();
        // The default CPU for the card, which stays unset.
        assert_eq!((loaded.cpu, loaded.cpu_model()), (None, CpuModel::PentiumIII));
        assert_eq!((loaded.memsize, loaded.memory_mb()), (Some(16), 16));
        // Into a machine with a `memsize` of its own too.
        let set = Settings { memsize: Some(64), ..Default::default() };
        assert_eq!(loaded_settings(&header, &set).unwrap().memory_mb(), 16);

        // A state with the size the settings give keeps them as they are:
        // not set, or set.
        let header = Header { memsize: 128, ..header };
        assert_eq!(loaded_settings(&header, &Settings::default()).unwrap().memsize, None);
        assert_eq!(loaded_settings(&header, &Settings::default()).unwrap().memory_mb(), 128);
        let set = Settings { memsize: Some(128), ..Default::default() };
        assert_eq!(loaded_settings(&header, &set).unwrap().memsize, Some(128));

        // A size set for a bigger CPU is cut to what the state's takes,
        // so saving the settings writes no more than it takes.
        let on_486 = Settings { memsize: Some(128), ..Default::default() };
        let header = Header { machine: machine_text(&on_486), memsize: 128, ..Default::default() };
        let pentium_iii =
            Settings { cpu: Some(CpuModel::PentiumIII), memsize: Some(512), ..Default::default() };
        let loaded = loaded_settings(&header, &pentium_iii).unwrap();
        assert_eq!((loaded.cpu, loaded.memsize), (Some(CpuModel::I486), Some(128)));
    }

    /// A state records the CPU the machine had, set or derived from the
    /// display adapter, and a load leaves `cpu` unset where that is the
    /// default for the state's adapter.
    #[test]
    fn a_state_keeps_its_cpu_whatever_the_default() {
        let derived = Settings { machine: Adapter::ToadForce, ..Default::default() };
        let text = machine_text(&derived);
        assert!(text.contains("cpu=pentium_iii"), "{}", text);
        assert_eq!(machine_differences(&text, &derived), Vec::<String>::new());
        let header = Header { machine: text, memsize: 128, ..Default::default() };
        let loaded = loaded_settings(&header, &Settings::default()).unwrap();
        assert_eq!((loaded.machine, loaded.cpu), (Adapter::ToadForce, None));
        // Into a machine whose `cpu` is set, it is set to the state's.
        let set = Settings { cpu: Some(CpuModel::PentiumII), ..Default::default() };
        assert_eq!(loaded_settings(&header, &set).unwrap().cpu, Some(CpuModel::PentiumIII));
        // A ToadForce state saved before the CPU followed the card had a
        // 486 and no `cpu` line: it loads as a 486, and a strict load into
        // a machine with the derived Pentium III names the difference. It
        // had a ToadForce that reported its own identity, which isn't the
        // default now, and that is a difference too.
        let old = Header {
            machine: "[emulator]\nmachine=svga_toadforce\n".to_string(),
            memsize: 128,
            ..Default::default()
        };
        let loaded = loaded_settings(&old, &Settings::default()).unwrap();
        assert_eq!(loaded.cpu, Some(CpuModel::I486));
        let differences = machine_differences(&old.machine, &derived);
        assert_eq!(differences.len(), 2, "{differences:?}");
        assert!(differences[0].starts_with("emulator.cpu: the state has 486"), "{differences:?}");
        let identity = "emulator.toadforce_identity: the state has toadforce";
        assert!(differences[1].starts_with(identity), "{differences:?}");
    }

    #[test]
    fn the_network_card_comes_back() {
        let mut settings = Settings::default();
        settings.network.ne2000 = true;
        settings.network.nic_irq = 5;
        let mut current = Settings::default();
        current.network.player = "me".into();
        let loaded = machine_settings(&machine_text(&settings), &current);
        assert!(loaded.network.ne2000);
        assert_eq!((loaded.network.nic_irq, loaded.network.player.as_str()), (5, "me"), "the LAN's settings stay");
        // A state without one takes it out.
        let loaded = machine_settings(&machine_text(&Settings::default()), &settings);
        assert!(!loaded.network.ne2000);
        // A state from before the card was recorded keeps this machine's,
        // and a strict load doesn't count it as a difference.
        assert!(machine_settings("[emulator]\nmemsize=8\n", &settings).network.ne2000);
        let old: String = machine_text(&settings)
            .lines()
            .filter(|l| !l.starts_with("ne2000="))
            .map(|l| format!("{l}\n"))
            .collect();
        assert!(machine_settings(&old, &settings).network.ne2000);
        assert_eq!(machine_differences(&old, &settings), Vec::<String>::new());
    }

    /// A state doesn't switch the network card on: the load says which
    /// setting does.
    #[test]
    fn a_state_with_a_network_card_needs_one_here() {
        let mut card = Settings::default();
        card.network.ne2000 = true;
        let header = header(&crate::cpu::Cpu::new(".".into()), &card, None);
        let why = loaded_settings(&header, &Settings::default()).unwrap_err();
        assert!(why.contains("ne2000") && why.contains("[network]"), "{why}");
        assert!(loaded_settings(&header, &card).unwrap().network.ne2000);
    }

    #[test]
    fn the_built_in_windows_comes_back() {
        use crate::config::Win32Mode;
        let on = Settings { win32: Win32Mode::On, ..Default::default() };
        let off = Settings { win32: Win32Mode::Off, ..Default::default() };
        let auto = Settings::default();
        // Recorded every way, so a state brings it into a machine with
        // another.
        assert!(machine_text(&on).contains("builtin_windows=true"), "{}", machine_text(&on));
        assert!(machine_text(&off).contains("builtin_windows=false"), "{}", machine_text(&off));
        assert!(machine_text(&auto).contains("builtin_windows=auto"), "{}", machine_text(&auto));
        assert_eq!(machine_settings(&machine_text(&on), &off).win32, Win32Mode::On);
        assert_eq!(machine_settings(&machine_text(&off), &on).win32, Win32Mode::Off);
        assert_eq!(machine_settings(&machine_text(&auto), &off).win32, Win32Mode::Auto);
        let header = Header { machine: machine_text(&on), memsize: 16, ..Default::default() };
        assert_eq!(loaded_settings(&header, &off).unwrap().win32, Win32Mode::On);
        // A strict load names it.
        let differences = machine_differences(&machine_text(&on), &off);
        let named = "emulator.builtin_windows: the state has true, this machine has false";
        assert_eq!(differences, [named]);
        // A state saved before 1.11.0 names it `win32`.
        let before_rename = machine_text(&on).replace("builtin_windows=", "win32=");
        assert!(before_rename.contains("win32=true"), "{before_rename}");
        assert_eq!(machine_settings(&before_rename, &off).win32, Win32Mode::On);
        assert_eq!(machine_differences(&before_rename, &on), Vec::<String>::new());
        // A state from before it was recorded keeps this machine's, and
        // isn't a difference either way.
        let old: String = machine_text(&off)
            .lines()
            .filter(|l| !l.starts_with("builtin_windows="))
            .map(|l| format!("{l}\n"))
            .collect();
        assert_eq!(machine_settings(&old, &on).win32, Win32Mode::On);
        assert_eq!(machine_settings(&old, &off).win32, Win32Mode::Off);
        assert_eq!(machine_differences(&old, &on), Vec::<String>::new());
        assert_eq!(machine_differences(&old, &off), Vec::<String>::new());
    }

    #[test]
    fn the_vesa_modes_and_memory_come_back() {
        use crate::video::vesa_setup::VesaSetup;
        let with = |machine: Adapter, modes: &str, memory: Option<u32>| Settings {
            machine,
            vesa: VesaSetup { modes: VesaSetup::parse_modes(modes).unwrap(), memory },
            ..Default::default()
        };
        let auto = Settings::default();
        let none = with(Adapter::Svga, "none", None);
        let large = with(Adapter::Svga, "1920x1080", Some(32));
        // Recorded every way, so a state brings them into a machine with
        // others, and a strict load names the difference.
        for (state, machine) in [(&auto, &large), (&auto, &none), (&none, &auto), (&large, &none)] {
            let text = machine_text(state);
            assert_eq!(machine_settings(&text, machine).vesa, state.vesa, "{text}");
            assert!(!machine_differences(&text, machine).is_empty(), "{text}");
        }
        // A state from before the settings keeps this machine's, and isn't
        // a difference.
        let old: String = machine_text(&auto)
            .lines()
            .filter(|l| !l.starts_with("extra_vesa_modes="))
            .map(|l| format!("{l}\n"))
            .collect();
        for machine in [&auto, &none, &large] {
            assert_eq!(machine_settings(&old, machine).vesa, machine.vesa);
            assert_eq!(machine_differences(&old, machine), Vec::<String>::new());
        }
        // Nor are they on an adapter that takes neither.
        let s3 = machine_text(&with(Adapter::S3, "auto", None));
        let set = with(Adapter::S3, "1920x1080", Some(32));
        assert_eq!(machine_settings(&s3, &set).vesa, set.vesa);
        assert_eq!(machine_differences(&s3, &set), Vec::<String>::new());
    }

    #[test]
    fn hardware_that_differs_is_named() {
        let mut settings = Settings { machine: Adapter::Cga, cpu: Some(CpuModel::I386), ..Default::default() };
        settings.sound.gus.enabled = false;
        let text = machine_text(&settings);
        assert_eq!(machine_differences(&text, &settings), Vec::<String>::new());
        // The display's settings aren't the hardware's.
        assert!(machine_differences(&text, &Settings { scale: 3, ..settings.clone() }).is_empty());

        let differences = machine_differences(&text, &Settings::default());
        assert_eq!(differences.len(), 3, "{:?}", differences);
        assert!(differences.iter().any(|d| d == "emulator.machine: the state has cga, this machine has the default"), "{:?}", differences);
        assert!(differences.iter().any(|d| d.contains("this machine has the default")), "{:?}", differences);

        // `memsize` set or not, only the sizes count: a state with a set
        // 64 MB matches a Pentium II with the default 64.
        let pentium_ii = Settings { cpu: Some(CpuModel::PentiumII), ..Default::default() };
        let set = machine_text(&Settings { memsize: Some(64), ..pentium_ii.clone() });
        assert!(set.contains("memsize=64"), "{}", set);
        assert_eq!(machine_differences(&set, &pentium_ii), Vec::<String>::new());
        assert_eq!(memory_difference(64, 64), None);
        assert_eq!(
            memory_difference(16, 128).as_deref(),
            Some("memory: the state has 16 MB, this machine has 128 MB")
        );
    }

    #[test]
    fn a_header_without_media_reads_as_one_saved_before_they_were_recorded() {
        let header = Header { version: "1.5.0".into(), memsize: 16, ..Default::default() };
        let mut json: serde_json::Value = serde_json::to_value(&header).unwrap();
        json.as_object_mut().unwrap().remove("media");
        let read: Header = serde_json::from_value(json).unwrap();
        assert_eq!(read.media, None);
    }

    #[test]
    fn a_deterministic_start_time_that_differs_is_named() {
        let start = Some("1995-04-11 12:34:56");
        assert_eq!(mode_difference(start, start), None);
        assert_eq!(mode_difference(None, None), None);
        assert_eq!(
            mode_difference(start, None).as_deref(),
            Some("deterministic: the state has a clock started at 1995-04-11 12:34:56, this machine has no deterministic mode")
        );
        assert!(mode_difference(None, start).unwrap().starts_with("deterministic: the state has no deterministic mode"));
        assert!(mode_difference(start, Some("1991-12-31 23:00:00")).is_some());
        // Absent from a state saved outside the mode, and from older ones.
        let header = Header { version: "1.6.0".into(), memsize: 16, ..Default::default() };
        let json = serde_json::to_value(&header).unwrap();
        assert!(json.get("deterministic").is_none(), "{}", json);
        assert_eq!(serde_json::from_value::<Header>(json).unwrap().deterministic, None);
    }

    #[test]
    fn a_thumbnail_is_the_frame_made_small() {
        let mut frame = Frame::new(640, 400);
        frame.rgba[..640 * 200 * 4].fill(0xFF);
        let png = thumbnail(&frame);
        let decoder = png::Decoder::new(std::io::Cursor::new(png));
        let mut reader = decoder.read_info().unwrap();
        let mut pixels = vec![0; reader.output_buffer_size().unwrap()];
        reader.next_frame(&mut pixels).unwrap();
        assert_eq!((reader.info().width, reader.info().height), THUMBNAIL);
        assert_eq!(&pixels[..4], &[255; 4]);
        assert_eq!(&pixels[pixels.len() - 4..], &[0, 0, 0, 255]);
    }
}
