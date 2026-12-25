//! The mixer (mixer*) and the auxiliary audio device (aux*): the volumes
//! and mutes of the sound card's mixer, which scale what the emulated
//! devices play.
//!
//! The one mixer device has one destination, the speakers, with a master
//! volume and mute, and six sources into it, as Windows 95's Sound
//! Blaster 16 driver has them: wave audio, the MIDI synthesizer, CD
//! audio, line in, the microphone and the PC speaker, each with a volume
//! and a mute of its own. A source plays at its volume times the master
//! volume (`gain`), and not at all when it or the master is muted.
//! Nothing plays through line in, the microphone or the PC speaker line.
//!
//! The auxiliary devices are that driver's seven, in its order (`AUX`),
//! each the volume of one line: auxSetVolume(1), the MIDI synthesizer's,
//! sets the mixer's MIDI volume, as it does on the real card.
//!
//! The ANSI functions are there; the Unicode ones fail with
//! MMSYSERR_NOTSUPPORTED, as Windows 95's do.

use super::callback::{self, Callback};
use super::*;
use crate::cpu::Cpu;

/// mixerGetLineInfoA's, mixerGetLineControlsA's and the details' flags.
const MIXER_GETLINEINFOF_DESTINATION: u32 = 0;
const MIXER_GETLINEINFOF_SOURCE: u32 = 1;
const MIXER_GETLINEINFOF_LINEID: u32 = 2;
const MIXER_GETLINEINFOF_COMPONENTTYPE: u32 = 3;
const MIXER_GETLINEINFOF_TARGETTYPE: u32 = 4;
const MIXER_GETLINECONTROLSF_ALL: u32 = 0;
const MIXER_GETLINECONTROLSF_ONEBYID: u32 = 1;
const MIXER_GETLINECONTROLSF_ONEBYTYPE: u32 = 2;
const MIXER_GETCONTROLDETAILSF_VALUE: u32 = 0;
const MIXER_QUERYMASK: u32 = 0xF;

/// The kinds of object mixerOpen and the others take, in the high bits
/// of their flags.
const MIXER_OBJECTF_HANDLE: u32 = 0x8000_0000;
const MIXER_OBJECTF_TYPEMASK: u32 = 0x7000_0000;
const MIXER_OBJECTF_MIXER: u32 = 0x0000_0000;
const MIXER_OBJECTF_WAVEOUT: u32 = 0x1000_0000;
const MIXER_OBJECTF_WAVEIN: u32 = 0x2000_0000;
const MIXER_OBJECTF_MIDIOUT: u32 = 0x3000_0000;
const MIXER_OBJECTF_MIDIIN: u32 = 0x4000_0000;
const MIXER_OBJECTF_AUX: u32 = 0x5000_0000;

/// The errors of the mixer.
const MIXERR_INVALLINE: u32 = 1024;
const MIXERR_INVALCONTROL: u32 = 1025;
const MIXERR_INVALVALUE: u32 = 1026;

/// The window message of a control's change.
const MM_MIXM_LINE_CHANGE: u32 = 0x3D0;
const MM_MIXM_CONTROL_CHANGE: u32 = 0x3D1;

/// MIXERLINE's flags, component types and target types.
const MIXERLINE_LINEF_ACTIVE: u32 = 0x0000_0001;
const MIXERLINE_LINEF_SOURCE: u32 = 0x8000_0000;
const COMPONENTTYPE_DST_SPEAKERS: u32 = 4;
const COMPONENTTYPE_SRC_LINE: u32 = 0x1002;
const COMPONENTTYPE_SRC_MICROPHONE: u32 = 0x1003;
const COMPONENTTYPE_SRC_SYNTHESIZER: u32 = 0x1004;
const COMPONENTTYPE_SRC_COMPACTDISC: u32 = 0x1005;
const COMPONENTTYPE_SRC_PCSPEAKER: u32 = 0x1007;
const COMPONENTTYPE_SRC_WAVEOUT: u32 = 0x1008;
const TARGETTYPE_WAVEOUT: u32 = 1;
const TARGETTYPE_MIDIOUT: u32 = 3;
const TARGETTYPE_AUX: u32 = 5;

/// The controls' types.
const CONTROLTYPE_VOLUME: u32 = 0x5003_0001;
const CONTROLTYPE_MUTE: u32 = 0x2001_0002;
const MIXERCONTROL_CONTROLF_UNIFORM: u32 = 1;

/// The structures' sizes.
const MIXERCAPSA_SIZE: u32 = 48;
const MIXERLINEA_SIZE: u32 = 168;
const MIXERLINECONTROLSA_SIZE: u32 = 24;
const MIXERCONTROLA_SIZE: u32 = 148;
const MIXERCONTROLDETAILS_SIZE: u32 = 24;

/// AUXCAPS's technologies and support flags.
const AUXCAPS_CDAUDIO: u16 = 1;
const AUXCAPS_AUXIN: u16 = 2;
const AUXCAPS_VOLUME: u32 = 1;
const AUXCAPS_LRVOLUME: u32 = 2;

/// The volume steps a volume control has, as a sound card's mixer of
/// the time had.
const VOLUME_STEPS: u32 = 64;

/// The lines, by their ids: the destination and the six sources.
pub const SPEAKERS: usize = 0;
pub const WAVE: usize = 1;
pub const SYNTH: usize = 2;
pub const CD: usize = 3;
const LINE_IN: usize = 4;
const MIC: usize = 5;
const PC_SPEAKER: usize = 6;
const LINES: usize = 7;

/// An auxiliary device: its name, its AUXCAPS technology, whether its
/// volume has a left and a right, and the line whose volume it is.
struct Aux {
    name: &'static str,
    technology: u16,
    stereo: bool,
    line: usize,
}

/// The auxiliary devices, by their ids, as Windows 95's Sound Blaster 16
/// driver numbers them. Its technologies past AUXCAPS_CDAUDIO and
/// AUXCAPS_AUXIN are its own: one bit to a device.
const AUX: [Aux; 7] = [
    Aux {
        name: "Sound Card Aux: Wave",
        technology: 32,
        stereo: true,
        line: WAVE,
    },
    Aux {
        name: "Sound Card Aux: MIDI Synth",
        technology: 64,
        stereo: true,
        line: SYNTH,
    },
    Aux {
        name: "Sound Card Aux: CD",
        technology: AUXCAPS_CDAUDIO,
        stereo: true,
        line: CD,
    },
    Aux {
        name: "Sound Card Aux: Line-In",
        technology: AUXCAPS_AUXIN,
        stereo: true,
        line: LINE_IN,
    },
    Aux {
        name: "Sound Card Aux: Mic",
        technology: 4,
        stereo: false,
        line: MIC,
    },
    Aux {
        name: "Sound Card Aux: Master",
        technology: 8,
        stereo: true,
        line: SPEAKERS,
    },
    Aux {
        name: "Sound Card Aux: PC Speaker",
        technology: 16,
        stereo: false,
        line: PC_SPEAKER,
    },
];

/// The auxiliary device whose volume `line` is.
fn aux_of_line(line: usize) -> Option<u32> {
    AUX.iter().position(|a| a.line == line).map(|i| i as u32)
}

/// A line's volume (0 to 65535 on each side) and mute.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    pub left: u32,
    pub right: u32,
    pub mute: bool,
}

impl Default for Line {
    fn default() -> Line {
        Line {
            left: 0xFFFF,
            right: 0xFFFF,
            mute: false,
        }
    }
}

/// A mixer mixerOpen opened.
#[derive(Clone, Debug, Default)]
pub struct Open {
    pub handle: u32,
    pub pid: u32,
    pub callback: Callback,
}

/// The mixer's state.
#[derive(Clone, Debug, Default)]
pub struct Mixer {
    pub lines: [Line; LINES],
    pub opens: Vec<Open>,
}

impl Mixer {
    /// The scale (left, right) the source `line` plays at. A mono line
    /// plays at its left's volume on both sides (`set_line_volume`).
    pub fn gain(&self, line: usize) -> (f32, f32) {
        let (m, s) = (&self.lines[SPEAKERS], &self.lines[line]);
        if m.mute || s.mute {
            return (0.0, 0.0);
        }
        let right = if channels_of(line) == 1 {
            s.left
        } else {
            s.right
        };
        let scale = |a: u32, b: u32| (a as f32 / 65535.0) * (b as f32 / 65535.0);
        (scale(m.left, s.left), scale(m.right, right))
    }

    pub fn midi_gain(&self) -> (f32, f32) {
        self.gain(SYNTH)
    }

    pub fn cd_gain(&self) -> (f32, f32) {
        self.gain(CD)
    }
}

fn mixer(cpu: &mut Cpu) -> &mut Mixer {
    &mut cpu.bus.win32.winmm.mixer
}

fn find(cpu: &Cpu, handle: u32) -> Option<usize> {
    cpu.bus
        .win32
        .winmm
        .mixer
        .opens
        .iter()
        .position(|o| o.handle == handle && handle != 0)
}

/// Whether `handle` is an open mixer's.
pub fn is_handle(cpu: &Cpu, handle: u32) -> bool {
    find(cpu, handle).is_some()
}

/// The mixer device an object of mixerOpen's or the others' `flags`
/// names: the mixer (0), or the error.
///
/// For a mixer, Windows 98 SE doesn't look at MIXER_OBJECTF_HANDLE: with
/// MIXER_OBJECTF_MIXER and MIXER_OBJECTF_HMIXER alike, the object is a
/// device id if it is below the number of mixers, else an open mixer's
/// handle, and anything else gets MMSYSERR_BADDEVICEID. So a "handle" of
/// 0 names mixer 0, which Hardcore 4x4 opens that way
/// (`tests/win32/data/win98se-mixer-object.txt`).
fn device_of(cpu: &Cpu, object: u32, flags: u32) -> Result<(), u32> {
    let handle = flags & MIXER_OBJECTF_HANDLE != 0;
    match flags & MIXER_OBJECTF_TYPEMASK {
        MIXER_OBJECTF_MIXER if object != 0 && find(cpu, object).is_none() => {
            return Err(MMSYSERR_BADDEVICEID);
        }
        MIXER_OBJECTF_AUX => {
            let Some(aux) = AUX.get(object as usize) else {
                return Err(MMSYSERR_BADDEVICEID);
            };
            // The wave and MIDI lines go with their own devices, so the
            // auxiliary devices of their volumes have no mixer.
            if target_of(aux.line).0 != TARGETTYPE_AUX {
                return Err(MMSYSERR_NODRIVER);
            }
        }
        MIXER_OBJECTF_MIDIOUT if handle => {
            if !super::midi::is_handle(cpu, object) {
                return Err(MMSYSERR_INVALHANDLE);
            }
        }
        MIXER_OBJECTF_MIDIOUT if object != 0 && object != super::midi::MIDI_MAPPER => {
            return Err(MMSYSERR_BADDEVICEID);
        }
        MIXER_OBJECTF_WAVEOUT if handle => {
            if object == 0 {
                return Err(MMSYSERR_INVALHANDLE);
            }
        }
        MIXER_OBJECTF_WAVEOUT if object != 0 && object != u32::MAX => {
            return Err(MMSYSERR_BADDEVICEID);
        }
        // Nothing records: no mixer goes with an input.
        MIXER_OBJECTF_WAVEIN | MIXER_OBJECTF_MIDIIN => {
            return Err(if handle {
                MMSYSERR_INVALHANDLE
            } else {
                MMSYSERR_BADDEVICEID
            });
        }
        MIXER_OBJECTF_MIXER | MIXER_OBJECTF_MIDIOUT | MIXER_OBJECTF_WAVEOUT => {}
        _ => return Err(MMSYSERR_INVALFLAG),
    }
    Ok(())
}

/// mixerGetNumDevs: one.
pub fn mixer_get_num_devs(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(1)
}

/// mixerGetDevCapsA(id, caps, size): MIXERCAPSA, as much as `size` has
/// room for. The id may be a mixer's handle.
pub fn mixer_get_dev_caps(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[id, at, size] = args else {
        unreachable!()
    };
    if id != 0 && find(cpu, id).is_none() {
        return Some(MMSYSERR_BADDEVICEID);
    }
    if at == 0 {
        return Some(MMSYSERR_INVALPARAM);
    }
    let mut caps = Vec::with_capacity(MIXERCAPSA_SIZE as usize);
    caps.extend_from_slice(&MM_MICROSOFT.to_le_bytes());
    caps.extend_from_slice(&MM_MIXER_PID.to_le_bytes());
    caps.extend_from_slice(&0x0400u32.to_le_bytes());
    caps.extend_from_slice(&name_field("Sound Card Mixer", 32));
    caps.extend_from_slice(&0u32.to_le_bytes());
    caps.extend_from_slice(&1u32.to_le_bytes());
    write_struct(cpu, at, size, &caps)
}

/// The product id the mixer has in its caps.
const MM_MIXER_PID: u16 = 0x0064;

/// mixerOpen(handle, id, callback, instance, flags): a window callback
/// gets MM_MIXM_LINE_CHANGE and MM_MIXM_CONTROL_CHANGE; other callbacks
/// Windows doesn't take.
pub fn mixer_open(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[out, id, cb, instance, flags] = args else {
        unreachable!()
    };
    let _ = instance;
    if let Err(e) = device_of(cpu, id, flags & !callback::CALLBACK_TYPEMASK) {
        return Some(e);
    }
    let callback = match flags & callback::CALLBACK_TYPEMASK {
        callback::CALLBACK_NULL => Callback::None,
        callback::CALLBACK_WINDOW => {
            if cb != 0 && !cpu.bus.win32.user.is_window(cb) {
                return Some(MMSYSERR_INVALPARAM);
            }
            Callback::Window { hwnd: cb }
        }
        _ => return Some(MMSYSERR_INVALFLAG),
    };
    if out == 0 {
        return Some(MMSYSERR_INVALPARAM);
    }
    if !cpu.bus.guest_probe(out, 4, true) {
        return None;
    }
    let handle = new_handle(cpu);
    let pid = crate::win32::user32::current_pid(cpu);
    mixer(cpu).opens.push(Open {
        handle,
        pid,
        callback,
    });
    cpu.bus.guest_write_32(out, handle);
    Some(MMSYSERR_NOERROR)
}

/// mixerClose(handle).
pub fn mixer_close(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(i) = find(cpu, args[0]) else {
        return Some(MMSYSERR_INVALHANDLE);
    };
    mixer(cpu).opens.remove(i);
    Some(MMSYSERR_NOERROR)
}

/// mixerGetID(object, id, flags): the mixer of the object, 0.
pub fn mixer_get_id(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[object, at, flags] = args else {
        unreachable!()
    };
    let result = device_of(cpu, object, flags);
    // An auxiliary device without the mixer, or a bad aux id, gets -1
    // for its mixer, as on Windows 95, and so does a bad mixer id or
    // handle on Windows 98 SE (its probe is
    // `tests/win32/data/win98se-mixer-object.txt`).
    let writes_none = matches!(
        flags & MIXER_OBJECTF_TYPEMASK,
        MIXER_OBJECTF_AUX | MIXER_OBJECTF_MIXER
    );
    if result.is_err() && (!writes_none || at == 0) {
        return result.err();
    }
    if at == 0 {
        return Some(MMSYSERR_INVALPARAM);
    }
    if !cpu.bus.guest_probe(at, 4, true) {
        return None;
    }
    cpu.bus
        .guest_write_32(at, if result.is_ok() { 0 } else { u32::MAX });
    Some(result.err().unwrap_or(MMSYSERR_NOERROR))
}

/// What a line is: its component type and names.
fn line_info(line: usize) -> (u32, &'static str, &'static str) {
    match line {
        SPEAKERS => (COMPONENTTYPE_DST_SPEAKERS, "Volume", "Volume Control"),
        WAVE => (COMPONENTTYPE_SRC_WAVEOUT, "Wave", "Wave"),
        SYNTH => (COMPONENTTYPE_SRC_SYNTHESIZER, "MIDI", "MIDI Synthesizer"),
        CD => (COMPONENTTYPE_SRC_COMPACTDISC, "CD Audio", "CD Audio"),
        LINE_IN => (COMPONENTTYPE_SRC_LINE, "Line", "Line-In"),
        MIC => (COMPONENTTYPE_SRC_MICROPHONE, "Mic", "Microphone"),
        _ => (COMPONENTTYPE_SRC_PCSPEAKER, "PC Spk", "PC Speaker"),
    }
}

/// The device a line goes with, as its caps have it: the target type,
/// the device's id, product id and name. The destination and the inputs
/// are auxiliary devices, as the Sound Blaster 16's driver has them, the
/// wave and MIDI lines their own devices.
fn target_of(line: usize) -> (u32, u32, u16, &'static str) {
    match line {
        WAVE => (
            TARGETTYPE_WAVEOUT,
            0,
            super::wave::DEVICE_PID,
            super::wave::DEVICE_NAME,
        ),
        SYNTH => (
            TARGETTYPE_MIDIOUT,
            0,
            MM_MPU401_MIDIOUT,
            super::midi::SYNTH_NAME,
        ),
        _ => {
            let id = aux_of_line(line).unwrap();
            (TARGETTYPE_AUX, id, MM_MIXER_PID, AUX[id as usize].name)
        }
    }
}

/// How many channels a line has: one when its auxiliary device's volume
/// has no left and right, as the microphone's and the PC speaker's.
fn channels_of(line: usize) -> u32 {
    match aux_of_line(line) {
        Some(id) if !AUX[id as usize].stereo => 1,
        _ => 2,
    }
}

/// The MIXERLINEA of the line `line`.
fn line_struct(line: usize) -> Vec<u8> {
    let (component, short, name) = line_info(line);
    let source = line != SPEAKERS;
    let mut s = Vec::with_capacity(MIXERLINEA_SIZE as usize);
    let put = |s: &mut Vec<u8>, v: u32| s.extend_from_slice(&v.to_le_bytes());
    put(&mut s, MIXERLINEA_SIZE);
    put(&mut s, 0);
    put(&mut s, if source { line as u32 - 1 } else { 0 });
    put(&mut s, line_id(line));
    put(
        &mut s,
        if source {
            MIXERLINE_LINEF_SOURCE | MIXERLINE_LINEF_ACTIVE
        } else {
            MIXERLINE_LINEF_ACTIVE
        },
    );
    put(&mut s, 0);
    put(&mut s, component);
    put(&mut s, channels_of(line));
    put(&mut s, if source { 0 } else { LINES as u32 - 1 });
    put(&mut s, 2);
    s.extend_from_slice(&name_field(short, 16));
    s.extend_from_slice(&name_field(name, 64));
    s.extend_from_slice(&target_struct(line));
    s
}

/// The Target of a line's MIXERLINEA: the type, the device's id, its
/// caps' ids and version, and its name.
fn target_struct(line: usize) -> Vec<u8> {
    let (target, device_id, pid, device) = target_of(line);
    let mut s = Vec::with_capacity(TARGET_SIZE);
    s.extend_from_slice(&target.to_le_bytes());
    s.extend_from_slice(&device_id.to_le_bytes());
    s.extend_from_slice(&MM_MICROSOFT.to_le_bytes());
    s.extend_from_slice(&pid.to_le_bytes());
    s.extend_from_slice(&0x0400u32.to_le_bytes());
    s.extend_from_slice(&name_field(device, 32));
    s
}

/// Where a MIXERLINEA's Target is, and its size.
const TARGET_AT: u32 = 120;
const TARGET_SIZE: usize = 48;

/// A line's id: the destination 0xFFFF0000, as Windows numbers it, the
/// sources their index in the low word.
fn line_id(line: usize) -> u32 {
    if line == SPEAKERS {
        0xFFFF_0000
    } else {
        line as u32 - 1
    }
}

fn line_of_id(id: u32) -> Option<usize> {
    match id {
        0xFFFF_0000 => Some(SPEAKERS),
        id if id < LINES as u32 - 1 => Some(id as usize + 1),
        _ => None,
    }
}

/// mixerGetLineInfoA(object, line, flags): the line the query of
/// `flags` asks for, in the MIXERLINEA.
pub fn mixer_get_line_info(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[object, at, flags] = args else {
        unreachable!()
    };
    if flags & !(MIXER_QUERYMASK | MIXER_OBJECTF_HANDLE | MIXER_OBJECTF_TYPEMASK) != 0
        || flags & MIXER_QUERYMASK > MIXER_GETLINEINFOF_TARGETTYPE
    {
        return Some(MMSYSERR_INVALFLAG);
    }
    let device = device_of(cpu, object, flags & !MIXER_QUERYMASK);
    // Windows 98 SE sets dwLineID to -1 when a mixer object names no
    // mixer, so that error waits until the MIXERLINEA is there (cases D3
    // to D5 of `tests/win32/data/win98se-mixer-object.txt`).
    let mixer_object = flags & MIXER_OBJECTF_TYPEMASK == MIXER_OBJECTF_MIXER;
    if let Err(e) = device
        && (!mixer_object || at == 0)
    {
        return Some(e);
    }
    if at == 0 {
        return Some(MMSYSERR_INVALPARAM);
    }
    if !cpu.bus.guest_probe(at, MIXERLINEA_SIZE as usize, true) {
        return None;
    }
    if let Err(e) = device {
        if cpu.bus.guest_read_32(at) >= MIXERLINEA_SIZE {
            cpu.bus.guest_write_32(at + 12, u32::MAX);
        }
        return Some(e);
    }
    if cpu.bus.guest_read_32(at) < MIXERLINEA_SIZE {
        return Some(MMSYSERR_INVALPARAM);
    }
    let read = |cpu: &mut Cpu, off: u32| cpu.bus.guest_read_32(at + off);
    let line = match flags & MIXER_QUERYMASK {
        MIXER_GETLINEINFOF_DESTINATION => (read(cpu, 4) == 0).then_some(SPEAKERS),
        MIXER_GETLINEINFOF_SOURCE => {
            let source = read(cpu, 8) as usize;
            (read(cpu, 4) == 0 && source < LINES - 1).then_some(source + 1)
        }
        MIXER_GETLINEINFOF_LINEID => line_of_id(read(cpu, 12)),
        MIXER_GETLINEINFOF_COMPONENTTYPE => {
            let component = read(cpu, 24);
            (0..LINES).find(|&l| line_info(l).0 == component)
        }
        _ => {
            // The device, as its caps have it: the type, the ids, the
            // version and the name. The device's id isn't asked for.
            let mut asked = vec![0; TARGET_SIZE];
            cpu.bus.guest_read_bytes(at + TARGET_AT, &mut asked);
            asked[4..8].fill(0);
            let name = &mut asked[16..];
            let end = name.iter().position(|&b| b == 0).unwrap_or(name.len());
            name[end..].fill(0);
            (0..LINES).find(|&l| {
                let mut s = target_struct(l);
                s[4..8].fill(0);
                s == asked
            })
        }
    };
    let Some(line) = line else {
        return Some(MIXERR_INVALLINE);
    };
    let s = line_struct(line);
    cpu.bus.guest_write_bytes(at, &s);
    Some(MMSYSERR_NOERROR)
}

/// A control's id: two to a line, the volume then the mute.
fn control_id(line: usize, mute: bool) -> u32 {
    line as u32 * 2 + 1 + mute as u32
}

/// The line and whether it is the mute, of the control `id`.
fn control_of_id(id: u32) -> Option<(usize, bool)> {
    let k = id.checked_sub(1)? as usize;
    (k < LINES * 2).then_some((k / 2, k % 2 == 1))
}

/// The MIXERCONTROLA of a control.
fn control_struct(line: usize, mute: bool) -> Vec<u8> {
    let mut s = Vec::with_capacity(MIXERCONTROLA_SIZE as usize);
    let put = |s: &mut Vec<u8>, v: u32| s.extend_from_slice(&v.to_le_bytes());
    put(&mut s, MIXERCONTROLA_SIZE);
    put(&mut s, control_id(line, mute));
    if mute {
        put(&mut s, CONTROLTYPE_MUTE);
        put(&mut s, MIXERCONTROL_CONTROLF_UNIFORM);
    } else {
        put(&mut s, CONTROLTYPE_VOLUME);
        put(&mut s, 0);
    }
    put(&mut s, 0);
    let (short, name) = if mute {
        ("Mute", "Mute")
    } else {
        ("Volume", "Volume")
    };
    s.extend_from_slice(&name_field(short, 16));
    s.extend_from_slice(&name_field(name, 64));
    // Bounds: the least and most, and four reserved.
    put(&mut s, 0);
    put(&mut s, if mute { 1 } else { 0xFFFF });
    s.extend_from_slice(&[0; 16]);
    // Metrics: the steps, and five reserved.
    put(&mut s, if mute { 0 } else { VOLUME_STEPS });
    s.extend_from_slice(&[0; 20]);
    s
}

/// mixerGetLineControlsA(object, controls, flags): the line's controls,
/// all of them, or the one of an id or type.
pub fn mixer_get_line_controls(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[object, at, flags] = args else {
        unreachable!()
    };
    if flags & !(MIXER_QUERYMASK | MIXER_OBJECTF_HANDLE | MIXER_OBJECTF_TYPEMASK) != 0
        || flags & MIXER_QUERYMASK > MIXER_GETLINECONTROLSF_ONEBYTYPE
    {
        return Some(MMSYSERR_INVALFLAG);
    }
    if let Err(e) = device_of(cpu, object, flags & !MIXER_QUERYMASK) {
        return Some(e);
    }
    if at == 0 {
        return Some(MMSYSERR_INVALPARAM);
    }
    if !cpu
        .bus
        .guest_probe(at, MIXERLINECONTROLSA_SIZE as usize, true)
    {
        return None;
    }
    let w: [u32; 6] = std::array::from_fn(|k| cpu.bus.guest_read_32(at + 4 * k as u32));
    let [cb, line_id, which, count, cbmxctrl, array] = w;
    if cb < MIXERLINECONTROLSA_SIZE || cbmxctrl < MIXERCONTROLA_SIZE || array == 0 {
        return Some(MMSYSERR_INVALPARAM);
    }
    let controls: Vec<(usize, bool)> = match flags & MIXER_QUERYMASK {
        MIXER_GETLINECONTROLSF_ALL => {
            let Some(line) = line_of_id(line_id) else {
                return Some(MIXERR_INVALLINE);
            };
            if count != 2 {
                return Some(MMSYSERR_INVALPARAM);
            }
            vec![(line, false), (line, true)]
        }
        MIXER_GETLINECONTROLSF_ONEBYID => {
            let Some(control) = control_of_id(which) else {
                return Some(MIXERR_INVALCONTROL);
            };
            // The line the control is on goes in dwLineID.
            cpu.bus.guest_write_32(at + 4, self::line_id(control.0));
            vec![control]
        }
        _ => {
            let Some(line) = line_of_id(line_id) else {
                return Some(MIXERR_INVALLINE);
            };
            match which {
                CONTROLTYPE_VOLUME => vec![(line, false)],
                CONTROLTYPE_MUTE => vec![(line, true)],
                _ => return Some(MIXERR_INVALCONTROL),
            }
        }
    };
    if !cpu
        .bus
        .guest_probe(array, (cbmxctrl as usize) * controls.len(), true)
    {
        return None;
    }
    for (k, &(line, mute)) in controls.iter().enumerate() {
        let s = control_struct(line, mute);
        cpu.bus.guest_write_bytes(array + cbmxctrl * k as u32, &s);
    }
    Some(MMSYSERR_NOERROR)
}

/// What a MIXERCONTROLDETAILS asks for: the control (its line and
/// whether it is the mute), the channels, and where the values go, one
/// every `stride` bytes.
struct Details {
    line: usize,
    mute: bool,
    channels: u32,
    stride: u32,
    place: u32,
}

/// The MIXERCONTROLDETAILS at `at`, or the error; None when its page
/// isn't there.
fn details(cpu: &mut Cpu, at: u32) -> Option<Result<Details, u32>> {
    if at == 0 {
        return Some(Err(MMSYSERR_INVALPARAM));
    }
    if !cpu
        .bus
        .guest_probe(at, MIXERCONTROLDETAILS_SIZE as usize, false)
    {
        return None;
    }
    let w: [u32; 6] = std::array::from_fn(|k| cpu.bus.guest_read_32(at + 4 * k as u32));
    let [cb, id, channels, multiple, cb_details, place] = w;
    if cb < MIXERCONTROLDETAILS_SIZE || multiple != 0 || cb_details < 4 || place == 0 {
        return Some(Err(MMSYSERR_INVALPARAM));
    }
    let Some((line, mute)) = control_of_id(id) else {
        return Some(Err(MIXERR_INVALCONTROL));
    };
    if !(channels == 1 || channels == 2 && !mute) {
        return Some(Err(MMSYSERR_INVALPARAM));
    }
    // A mono line's volume has one channel.
    if channels > channels_of(line) {
        return Some(Err(MIXERR_INVALVALUE));
    }
    if !cpu
        .bus
        .guest_probe(place, cb_details as usize * channels as usize, true)
    {
        return None;
    }
    Some(Ok(Details {
        line,
        mute,
        channels,
        stride: cb_details,
        place,
    }))
}

/// mixerGetControlDetailsA(object, details, flags): a control's value,
/// for one channel or each.
pub fn mixer_get_control_details(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[object, at, flags] = args else {
        unreachable!()
    };
    if flags & MIXER_QUERYMASK != MIXER_GETCONTROLDETAILSF_VALUE {
        return Some(MMSYSERR_INVALPARAM);
    }
    if let Err(e) = device_of(cpu, object, flags & !MIXER_QUERYMASK) {
        return Some(e);
    }
    let Details {
        line,
        mute,
        channels,
        stride,
        place,
    } = match details(cpu, at)? {
        Ok(d) => d,
        Err(e) => return Some(e),
    };
    let l = mixer(cpu).lines[line].clone();
    let values = if mute {
        vec![l.mute as u32]
    } else if channels_of(line) == 1 {
        // A mono line's volume is its left's (`set_line_volume`).
        vec![l.left]
    } else if channels == 1 {
        vec![l.left.max(l.right)]
    } else {
        vec![l.left, l.right]
    };
    for (k, v) in values.into_iter().enumerate() {
        cpu.bus.guest_write_32(place + stride * k as u32, v);
    }
    Some(MMSYSERR_NOERROR)
}

/// mixerSetControlDetails(object, details, flags): set a control, and
/// tell the open mixers' windows.
pub fn mixer_set_control_details(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[object, at, flags] = args else {
        unreachable!()
    };
    if flags & MIXER_QUERYMASK != MIXER_GETCONTROLDETAILSF_VALUE {
        return Some(MMSYSERR_INVALPARAM);
    }
    if let Err(e) = device_of(cpu, object, flags & !MIXER_QUERYMASK) {
        return Some(e);
    }
    let Details {
        line,
        mute,
        channels,
        stride,
        place,
    } = match details(cpu, at)? {
        Ok(d) => d,
        Err(e) => return Some(e),
    };
    let first = cpu.bus.guest_read_32(place);
    let second = if channels == 2 {
        cpu.bus.guest_read_32(place + stride)
    } else {
        first
    };
    cpu.bus.audio_catch_up();
    let l = &mut mixer(cpu).lines[line];
    if mute {
        l.mute = first != 0;
    } else {
        l.left = first.min(0xFFFF);
        l.right = second.min(0xFFFF);
    }
    changed(cpu, MM_MIXM_CONTROL_CHANGE, control_id(line, mute));
    Some(MMSYSERR_NOERROR)
}

/// Tell the open mixers' windows of a change.
fn changed(cpu: &mut Cpu, msg: u32, id: u32) {
    let opens: Vec<Open> = mixer(cpu).opens.clone();
    for o in opens {
        callback::notify(cpu, &o.callback, o.handle, msg, 0, id, 0);
    }
}

/// Set a line's volume from an auxiliary device (auxSetVolume): the
/// windows hear of it. A mono line keeps both words, as the Sound Blaster
/// 16's driver does, and plays at the left's.
fn set_line_volume(cpu: &mut Cpu, line: usize, volume: u32) {
    cpu.bus.audio_catch_up();
    let l = &mut mixer(cpu).lines[line];
    l.left = volume & 0xFFFF;
    l.right = volume >> 16;
    changed(cpu, MM_MIXM_CONTROL_CHANGE, control_id(line, false));
    let _ = MM_MIXM_LINE_CHANGE;
}

/// mixerMessage(object, message, p1, p2): no driver messages.
pub fn mixer_message(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if find(cpu, args[0]).is_none() && args[0] != 0 {
        return Some(MMSYSERR_INVALHANDLE);
    }
    Some(MMSYSERR_NOTSUPPORTED)
}

/// auxGetNumDevs: the Sound Blaster 16's seven.
pub fn aux_get_num_devs(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(AUX.len() as u32)
}

/// auxGetDevCapsA(id, caps, size). There is no aux mapper: -1 is a bad
/// id, as on Windows 98 SE.
pub fn aux_get_dev_caps(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[id, at, size] = args else {
        unreachable!()
    };
    if at == 0 {
        return Some(MMSYSERR_INVALPARAM);
    }
    let Some(aux) = AUX.get(super::device_id_to_open(id) as usize) else {
        return Some(MMSYSERR_BADDEVICEID);
    };
    let support = if aux.stereo {
        AUXCAPS_VOLUME | AUXCAPS_LRVOLUME
    } else {
        AUXCAPS_VOLUME
    };
    let mut caps = Vec::with_capacity(48);
    caps.extend_from_slice(&MM_MICROSOFT.to_le_bytes());
    caps.extend_from_slice(&MM_MIXER_PID.to_le_bytes());
    caps.extend_from_slice(&0x0400u32.to_le_bytes());
    caps.extend_from_slice(&name_field(aux.name, 32));
    caps.extend_from_slice(&aux.technology.to_le_bytes());
    caps.extend_from_slice(&0u16.to_le_bytes());
    caps.extend_from_slice(&support.to_le_bytes());
    write_struct(cpu, at, size, &caps)
}

/// auxGetVolume(id, volume): the volume of the device's line.
pub fn aux_get_volume(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[id, at] = args else { unreachable!() };
    if at == 0 {
        return Some(MMSYSERR_INVALPARAM);
    }
    let Some(aux) = AUX.get(super::device_id_to_open(id) as usize) else {
        return Some(MMSYSERR_BADDEVICEID);
    };
    if !cpu.bus.guest_probe(at, 4, true) {
        return None;
    }
    let l = &mixer(cpu).lines[aux.line];
    let volume = l.left | l.right << 16;
    cpu.bus.guest_write_32(at, volume);
    Some(MMSYSERR_NOERROR)
}

/// auxSetVolume(id, volume): the volume of the device's line.
pub fn aux_set_volume(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[id, volume] = args else { unreachable!() };
    let Some(aux) = AUX.get(super::device_id_to_open(id) as usize) else {
        return Some(MMSYSERR_BADDEVICEID);
    };
    set_line_volume(cpu, aux.line, volume);
    Some(MMSYSERR_NOERROR)
}

/// auxOutMessage(id, message, p1, p2).
pub fn aux_out_message(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(super::no_message(cpu, args[0]))
}

/// A process ended: its mixers close.
pub fn process_ended(cpu: &mut Cpu, pid: u32) {
    mixer(cpu).opens.retain(|o| o.pid != pid);
}

crate::state_fields!(Line { left, right, mute });
crate::state_fields!(Open {
    handle,
    pid,
    callback
});
crate::state_fields!(Mixer { lines, opens });

#[cfg(test)]
mod tests {
    use super::*;

    /// Where the tests' structures go in the guest's memory.
    const AT: u32 = 0x2_0000;

    fn machine() -> Box<Cpu> {
        Cpu::new(std::path::PathBuf::from("."))
    }

    /// mixerGetLineInfoA on a MIXERLINEA whose Target is `target`: the
    /// result, and the source the line is (dwSource).
    fn by_target(cpu: &mut Cpu, target: &[u8]) -> (u32, u32) {
        let mut line = vec![0; MIXERLINEA_SIZE as usize];
        line[..4].copy_from_slice(&MIXERLINEA_SIZE.to_le_bytes());
        line[TARGET_AT as usize..][..target.len()].copy_from_slice(target);
        cpu.bus.guest_write_bytes(AT, &line);
        let flags = MIXER_GETLINEINFOF_TARGETTYPE;
        let result = mixer_get_line_info(cpu, &[0, AT, flags]).unwrap();
        (result, cpu.bus.guest_read_32(AT + 8))
    }

    /// Each line is the volume of one auxiliary device, which the
    /// line's Target (`target_of`) and channels (`channels_of`) take.
    #[test]
    fn each_line_has_one_aux_device() {
        for line in 0..LINES {
            let n = AUX.iter().filter(|a| a.line == line).count();
            assert_eq!(n, 1, "line {line}");
        }
        assert_eq!(channels_of(MIC), 1);
        assert_eq!(channels_of(PC_SPEAKER), 1);
        assert_eq!(channels_of(CD), 2);
    }

    /// The target type query matches the whole Target but the device's
    /// id, as the Sound Blaster 16's driver does: the type alone finds
    /// no line.
    #[test]
    fn the_target_type_query_matches_the_whole_target() {
        let mut cpu = machine();
        let mut cd = target_struct(CD);
        cd[4..8].copy_from_slice(&0xDEADu32.to_le_bytes());
        assert_eq!(by_target(&mut cpu, &cd), (MMSYSERR_NOERROR, CD as u32 - 1));
        let wave = target_struct(WAVE);
        let found = by_target(&mut cpu, &wave);
        assert_eq!(found, (MMSYSERR_NOERROR, WAVE as u32 - 1));
        let only_type = TARGETTYPE_AUX.to_le_bytes();
        assert_eq!(by_target(&mut cpu, &only_type).0, MIXERR_INVALLINE);
    }

    /// What a probe got from Windows 98 SE's Sound Blaster 16 mixer
    /// (Creative's driver, 4.25), the source beside it.
    const WIN98SE_SB16: &str = include_str!("../../../tests/win32/data/win98se-sb16-mixer.txt");

    /// The probe's log for a query by component type: the result, and
    /// the fields of the line found, if any.
    fn win98se_component(component: u32) -> (u32, &'static str) {
        let start = format!("component {component:X}: result ");
        let line = WIN98SE_SB16.lines().find(|l| l.starts_with(&start));
        let rest = &line.expect("the log has the component")[start.len()..];
        let (result, fields) = rest.split_once(' ').unwrap_or((rest, ""));
        (result.parse().unwrap(), fields)
    }

    /// The decimal field `name` of a line in the probe's log.
    fn win98se_field(fields: &str, name: &str) -> u32 {
        let mut words = fields.split(' ');
        assert!(words.by_ref().any(|w| w == name), "no {name}");
        words.next().unwrap().parse().unwrap()
    }

    /// The result of mixerGetLineInfoA for `component`, and the
    /// destination, source and component type of the MIXERLINEA after
    /// it. The source is 0 before the call.
    fn by_component(cpu: &mut Cpu, component: u32) -> (u32, [u32; 3]) {
        let mut line = vec![0; MIXERLINEA_SIZE as usize];
        line[..4].copy_from_slice(&MIXERLINEA_SIZE.to_le_bytes());
        line[24..28].copy_from_slice(&component.to_le_bytes());
        cpu.bus.guest_write_bytes(AT, &line);
        let flags = MIXER_GETLINEINFOF_COMPONENTTYPE;
        let result = mixer_get_line_info(cpu, &[0, AT, flags]).unwrap();
        let found = [4, 8, 24].map(|off| cpu.bus.guest_read_32(AT + off));
        (result, found)
    }

    /// Magic and Mayhem asks for the CD, digital and auxiliary sources
    /// by component type (#2753). Windows 98 SE's Sound Blaster 16 mixer
    /// has the CD and neither of the others, and so has this one. The CD
    /// it finds is the same source of the same destination: the third
    /// into the speakers.
    #[test]
    fn the_component_types_magic_and_mayhem_asks_for_get_windows_98_ses_answers() {
        let mut cpu = machine();
        for component in [0x1005, 0x1001, 0x1009] {
            let (windows, fields) = win98se_component(component);
            let (result, found) = by_component(&mut cpu, component);
            assert_eq!(result, windows, "component {component:X}");
            if result == MMSYSERR_NOERROR {
                let dest = win98se_field(fields, "dest");
                let source = win98se_field(fields, "source");
                let want = [dest, source, component];
                assert_eq!(found, want, "component {component:X}");
            }
        }
        assert_eq!(win98se_component(0x1005).0, MMSYSERR_NOERROR);
        assert_eq!(win98se_component(0x1001).0, MIXERR_INVALLINE);
        assert_eq!(win98se_component(0x1009).0, MIXERR_INVALLINE);
    }

    /// The wave and MIDI synthesizer's aux devices have no mixer; the
    /// others have mixer 0. mixerGetID gives -1 for the two and for a
    /// bad id, as Windows 95 does.
    #[test]
    fn the_wave_and_midi_aux_devices_have_no_mixer() {
        let mut cpu = machine();
        for (aux, result, id) in [
            (0, MMSYSERR_NODRIVER, u32::MAX),
            (1, MMSYSERR_NODRIVER, u32::MAX),
            (2, MMSYSERR_NOERROR, 0),
            (6, MMSYSERR_NOERROR, 0),
            (7, MMSYSERR_BADDEVICEID, u32::MAX),
        ] {
            cpu.bus.guest_write_32(AT, 0x1234);
            let got = mixer_get_id(&mut cpu, &[aux, AT, MIXER_OBJECTF_AUX]);
            assert_eq!(got, Some(result), "aux {aux}");
            assert_eq!(cpu.bus.guest_read_32(AT), id, "aux {aux}");
        }
        let open = mixer_open(&mut cpu, &[AT, 1, 0, 0, MIXER_OBJECTF_AUX]);
        assert_eq!(open, Some(MMSYSERR_NODRIVER));
        let open = mixer_open(&mut cpu, &[AT, 7, 0, 0, MIXER_OBJECTF_AUX]);
        assert_eq!(open, Some(MMSYSERR_BADDEVICEID));
    }

    /// The microphone is mono: one channel in its MIXERLINEA, no
    /// AUXCAPS_LRVOLUME, a two-channel read of its volume refused, and
    /// it plays at the left word of what auxSetVolume gave it.
    #[test]
    fn the_microphone_is_mono() {
        let mut cpu = machine();
        let mut line = vec![0; MIXERLINEA_SIZE as usize];
        line[..4].copy_from_slice(&MIXERLINEA_SIZE.to_le_bytes());
        line[8..12].copy_from_slice(&(MIC as u32 - 1).to_le_bytes());
        cpu.bus.guest_write_bytes(AT, &line);
        let flags = MIXER_GETLINEINFOF_SOURCE;
        assert_eq!(mixer_get_line_info(&mut cpu, &[0, AT, flags]), Some(0));
        assert_eq!(cpu.bus.guest_read_32(AT + 28), 1);

        assert_eq!(aux_get_dev_caps(&mut cpu, &[4, AT, 48]), Some(0));
        assert_eq!(cpu.bus.guest_read_32(AT + 44), AUXCAPS_VOLUME);

        let place = AT + 0x100;
        let id = control_id(MIC, false);
        for (k, v) in [24, id, 2, 0, 4, place].into_iter().enumerate() {
            cpu.bus.guest_write_32(AT + 4 * k as u32, v);
        }
        let got = mixer_get_control_details(&mut cpu, &[0, AT, 0]);
        assert_eq!(got, Some(MIXERR_INVALVALUE));

        assert_eq!(aux_set_volume(&mut cpu, &[4, 0x4000_2000]), Some(0));
        assert_eq!(aux_get_volume(&mut cpu, &[4, AT]), Some(0));
        assert_eq!(cpu.bus.guest_read_32(AT), 0x4000_2000);
        let left = 0x2000 as f32 / 65535.0;
        assert_eq!(mixer(&mut cpu).gain(MIC), (left, left));
    }

    /// What a probe got from Windows 98 SE's mixer functions for ids,
    /// handles and object types that don't match, the source beside it.
    const WIN98SE_OBJECT: &str = include_str!("../../../tests/win32/data/win98se-mixer-object.txt");

    /// What the probe's log has from the result on, for the case named
    /// `case`.
    fn win98se_from_result(case: &str) -> &'static str {
        let start = format!("{case}: ");
        let line = WIN98SE_OBJECT.lines().find(|l| l.starts_with(&start));
        let line = line.unwrap_or_else(|| panic!("the log has {case}"));
        line.split_once("result ").expect("a result").1
    }

    /// The result the probe's log has for the case named `case`.
    fn win98se_result(case: &str) -> u32 {
        let rest = win98se_from_result(case);
        rest.split(' ').next().unwrap().parse().unwrap()
    }

    /// The hexadecimal field `name` that follows the result of `case`.
    fn win98se_hex(case: &str, name: &str) -> u32 {
        let rest = win98se_from_result(case);
        let (_, value) = rest.split_once(&format!(" {name} ")).expect(name);
        u32::from_str_radix(value.split(' ').next().unwrap(), 16).unwrap()
    }

    /// mixerGetLineInfoA for the CD audio source by component type, on
    /// `object` with the object type in `flags`.
    fn cd_line(cpu: &mut Cpu, object: u32, flags: u32) -> u32 {
        let mut line = vec![0; MIXERLINEA_SIZE as usize];
        line[..4].copy_from_slice(&MIXERLINEA_SIZE.to_le_bytes());
        line[24..28].copy_from_slice(&0x1005u32.to_le_bytes());
        cpu.bus.guest_write_bytes(AT, &line);
        let flags = flags | MIXER_GETLINEINFOF_COMPONENTTYPE;
        mixer_get_line_info(cpu, &[object, AT, flags]).unwrap()
    }

    /// mixerGetLineControlsA for the CD's volume by type.
    fn cd_volume(cpu: &mut Cpu, object: u32, flags: u32) -> u32 {
        let words = [
            MIXERLINECONTROLSA_SIZE,
            line_id(CD),
            0x5003_0001,
            1,
            MIXERCONTROLA_SIZE,
            AT + 0x100,
        ];
        for (k, v) in words.into_iter().enumerate() {
            cpu.bus.guest_write_32(AT + 4 * k as u32, v);
        }
        let flags = flags | MIXER_GETLINECONTROLSF_ONEBYTYPE;
        mixer_get_line_controls(cpu, &[object, AT, flags]).unwrap()
    }

    /// A MIXERCONTROLDETAILS for one channel of the CD's volume.
    fn cd_details(cpu: &mut Cpu) {
        let id = control_id(CD, false);
        for (k, v) in [24, id, 1, 0, 4, AT + 0x100].into_iter().enumerate() {
            cpu.bus.guest_write_32(AT + 4 * k as u32, v);
        }
    }

    /// mixerOpen's result, and the handle it wrote, or 0xDEADBEEF, the
    /// mark that was there, if it wrote none.
    fn open(cpu: &mut Cpu, id: u32, flags: u32) -> (u32, u32) {
        cpu.bus.guest_write_32(AT, 0xDEAD_BEEF);
        let result = mixer_open(cpu, &[AT, id, 0, 0, flags]).unwrap();
        (result, cpu.bus.guest_read_32(AT))
    }

    /// Hardcore 4x4 opens the mixer with MIXER_OBJECTF_HMIXER and 0 for
    /// the handle (#2808). Windows 98 SE takes a mixer's id or handle
    /// alike under either object type, and answers with
    /// MMSYSERR_BADDEVICEID for one that is neither, so the game gets
    /// its mixer and the CD's volume. mixerGetLineInfoA leaves -1 in
    /// dwLineID for one that is neither. The other object types keep the
    /// handle check.
    #[test]
    fn a_mixer_object_is_an_id_or_a_handle_whatever_its_flags_say() {
        let mut cpu = machine();
        let hmixer = MIXER_OBJECTF_MIXER | MIXER_OBJECTF_HANDLE;
        let (result, game) = open(&mut cpu, 0, hmixer);
        assert_eq!(result, win98se_result("open A"));
        assert_eq!(result, MMSYSERR_NOERROR);
        let flags = MIXER_OBJECTF_MIXER;
        assert_eq!(cd_line(&mut cpu, game, flags), win98se_result("lineinfo A"));
        assert_eq!(cd_volume(&mut cpu, game, flags), win98se_result("controls A"));
        cd_details(&mut cpu);
        let got = mixer_get_control_details(&mut cpu, &[game, AT, hmixer]);
        assert_eq!(got, Some(win98se_result("get A")));
        let set = mixer_set_control_details(&mut cpu, &[game, AT, hmixer]);
        assert_eq!(set, Some(win98se_result("set A")));

        for (case, id, flags) in [
            ("open C1 id 1 mixer", 1, MIXER_OBJECTF_MIXER),
            ("open C2 id 1 hmixer", 1, hmixer),
            ("open C3 bogus hmixer", 0x1234, hmixer),
            ("open C4 bogus mixer", 0x1234, MIXER_OBJECTF_MIXER),
            ("open C5 -1 hmixer", u32::MAX, hmixer),
            ("open C6 open handle as hmixer", game, hmixer),
            ("open C7 open handle as mixer id", game, MIXER_OBJECTF_MIXER),
            ("open C8 id 0 waveout", 0, MIXER_OBJECTF_WAVEOUT),
            ("open C9 handle 0 hwaveout", 0, 0x9000_0000),
            ("open C10 handle 0 hmidiout", 0, 0xB000_0000),
            ("open C11 id 0 aux", 0, MIXER_OBJECTF_AUX),
        ] {
            let (result, handle) = open(&mut cpu, id, flags);
            assert_eq!(result, win98se_result(case), "{case}");
            if result != MMSYSERR_NOERROR {
                assert_eq!(handle, 0xDEAD_BEEF, "{case}");
            }
        }

        for (case, object, flags) in [
            ("lineinfo D1 handle 0 hmixer", 0, hmixer),
            ("lineinfo D2 id 0 mixer", 0, MIXER_OBJECTF_MIXER),
            ("lineinfo D3 bogus hmixer", 0x1234, hmixer),
            ("lineinfo D4 bogus mixer", 0x1234, MIXER_OBJECTF_MIXER),
            ("lineinfo D5 id 1 mixer", 1, MIXER_OBJECTF_MIXER),
            ("lineinfo D6 handle hmixer", game, hmixer),
        ] {
            let result = cd_line(&mut cpu, object, flags);
            assert_eq!(result, win98se_result(case), "{case}");
            // The ids of the lines found are the driver's, not this
            // mixer's, but a failure leaves -1 in dwLineID.
            if result != MMSYSERR_NOERROR {
                let id = cpu.bus.guest_read_32(AT + 12);
                assert_eq!(id, win98se_hex(case, "id"), "{case}");
            }
        }
        let got = cd_volume(&mut cpu, 0, hmixer);
        assert_eq!(got, win98se_result("controls D7 handle 0 hmixer"));
        let got = cd_volume(&mut cpu, game, hmixer);
        assert_eq!(got, win98se_result("controls D8 handle hmixer"));
        cd_details(&mut cpu);
        for (case, object, flags) in [
            ("get D9 handle 0 hmixer", 0, hmixer),
            ("get D10 id 0 mixer", 0, MIXER_OBJECTF_MIXER),
            ("get D11 handle as mixer id", game, MIXER_OBJECTF_MIXER),
        ] {
            let got = mixer_get_control_details(&mut cpu, &[object, AT, flags]);
            assert_eq!(got, Some(win98se_result(case)), "{case}");
        }

        for (name, object, flags) in [
            ("D12 handle hmixer", game, hmixer),
            ("D13 handle as mixer id", game, MIXER_OBJECTF_MIXER),
            ("D14 handle 0 hmixer", 0, hmixer),
            ("D15 id 0 mixer", 0, MIXER_OBJECTF_MIXER),
            ("D16 bogus", 0x1234, hmixer),
        ] {
            let case = format!("getid {name}");
            cpu.bus.guest_write_32(AT + 0x200, 0xDEAD_BEEF);
            let got = mixer_get_id(&mut cpu, &[object, AT + 0x200, flags]);
            assert_eq!(got, Some(win98se_result(&case)), "{case}");
            let id = cpu.bus.guest_read_32(AT + 0x200);
            assert_eq!(id, win98se_hex(&case, "id"), "{case}");
            let case = format!("caps {name}");
            let got = mixer_get_dev_caps(&mut cpu, &[object, AT + 0x300, MIXERCAPSA_SIZE]);
            assert_eq!(got, Some(win98se_result(&case)), "{case}");
        }

        let closed = mixer_close(&mut cpu, &[0]);
        assert_eq!(closed, Some(win98se_result("close 0")));
        let closed = mixer_close(&mut cpu, &[0x1234]);
        assert_eq!(closed, Some(win98se_result("close bogus")));
        assert_eq!(mixer_close(&mut cpu, &[game]), Some(win98se_result("close A")));
        let closed = mixer_close(&mut cpu, &[game]);
        assert_eq!(closed, Some(win98se_result("close B again")));
    }
}
