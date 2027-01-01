//! MCI, the Media Control Interface: mciSendCommandA, mciSendStringA's
//! command strings (string.rs), and the devices they open: CD audio on
//! the emulated CD drive (cdaudio.rs) and the MIDI sequencer, which
//! plays Standard MIDI Files on the MPU-401 (sequencer.rs).
//!
//! A device is opened by a process, which gets the lowest device id
//! free. Commands with MCI_NOTIFY post MM_MCINOTIFY to their window when
//! they are done: a play when it ends, which a later command with
//! MCI_NOTIFY supersedes (MCI_NOTIFY_SUPERSEDED) and a stop, seek, new
//! play or close aborts (MCI_NOTIFY_ABORTED). A play with MCI_WAIT has
//! the thread wait until it ends. The ends of plays are found on the
//! process's multimedia thread (`poll`), at their emulated times.
//!
//! Wave audio's device (waveaudio, waveaudio.rs) plays WAV files on the
//! built-in sound device; it is installed when `WAVE_DRIVER` is set.
//! AVIVideo and MPEGVideo (video.rs) play AVI and MPEG-1 files
//! (media.rs) in a window.
//!
//! A DirectShow filter graph (dshow/graph.rs) plays its file through an
//! MPEGVideo device of its own, as ActiveMovie's MCIQTZ device plays
//! through a filter graph on Windows. The program doesn't see that
//! device: its commands, MCI_SYSINFO and "close all" leave it out, and
//! the end of its play goes to the graph.

pub mod avi;
pub mod cdaudio;
mod errors;
mod film;
mod layer3;
pub mod media;
pub mod mpeg;
pub mod sequencer;
pub mod string;
pub mod video;
pub mod waveaudio;

use super::callback;
use super::*;
use crate::cpu::Cpu;
use crate::savestate::Since;
use crate::win32::thread::{self, Wait};
use std::sync::Arc;

/// The commands.
pub const MCI_OPEN: u32 = 0x0803;
pub const MCI_CLOSE: u32 = 0x0804;
pub const MCI_PLAY: u32 = 0x0806;
pub const MCI_SEEK: u32 = 0x0807;
pub const MCI_STOP: u32 = 0x0808;
pub const MCI_PAUSE: u32 = 0x0809;
pub const MCI_INFO: u32 = 0x080A;
pub const MCI_GETDEVCAPS: u32 = 0x080B;
pub const MCI_SPIN: u32 = 0x080C;
pub const MCI_SET: u32 = 0x080D;
pub const MCI_STEP: u32 = 0x080E;
pub const MCI_RECORD: u32 = 0x080F;
pub const MCI_SYSINFO: u32 = 0x0810;
pub const MCI_BREAK: u32 = 0x0811;
pub const MCI_SAVE: u32 = 0x0813;
pub const MCI_STATUS: u32 = 0x0814;
pub const MCI_CUE: u32 = 0x0830;
pub const MCI_LOAD: u32 = 0x0850;
pub const MCI_RESUME: u32 = 0x0855;
pub const MCI_DELETE: u32 = 0x0856;

/// The flags all commands have.
pub const MCI_NOTIFY: u32 = 0x0001;
pub const MCI_WAIT: u32 = 0x0002;
pub const MCI_FROM: u32 = 0x0004;
pub const MCI_TO: u32 = 0x0008;
pub const MCI_TRACK: u32 = 0x0010;
pub const MCI_TEST: u32 = 0x0020;

/// MCI_OPEN's flags.
pub const MCI_OPEN_SHAREABLE: u32 = 0x0100;
pub const MCI_OPEN_ELEMENT: u32 = 0x0200;
pub const MCI_OPEN_ALIAS: u32 = 0x0400;
pub const MCI_OPEN_ELEMENT_ID: u32 = 0x0800;
pub const MCI_OPEN_TYPE_ID: u32 = 0x1000;
pub const MCI_OPEN_TYPE: u32 = 0x2000;

/// MCI_SEEK's.
pub const MCI_SEEK_TO_START: u32 = 0x0100;
pub const MCI_SEEK_TO_END: u32 = 0x0200;

/// MCI_STATUS's, and its items.
pub const MCI_STATUS_ITEM: u32 = 0x0100;
pub const MCI_STATUS_START: u32 = 0x0200;
pub const MCI_STATUS_LENGTH: u32 = 1;
pub const MCI_STATUS_POSITION: u32 = 2;
pub const MCI_STATUS_NUMBER_OF_TRACKS: u32 = 3;
pub const MCI_STATUS_MODE: u32 = 4;
pub const MCI_STATUS_MEDIA_PRESENT: u32 = 5;
pub const MCI_STATUS_TIME_FORMAT: u32 = 6;
pub const MCI_STATUS_READY: u32 = 7;
pub const MCI_STATUS_CURRENT_TRACK: u32 = 8;

/// MCI_INFO's.
pub const MCI_INFO_PRODUCT: u32 = 0x0100;
pub const MCI_INFO_FILE: u32 = 0x0200;
pub const MCI_INFO_MEDIA_UPC: u32 = 0x0400;
pub const MCI_INFO_MEDIA_IDENTITY: u32 = 0x0800;

/// MCI_GETDEVCAPS's, and its items.
pub const MCI_GETDEVCAPS_ITEM: u32 = 0x0100;
pub const MCI_GETDEVCAPS_CAN_RECORD: u32 = 1;
pub const MCI_GETDEVCAPS_HAS_AUDIO: u32 = 2;
pub const MCI_GETDEVCAPS_HAS_VIDEO: u32 = 3;
pub const MCI_GETDEVCAPS_DEVICE_TYPE: u32 = 4;
pub const MCI_GETDEVCAPS_USES_FILES: u32 = 5;
pub const MCI_GETDEVCAPS_COMPOUND_DEVICE: u32 = 6;
pub const MCI_GETDEVCAPS_CAN_EJECT: u32 = 7;
pub const MCI_GETDEVCAPS_CAN_PLAY: u32 = 8;
pub const MCI_GETDEVCAPS_CAN_SAVE: u32 = 9;

/// MCI_SYSINFO's.
pub const MCI_SYSINFO_QUANTITY: u32 = 0x0100;
pub const MCI_SYSINFO_OPEN: u32 = 0x0200;
pub const MCI_SYSINFO_NAME: u32 = 0x0400;
pub const MCI_SYSINFO_INSTALLNAME: u32 = 0x0800;

/// MCI_SET's.
pub const MCI_SET_DOOR_OPEN: u32 = 0x0100;
pub const MCI_SET_DOOR_CLOSED: u32 = 0x0200;
pub const MCI_SET_TIME_FORMAT: u32 = 0x0400;
pub const MCI_SET_AUDIO: u32 = 0x0800;
pub const MCI_SET_VIDEO: u32 = 0x1000;
pub const MCI_SET_ON: u32 = 0x2000;
pub const MCI_SET_OFF: u32 = 0x4000;

/// The time formats.
pub const MCI_FORMAT_MILLISECONDS: u32 = 0;
pub const MCI_FORMAT_MSF: u32 = 2;
pub const MCI_FORMAT_TMSF: u32 = 10;

/// The modes.
pub const MCI_MODE_NOT_READY: u32 = 524;
pub const MCI_MODE_STOP: u32 = 525;
pub const MCI_MODE_PLAY: u32 = 526;
pub const MCI_MODE_PAUSE: u32 = 529;
pub const MCI_MODE_OPEN: u32 = 530;

/// The device types.
pub const MCI_DEVTYPE_CD_AUDIO: u32 = 516;
pub const MCI_DEVTYPE_WAVEFORM_AUDIO: u32 = 522;
pub const MCI_DEVTYPE_SEQUENCER: u32 = 523;

/// The device id of all devices.
pub const MCI_ALL_DEVICE_ID: u32 = 0xFFFF_FFFF;

/// The notifications' message, and its kinds.
const MM_MCINOTIFY: u32 = 0x03B9;
pub const MCI_NOTIFY_SUCCESSFUL: u32 = 1;
pub const MCI_NOTIFY_SUPERSEDED: u32 = 2;
pub const MCI_NOTIFY_ABORTED: u32 = 4;

/// The errors.
pub const MCIERR_INVALID_DEVICE_ID: u32 = 257;
pub const MCIERR_UNRECOGNIZED_KEYWORD: u32 = 259;
pub const MCIERR_UNRECOGNIZED_COMMAND: u32 = 261;
pub const MCIERR_INVALID_DEVICE_NAME: u32 = 263;
pub const MCIERR_OUT_OF_MEMORY: u32 = 264;
pub const MCIERR_DEVICE_OPEN: u32 = 265;
pub const MCIERR_CANNOT_LOAD_DRIVER: u32 = 266;
pub const MCIERR_MISSING_COMMAND_STRING: u32 = 267;
pub const MCIERR_PARAM_OVERFLOW: u32 = 268;
pub const MCIERR_MISSING_STRING_ARGUMENT: u32 = 269;
pub const MCIERR_BAD_INTEGER: u32 = 270;
pub const MCIERR_MISSING_PARAMETER: u32 = 273;
pub const MCIERR_UNSUPPORTED_FUNCTION: u32 = 274;
pub const MCIERR_FILE_NOT_FOUND: u32 = 275;
pub const MCIERR_DEVICE_NOT_READY: u32 = 276;
pub const MCIERR_INTERNAL: u32 = 277;
pub const MCIERR_CANNOT_USE_ALL: u32 = 279;
pub const MCIERR_EXTENSION_NOT_FOUND: u32 = 281;
pub const MCIERR_OUTOFRANGE: u32 = 282;
pub const MCIERR_FLAGS_NOT_COMPATIBLE: u32 = 284;
pub const MCIERR_DUPLICATE_ALIAS: u32 = 289;
pub const MCIERR_BAD_CONSTANT: u32 = 290;
pub const MCIERR_BAD_TIME_FORMAT: u32 = 293;
pub const MCIERR_NO_CLOSING_QUOTE: u32 = 294;
pub const MCIERR_DUPLICATE_FLAGS: u32 = 295;
pub const MCIERR_INVALID_FILE: u32 = 296;
pub const MCIERR_NULL_PARAMETER_BLOCK: u32 = 297;
pub const MCIERR_NEW_REQUIRES_ALIAS: u32 = 299;
pub const MCIERR_NOTIFY_ON_AUTO_OPEN: u32 = 300;
pub const MCIERR_FILENAME_REQUIRED: u32 = 304;
pub const MCIERR_EXTRA_CHARACTERS: u32 = 305;
pub const MCIERR_NO_IDENTITY: u32 = 350;

/// How a command's dwReturn reads as a string (mciSendStringA).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Ret {
    /// Nothing is returned.
    #[default]
    None,
    /// A number.
    Int,
    /// TRUE or FALSE: "true", "false".
    Bool,
    /// One of the MCI constants (a mode, a device type).
    Constant,
    /// A time format.
    TimeFormat,
    /// Bytes as "mm:ss:ff" (MSF) and "tt:mm:ss:ff" (TMSF).
    Colon3,
    Colon4,
    /// `text`.
    Text,
    /// `rect`: a rectangle's left, top, width and height.
    Rect,
}

/// A command's parameters, from its MCI_*_PARMS or its command string,
/// and what it returns.
#[derive(Clone, Debug, Default)]
pub struct Parms {
    pub callback: u32,
    pub from: u32,
    pub to: u32,
    pub item: u32,
    pub track: u32,
    pub number: u32,
    pub dev_type: u32,
    pub time_format: u32,
    pub audio: u32,
    pub tempo: u32,
    pub port: u32,
    /// MCI_DGV_SIGNAL_PARMS's position and application value.
    pub signal_position: u32,
    pub signal_value: u32,
    /// MCI_WAVE_SET_PARMS's format.
    pub format_tag: u32,
    pub channels: u32,
    pub samples_per_sec: u32,
    pub bits_per_sample: u32,
    /// MCI_OPEN's device type (or its number, with MCI_OPEN_TYPE_ID),
    /// element and alias.
    pub open_type: String,
    pub open_type_id: u32,
    pub element: String,
    pub alias: String,
    /// A digitalvideo device's window: MCI_OPEN's style and parent,
    /// MCI_WINDOW's window, how it shows and its caption; the rectangle
    /// of MCI_PUT, MCI_WHERE and MCI_UPDATE, as left, top, width and
    /// height; MCI_UPDATE's DC.
    pub style: u32,
    pub parent: u32,
    pub hwnd: u32,
    pub cmd_show: u32,
    pub window_text: String,
    pub rect: [i32; 4],
    pub hdc: u32,
    /// MCI_SETVIDEO's and MCI_SETAUDIO's value, for their `item`.
    pub value: u32,
    /// Whether a digitalvideo device opens without a window: the device
    /// of a DirectShow graph whose pictures go to the program's own
    /// renderer (dshow/filter.rs), which plays only the sound.
    pub windowless: bool,
    /// The bytes of the element and what they hold, for the device of a
    /// DirectShow graph that plays a stream of the program's
    /// (dshow/render.rs), whose element is only a name.
    pub given: Option<(Arc<Vec<u8>>, Arc<media::Media>)>,
    /// Suppress notifications for an internal child video window.
    pub no_parent_notify: bool,
    /// What it returns: a number, how it reads, or text.
    pub ret: u32,
    pub ret_kind: Ret,
    pub text: String,
    /// An MCI_STATUS answer the device read without changing anything,
    /// which stays the same until an event outside the program's code
    /// changes the device (`send_command`, and `string::send_string` for
    /// a device a command of its own opened, let an idle proof go through
    /// it).
    pub steady: bool,
}

/// A driver of a kind of device: its commands on the open device `i`.
/// Wave audio's (waveaudio) is one, which `open` opens and `close`
/// closes too.
pub type Driver = fn(&mut Cpu, usize, u32, u32, &mut Parms) -> u32;

/// The waveaudio driver (waveaudio.rs); with None, waveaudio isn't
/// installed.
pub static WAVE_DRIVER: Option<Driver> = Some(waveaudio::command);

/// An open device.
#[derive(Clone, Debug, Default)]
pub struct Device {
    pub id: u32,
    pub pid: u32,
    /// Its type (MCI_DEVTYPE_*).
    pub kind: u32,
    /// The name commands find it by: its alias, element or type.
    pub name: String,
    pub element: String,
    /// Whether a command string opened it for itself: it closes when the
    /// command is done, or its play ends.
    pub auto: bool,
    pub time_format: u32,
    /// The window of the notification a play has pending (0 for none
    /// that posts), if it has one.
    pub pending: Option<u32>,
    /// mciSetYieldProc's procedure and data, which nothing calls: no
    /// command waits in a loop.
    pub yield_proc: u32,
    pub yield_data: u32,
    pub cd: cdaudio::Cd,
    pub seq: sequencer::Seq,
    /// The waveaudio driver's own state.
    pub wave: waveaudio::Wav,
    pub video: video::Video,
    /// The DirectShow filter graph that plays through it, by its object
    /// id (dshow/), or 0 for a device of the program's.
    pub graph: u32,
    /// The element's bytes, when the program's I/O procedure read them
    /// (`read_element`): kept, and saved, because reading them again
    /// takes calls into the program.
    pub procedure_data: Since<PROCEDURE_SAVED, Option<Arc<Vec<u8>>>>,
}

/// The W32 version whose states keep the elements the program's I/O
/// procedures read (`Device::procedure_data`, `video::Calls::element`)
/// and the format of a WAV file waveaudio decoded
/// (`waveaudio::Wav::file_format`).
pub const PROCEDURE_SAVED: u16 = 99;

/// A device of an installable 16-bit MCI driver, which a Windows 3.1
/// program opened through MMSYSTEM (win16/mcidrv.rs): its id, taken
/// from those of `Mci::devices`, its process and the name commands find
/// it by, and the driver: the handle its DriverProc is given, its
/// module, DriverProc's 16:16 address and data segment, the id DRV_OPEN
/// returned, the data of mciSetDriverData and the device type the driver
/// gave (MCI_OPEN_DRIVER_PARMS's wType). `params` is the rest of its
/// [mci] line until DRV_OPEN gets it. `open` once MCI_OPEN_DRIVER
/// succeeded: commands go to the driver only then.
#[derive(Clone, Debug, Default)]
pub struct Driver16 {
    pub id: u32,
    pub pid: u32,
    pub name: String,
    pub handle: u32,
    pub module: u32,
    pub proc: u32,
    pub ds: u32,
    pub driver_id: u32,
    pub data: u32,
    pub kind: u32,
    pub params: String,
    pub open: bool,
}

/// The W32 version whose states keep the 16-bit MCI drivers' devices
/// (`Mci::drivers16`).
pub const DRIVERS16_SAVED: u16 = 121;

/// MCI's state.
#[derive(Clone, Debug, Default)]
pub struct Mci {
    pub devices: Vec<Device>,
    /// The calls into USER32 the threads' commands make (video.rs).
    pub calls: Vec<video::Calls>,
    /// The devices of 16-bit installable drivers.
    pub drivers16: Since<DRIVERS16_SAVED, Vec<Driver16>>,
}

fn mci(cpu: &mut Cpu) -> &mut Mci {
    &mut cpu.bus.win32.winmm.mci
}

/// The device `id` of the running process.
pub fn find(cpu: &Cpu, id: u32) -> Option<usize> {
    let pid = crate::win32::user32::current_pid(cpu);
    cpu.bus
        .win32
        .winmm
        .mci
        .devices
        .iter()
        .position(|d| d.id == id && d.pid == pid && d.graph == 0)
}

/// The devices of 16-bit drivers.
pub fn drivers16(cpu: &mut Cpu) -> &mut Vec<Driver16> {
    &mut cpu.bus.win32.winmm.mci.drivers16
}

/// The lowest device id that no device has, of any process: Windows
/// numbers the devices of all programs together.
pub fn free_id(cpu: &Cpu) -> u32 {
    let mci = &cpu.bus.win32.winmm.mci;
    let mut id = 1;
    while mci.devices.iter().any(|d| d.id == id) || mci.drivers16.iter().any(|d| d.id == id) {
        id += 1;
    }
    id
}

/// The device of a 16-bit driver of the running process that `name`
/// names.
pub fn find_driver16_name(cpu: &Cpu, name: &str) -> Option<usize> {
    let pid = crate::win32::user32::current_pid(cpu);
    cpu.bus
        .win32
        .winmm
        .mci
        .drivers16
        .iter()
        .position(|d| d.pid == pid && d.name.eq_ignore_ascii_case(name))
}

/// The device of the running process that `name` names.
pub fn find_name(cpu: &Cpu, name: &str) -> Option<usize> {
    let pid = crate::win32::user32::current_pid(cpu);
    cpu.bus
        .win32
        .winmm
        .mci
        .devices
        .iter()
        .position(|d| d.pid == pid && d.graph == 0 && d.name.eq_ignore_ascii_case(name))
}

pub fn device(cpu: &mut Cpu, i: usize) -> &mut Device {
    &mut cpu.bus.win32.winmm.mci.devices[i]
}

/// The ids of the devices DirectShow's graphs play through: the graph's
/// id with this bit, which leaves the ids of the program's devices as
/// Windows numbers them.
const GRAPH_IDS: u32 = 0x4000_0000;

/// The running process's device `id`, just opened, becomes the one the
/// DirectShow graph `graph` plays through: its place.
pub fn give_to_graph(cpu: &mut Cpu, id: u32, graph: u32) -> Option<usize> {
    let i = find(cpu, id)?;
    let d = device(cpu, i);
    d.graph = graph;
    d.id = GRAPH_IDS | graph;
    Some(i)
}

/// The device the DirectShow graph `graph` plays through.
pub fn graph_device(cpu: &Cpu, graph: u32) -> Option<usize> {
    if graph == 0 {
        return None;
    }
    cpu.bus
        .win32
        .winmm
        .mci
        .devices
        .iter()
        .position(|d| d.graph == graph)
}

/// Whether `id` is all devices: the 32-bit id or Windows 95's 16-bit
/// one.
fn is_all(id: u32) -> bool {
    id == MCI_ALL_DEVICE_ID || id == 0xFFFF
}

/// The installed devices' types, and their names, as SYSTEM.INI's [mci]
/// lists them.
fn installed() -> Vec<(u32, &'static str)> {
    let mut list = vec![
        (MCI_DEVTYPE_CD_AUDIO, "cdaudio"),
        (MCI_DEVTYPE_SEQUENCER, "sequencer"),
    ];
    if WAVE_DRIVER.is_some() {
        list.push((MCI_DEVTYPE_WAVEFORM_AUDIO, "waveaudio"));
    }
    list.push((video::AVI_VIDEO, "AVIVideo"));
    list.push((video::MCI_DEVTYPE_DIGITAL_VIDEO, "MPEGVideo"));
    list
}

/// The type a device type's name, or a file's extension, names.
pub fn type_of_name(name: &str) -> Option<u32> {
    installed()
        .into_iter()
        .find(|(_, n)| n.eq_ignore_ascii_case(name))
        .map(|(t, _)| t)
}

pub fn type_of_file(element: &str) -> Option<u32> {
    let ext = element.rsplit_once('.')?.1.to_ascii_lowercase();
    match ext.as_str() {
        "mid" | "rmi" => Some(MCI_DEVTYPE_SEQUENCER),
        "wav" if WAVE_DRIVER.is_some() => Some(MCI_DEVTYPE_WAVEFORM_AUDIO),
        "cda" => Some(MCI_DEVTYPE_CD_AUDIO),
        // The MPEG-1 files of WIN.INI's [mci extensions], which
        // ActiveMovie gives MPEGVideo.
        "mpg" | "mpeg" | "mpe" | "m1v" | "mpa" | "mp2" => Some(video::MCI_DEVTYPE_DIGITAL_VIDEO),
        "avi" => Some(video::AVI_VIDEO),
        _ => None,
    }
}

/// The device type (MCI_DEVTYPE_*) of a device's kind: AVIVideo's kind
/// has the digitalvideo type below a flag that tells it from MPEGVideo.
pub fn device_type(kind: u32) -> u32 {
    kind & 0xFFFF
}

/// The name of a device type.
pub fn type_name(kind: u32) -> &'static str {
    match kind {
        MCI_DEVTYPE_CD_AUDIO => "cdaudio",
        MCI_DEVTYPE_SEQUENCER => "sequencer",
        MCI_DEVTYPE_WAVEFORM_AUDIO => "waveaudio",
        video::MCI_DEVTYPE_DIGITAL_VIDEO => "MPEGVideo",
        video::AVI_VIDEO => "AVIVideo",
        _ => "other",
    }
}

/// Post MM_MCINOTIFY to `hwnd`, if there is a window, for the device
/// `id`.
fn post(cpu: &mut Cpu, hwnd: u32, status: u32, id: u32) {
    if hwnd != 0 {
        crate::win32::user32::message::post_message(cpu, &[hwnd, MM_MCINOTIFY, status, id]);
    }
}

/// A command with MCI_NOTIFY came: the notification a play has pending
/// is superseded.
fn supersede(cpu: &mut Cpu, i: usize) {
    let d = device(cpu, i);
    if let Some(hwnd) = d.pending.take() {
        let id = d.id;
        post(cpu, hwnd, MCI_NOTIFY_SUPERSEDED, id);
    }
}

/// A command ended the play: its notification is aborted.
pub fn abort(cpu: &mut Cpu, i: usize) {
    let d = device(cpu, i);
    if let Some(hwnd) = d.pending.take() {
        let id = d.id;
        post(cpu, hwnd, MCI_NOTIFY_ABORTED, id);
    }
}

/// The open device `i`'s play ended (`poll`): its notification is
/// successful, and a device a command string opened closes.
fn play_ended(cpu: &mut Cpu, i: usize) {
    let d = device(cpu, i);
    let id = d.id;
    if d.graph != 0 {
        let graph = d.graph;
        crate::win32::dshow::play_ended(cpu, graph);
        return;
    }
    if let Some(hwnd) = d.pending.take() {
        post(cpu, hwnd, MCI_NOTIFY_SUCCESSFUL, id);
    }
    if device(cpu, i).auto {
        close_device(cpu, i);
    }
}

/// When the open device `i`'s play ends, if it plays.
fn busy_until(cpu: &Cpu, i: usize) -> Option<u64> {
    let d = &cpu.bus.win32.winmm.mci.devices[i];
    match d.kind {
        MCI_DEVTYPE_CD_AUDIO => d.cd.end_at,
        MCI_DEVTYPE_SEQUENCER => sequencer::end_at(d),
        MCI_DEVTYPE_WAVEFORM_AUDIO => waveaudio::end_at(d),
        video::MCI_DEVTYPE_DIGITAL_VIDEO | video::AVI_VIDEO => video::end_at(d),
        _ => None,
    }
}

/// A command for the device `i` (not MCI_OPEN): the driver's work, and
/// the notification. What it returns is in `p`; an error, or 0.
pub fn device_command(cpu: &mut Cpu, i: usize, msg: u32, flags: u32, p: &mut Parms) -> u32 {
    if flags & MCI_NOTIFY != 0 {
        supersede(cpu, i);
    }
    if matches!(msg, MCI_PLAY | MCI_STOP | MCI_SEEK | MCI_CLOSE) && flags & MCI_TEST == 0 {
        abort(cpu, i);
    }
    let id = device(cpu, i).id;
    if msg == MCI_CLOSE {
        if flags & MCI_NOTIFY != 0 {
            post(cpu, p.callback, MCI_NOTIFY_SUCCESSFUL, id);
        }
        close_device(cpu, i);
        return 0;
    }
    let kind = device(cpu, i).kind;
    let error = match kind {
        // WINMM keeps the break key itself and never passes MCI_BREAK
        // to the driver (Microsoft's "MCI_BREAK command": "MCI supports
        // this command directly"), so every device takes it, MCIWAVE's
        // and MCIAVI's included.
        _ if msg == MCI_BREAK => 0,
        MCI_DEVTYPE_CD_AUDIO => cdaudio::command(cpu, i, msg, flags, p),
        MCI_DEVTYPE_SEQUENCER => sequencer::command(cpu, i, msg, flags, p),
        video::MCI_DEVTYPE_DIGITAL_VIDEO | video::AVI_VIDEO => {
            video::command(cpu, i, msg, flags, p)
        }
        _ => match WAVE_DRIVER {
            Some(driver) => driver(cpu, i, msg, flags, p),
            None => MCIERR_UNSUPPORTED_FUNCTION,
        },
    };
    if error != 0 {
        return error;
    }
    let playing = msg == MCI_PLAY && busy_until(cpu, i).is_some();
    if flags & MCI_NOTIFY != 0 {
        if playing {
            device(cpu, i).pending = Some(p.callback);
        } else {
            post(cpu, p.callback, MCI_NOTIFY_SUCCESSFUL, id);
        }
    }
    if playing {
        callback::ensure_thread(cpu);
    }
    if playing || msg == video::MCI_SIGNAL {
        super::schedule(cpu);
    }
    0
}

/// After a command: a play with MCI_WAIT has the thread wait until it
/// ends, and the function that sent it returns `result` then. True when
/// the thread waits (the handler returns None). Another command with
/// MCI_WAIT returns once the calls it queued are made.
pub fn wait_for_play(cpu: &mut Cpu, id: u32, msg: u32, flags: u32, result: u32) -> bool {
    if flags & MCI_WAIT == 0 {
        return false;
    }
    if msg != MCI_PLAY {
        // A film's codec has decoded the frame, or closed, before the
        // command returns (fixtures/probe-vfw-installed-codec).
        return callback::let_thread_run(cpu, result);
    }
    let pid = crate::win32::user32::current_pid(cpu);
    let Some(i) = cpu
        .bus
        .win32
        .winmm
        .mci
        .devices
        .iter()
        .position(|d| d.id == id && d.pid == pid)
    else {
        return false;
    };
    let Some(until) = busy_until(cpu, i) else {
        return false;
    };
    cpu.set_eax(result);
    thread::block(
        cpu,
        Wait {
            deadline: Some(until),
            timeout_result: result,
            ..Wait::default()
        },
    );
    true
}

/// Close the device `i`: what it plays stops.
pub fn close_device(cpu: &mut Cpu, i: usize) {
    abort(cpu, i);
    match device(cpu, i).kind {
        MCI_DEVTYPE_CD_AUDIO => cdaudio::close(cpu, i),
        MCI_DEVTYPE_SEQUENCER => sequencer::close(cpu, i),
        video::MCI_DEVTYPE_DIGITAL_VIDEO | video::AVI_VIDEO => {
            video::command(cpu, i, MCI_CLOSE, 0, &mut Parms::default());
        }
        _ => {
            if let Some(driver) = WAVE_DRIVER {
                driver(cpu, i, MCI_CLOSE, 0, &mut Parms::default());
            }
        }
    }
    mci(cpu).devices.remove(i);
    super::schedule(cpu);
}

/// Put what `name` names in a command string into `p`, and give `flags`
/// with it: a device, "device!file", or a file. mciSendCommand takes the
/// first two for its element only as a type (`open`). The answers are
/// Windows 98 SE's (fixtures/probe-mci-empty-element).
pub fn open_by_name(name: &str, flags: u32, p: &mut Parms) -> Result<u32, u32> {
    let mut element = name;
    let mut flags = flags;
    if flags & MCI_OPEN_TYPE == 0 {
        if type_of_name(name).is_some() {
            p.open_type = name.to_string();
            return Ok(flags | MCI_OPEN_TYPE);
        }
        if let Some((device, file)) = device_and_file(name) {
            if file.is_empty() || type_of_name(device).is_none() {
                return Err(MCIERR_INVALID_DEVICE_NAME);
            }
            p.open_type = device.to_string();
            flags |= MCI_OPEN_TYPE;
            element = file;
        } else if !name.contains('.') {
            return Err(MCIERR_INVALID_DEVICE_NAME);
        }
    }
    p.element = element.to_string();
    Ok(flags | MCI_OPEN_ELEMENT)
}

/// The two parts of "device!file", whether MCI has that device or not. A
/// "!" after a part of a path is the file name's own.
pub fn device_and_file(name: &str) -> Option<(&str, &str)> {
    name.split_once('!')
        .filter(|(device, _)| !device.contains([':', '\\', '/']))
}

/// MCI_OPEN: open a device of the running process. `auto` for one a
/// command string opens for itself. Its id is in `p.ret`.
pub fn open(cpu: &mut Cpu, flags: u32, p: &mut Parms, auto: bool) -> u32 {
    if flags & MCI_OPEN_ELEMENT_ID != 0 {
        return MCIERR_UNSUPPORTED_FUNCTION;
    }
    let element = if flags & MCI_OPEN_ELEMENT != 0 {
        p.element.clone()
    } else {
        String::new()
    };
    let kind = if flags & MCI_OPEN_TYPE != 0 {
        if flags & MCI_OPEN_TYPE_ID != 0 {
            let id = p.open_type_id & 0xFFFF;
            match installed().into_iter().find(|&(t, _)| device_type(t) == id) {
                Some((t, _)) => t,
                None => return MCIERR_INVALID_DEVICE_NAME,
            }
        } else {
            match type_of_name(&p.open_type) {
                Some(t) => t,
                None => return MCIERR_INVALID_DEVICE_NAME,
            }
        }
    } else if flags & MCI_OPEN_ELEMENT != 0 {
        // Only a file's extension names its device here
        // (fixtures/probe-mci-empty-element).
        match type_of_file(&element) {
            Some(t) if device_and_file(&element).is_none() => t,
            _ => return MCIERR_EXTENSION_NOT_FOUND,
        }
    } else {
        return MCIERR_MISSING_PARAMETER;
    };
    open_kind(cpu, flags, p, kind, element, auto)
}

/// What Windows 98 SE's device of `kind` answers to an MCI_OPEN whose
/// element is "" (fixtures/probe-mci-empty-element), 0 for one that opens:
/// waveaudio with a new, empty file. cdaudio without a drive has its own
/// error (`cdaudio::open`). JumpStart Typing opens the sequencer like that
/// where a screen has no music, and plays it again at each MM_MCINOTIFY if
/// it opens.
fn empty_element_error(cpu: &Cpu, kind: u32) -> u32 {
    match kind {
        MCI_DEVTYPE_CD_AUDIO if cdaudio::has_drive(cpu) => MCIERR_INVALID_FILE,
        MCI_DEVTYPE_SEQUENCER => MCIERR_FILENAME_REQUIRED,
        video::AVI_VIDEO => MCIERR_UNSUPPORTED_FUNCTION,
        video::MCI_DEVTYPE_DIGITAL_VIDEO => MCIERR_INTERNAL,
        _ => 0,
    }
}

fn open_kind(
    cpu: &mut Cpu,
    flags: u32,
    p: &mut Parms,
    kind: u32,
    element: String,
    auto: bool,
) -> u32 {
    if kind == MCI_DEVTYPE_WAVEFORM_AUDIO && WAVE_DRIVER.is_none() {
        return MCIERR_INVALID_DEVICE_NAME;
    }
    let name = if flags & MCI_OPEN_ALIAS != 0 {
        p.alias.clone()
    } else if flags & MCI_OPEN_ELEMENT != 0 {
        // "" too, which no command string can name.
        element.clone()
    } else {
        type_name(kind).to_string()
    };
    if find_name(cpu, &name).is_some() || find_driver16_name(cpu, &name).is_some() {
        return if flags & MCI_OPEN_ALIAS != 0 {
            MCIERR_DUPLICATE_ALIAS
        } else {
            MCIERR_DEVICE_OPEN
        };
    }
    // A device that refuses its element leaves its ID in the program's
    // wDeviceID, and one whose driver doesn't load leaves none
    // (fixtures/probe-mci-empty-element).
    let id = free_id(cpu);
    p.ret = id;
    if flags & MCI_OPEN_ELEMENT != 0 && element.is_empty() {
        let error = empty_element_error(cpu, kind);
        if error != 0 {
            return error;
        }
    }
    // MCIWAVE, MCISEQ and MCIAVI open their element with mmioOpen, so a
    // procedure of the program's reads it. MPEGVideo is ActiveMovie's
    // MCIQTZ, which renders the file with DirectShow, and DirectShow's
    // file source opens it with CreateFile. The program's procedures
    // never see an MPEGVideo device's file, whether the program opened
    // the device or a DirectShow graph did (dshow/graph.rs).
    let procedure_data = match kind {
        MCI_DEVTYPE_CD_AUDIO => None,
        video::MCI_DEVTYPE_DIGITAL_VIDEO => p.given.as_ref().map(|(data, _)| data.clone()),
        _ => match read_element(cpu, &element) {
            Ok(data) => data,
            Err(e) => return e,
        },
    };
    let pid = crate::win32::user32::current_pid(cpu);
    let time_format = match kind {
        MCI_DEVTYPE_CD_AUDIO => MCI_FORMAT_MSF,
        video::AVI_VIDEO => video::MCI_FORMAT_FRAMES,
        _ => MCI_FORMAT_MILLISECONDS,
    };
    mci(cpu).devices.push(Device {
        id,
        pid,
        kind,
        name,
        element,
        auto,
        time_format,
        procedure_data: Since(procedure_data),
        ..Device::default()
    });
    let i = mci(cpu).devices.len() - 1;
    let error = match kind {
        MCI_DEVTYPE_CD_AUDIO => cdaudio::open(cpu, i),
        MCI_DEVTYPE_SEQUENCER => sequencer::open(cpu, i),
        video::MCI_DEVTYPE_DIGITAL_VIDEO | video::AVI_VIDEO => {
            video::command(cpu, i, MCI_OPEN, flags, p)
        }
        _ => match WAVE_DRIVER {
            Some(driver) => driver(cpu, i, MCI_OPEN, flags, p),
            None => MCIERR_INVALID_DEVICE_NAME,
        },
    };
    if error != 0 {
        mci(cpu).devices.remove(i);
        if error == MCIERR_CANNOT_LOAD_DRIVER {
            p.ret = 0;
        }
        return error;
    }
    if callback::ensure_thread(cpu).is_none() {
        mci(cpu).devices.remove(i);
        p.ret = 0;
        return MCIERR_OUT_OF_MEMORY;
    }
    p.ret_kind = Ret::Int;
    if flags & MCI_NOTIFY != 0 {
        post(cpu, p.callback, MCI_NOTIFY_SUCCESSFUL, id);
    }
    0
}

/// The bytes of the element `element` as mmioOpenA reads them, when a
/// procedure the program installed reads it: a file of an archive
/// ("AUDIO1.M20+T041671A.WAV"), or any file when the program installed
/// one for 'DOS '. Windows' MCI devices open their files with mmioOpen,
/// so they read such files as the program does. None when the file is
/// a plain one, which the device reads itself (`element_bytes`).
///
/// Reading takes calls into WINMM, made as a command's calls into USER32
/// are (video.rs `made_at`): mmioOpenA, which reads the file whole
/// through the procedure, and mmioClose. The command returns NEEDS_CALL
/// until both are made, and runs again each time.
fn read_element(cpu: &mut Cpu, element: &str) -> Result<Option<Arc<Vec<u8>>>, u32> {
    let pid = crate::win32::user32::current_pid(cpu);
    if element.is_empty() || mmio::program_procedure(cpu, pid, element).is_none() {
        return Ok(None);
    }
    let open = address_of(cpu, "mmioOpenA");
    let args = [0, 0, mmio::OPEN_TO_READ];
    let hmmio = video::made_at(cpu, open, &args, &[(0, element)]).ok_or(video::NEEDS_CALL)?;
    if hmmio == 0 {
        return Err(MCIERR_FILE_NOT_FOUND);
    }
    let kept = video::calls(cpu)
        .element
        .as_ref()
        .filter(|(e, _)| e == element)
        .map(|(_, data)| data.clone());
    let data = match kept {
        Some(data) => data,
        None => {
            // mmioOpenA read it whole through the procedure, as it was
            // opened to read (`finish_slurp`): mmio_open picks the
            // procedure as `program_procedure` did above, so the file
            // always has the bytes it read, none if it was empty.
            let data = Arc::new(mmio::contents(cpu, hmmio).unwrap_or_default());
            *video::calls(cpu).element = Some((element.to_string(), data.clone()));
            data
        }
    };
    let close = address_of(cpu, "mmioClose");
    video::made_at(cpu, close, &[hmmio, 0], &[]).ok_or(video::NEEDS_CALL)?;
    Ok(Some(data))
}

/// The bytes of the device `i`'s element: those the program's procedure
/// read when it opened (`read_element`), or the file's, read with `read`
/// (`media::read_file`, `open_file` or `read_again`), which says what of
/// it takes a CD drive's time.
pub fn element_bytes(
    cpu: &mut Cpu,
    i: usize,
    read: fn(&mut Cpu, &str) -> Option<Vec<u8>>,
) -> Result<Arc<Vec<u8>>, u32> {
    let d = device(cpu, i);
    if let Some(data) = d.procedure_data.as_ref() {
        return Ok(data.clone());
    }
    let element = d.element.clone();
    read(cpu, &element)
        .map(Arc::new)
        .ok_or(MCIERR_FILE_NOT_FOUND)
}

/// MCI_SYSINFO_INSTALLNAME: the name the driver of the open device at
/// `index` is installed under, such as "cdaudio" or "waveaudio".
/// Windows 98 SE answers it for an open device whatever dwNumber holds,
/// and with MCIERR_INVALID_DEVICE_NAME for a device that isn't open
/// (fixtures/probe-mci-sysinfo). The callers answer MCI_ALL_DEVICE_ID
/// and "all" with MCIERR_CANNOT_USE_ALL. A 16-bit driver's device
/// (`Mci::drivers16`) isn't among those `index` comes from, so it gets
/// MCIERR_INVALID_DEVICE_NAME too (#3863).
pub fn install_name(cpu: &mut Cpu, index: Option<usize>, flags: u32, p: &mut Parms) -> u32 {
    let kind = index.map(|i| device(cpu, i).kind);
    let name = installed()
        .into_iter()
        .find(|&(t, _)| Some(t) == kind)
        .map(|(_, name)| name);
    let Some(name) = name else {
        return MCIERR_INVALID_DEVICE_NAME;
    };
    p.text = name.to_string();
    p.ret_kind = Ret::Text;
    if flags & MCI_NOTIFY != 0 {
        post(cpu, p.callback, MCI_NOTIFY_SUCCESSFUL, 0);
    }
    0
}

/// MCI_SYSINFO, of all devices (`kind` None) or those of a type: how
/// many there are, installed or open, or the name of one.
pub fn sysinfo(cpu: &mut Cpu, kind: Option<u32>, flags: u32, p: &mut Parms) -> u32 {
    // By its device type: AVIVideo and MPEGVideo are both digitalvideo.
    let kind = kind.map(device_type);
    let pid = crate::win32::user32::current_pid(cpu);
    let mci = &cpu.bus.win32.winmm.mci;
    let drivers16 = mci
        .drivers16
        .iter()
        .filter(|d| d.pid == pid && d.open)
        .map(|d| (d.kind, &d.name));
    let open: Vec<String> = mci
        .devices
        .iter()
        .filter(|d| d.pid == pid && d.graph == 0)
        .map(|d| (device_type(d.kind), &d.name))
        .chain(drivers16)
        .filter(|&(t, _)| kind.is_none_or(|k| t == k))
        .map(|(_, name)| name.clone())
        .collect();
    let types: Vec<String> = installed()
        .into_iter()
        .filter(|&(t, _)| kind.is_none_or(|k| k == device_type(t)))
        .map(|(_, n)| n.to_string())
        .collect();
    let list = if flags & MCI_SYSINFO_OPEN != 0 {
        open
    } else {
        types
    };
    if flags & MCI_SYSINFO_QUANTITY != 0 {
        p.ret = list.len() as u32;
        p.ret_kind = Ret::Int;
    } else if flags & MCI_SYSINFO_NAME != 0 {
        let n = p.number as usize;
        let Some(name) = n.checked_sub(1).and_then(|k| list.get(k)) else {
            return MCIERR_OUTOFRANGE;
        };
        p.text = name.clone();
        p.ret_kind = Ret::Text;
    } else {
        return MCIERR_MISSING_PARAMETER;
    }
    if flags & MCI_NOTIFY != 0 {
        post(cpu, p.callback, MCI_NOTIFY_SUCCESSFUL, 0);
    }
    0
}

/// mciSendCommandA(id, message, flags, parms). A command that calls into
/// USER32 first (video.rs) has the call made, and runs again.
pub fn mci_send_command(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    with_calls(cpu, |cpu| send_command(cpu, args))
}

/// Runs a command's function: when the command wants a call into USER32
/// made, the call is made and the function runs again; else what it
/// returns.
pub fn with_calls(cpu: &mut Cpu, f: impl FnOnce(&mut Cpu) -> Option<u32>) -> Option<u32> {
    let stack = cpu.esp();
    match f(cpu) {
        Some(video::NEEDS_CALL) => video::make_call(cpu),
        r => {
            video::command_done_at(cpu, stack);
            r
        }
    }
}

fn send_command(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[id, msg, flags, at] = args else {
        unreachable!()
    };
    // The size of each command's parameters, and whether it can go
    // without them.
    let window_open = video::MCI_DGV_OPEN_WS | video::MCI_DGV_OPEN_PARENT;
    let size: u32 = match msg {
        MCI_OPEN | MCI_SYSINFO => 20,
        video::MCI_UPDATE => 24,
        MCI_STATUS
        | video::MCI_WINDOW
        | video::MCI_SETVIDEO
        | video::MCI_SETAUDIO
        | video::MCI_SIGNAL => 16,
        MCI_PLAY | MCI_GETDEVCAPS | MCI_INFO => 12,
        MCI_SET | video::MCI_PUT | video::MCI_WHERE => 20,
        MCI_SEEK | MCI_STEP => 8,
        _ => 4,
    };
    // A play or a seek whose flags name no field of its parameters, such
    // as MCI_SEEK_TO_END, runs without them on Windows 98, which Drakan's
    // CD check counts on.
    let needs_no_parms = match msg {
        MCI_CLOSE | MCI_STOP | MCI_PAUSE | MCI_RESUME | MCI_BREAK => true,
        MCI_PLAY | MCI_SEEK => flags & (MCI_NOTIFY | MCI_FROM | MCI_TO) == 0,
        _ => false,
    };
    if at == 0 && !needs_no_parms {
        return Some(MCIERR_NULL_PARAMETER_BLOCK);
    }
    if at != 0 && !cpu.bus.guest_probe(at, size as usize, true) {
        return None;
    }
    let r = |cpu: &mut Cpu, off: u32| {
        if at == 0 {
            0
        } else {
            cpu.bus.guest_read_32(at + off)
        }
    };
    let mut p = Parms {
        callback: r(cpu, 0),
        ..Parms::default()
    };
    match msg {
        MCI_OPEN => {
            let (ty, el, al) = (r(cpu, 8), r(cpu, 12), r(cpu, 16));
            if flags & MCI_OPEN_TYPE != 0 {
                if flags & MCI_OPEN_TYPE_ID != 0 {
                    p.open_type_id = ty;
                } else {
                    p.open_type = read_string(cpu, ty, 128)?;
                }
            }
            if flags & MCI_OPEN_ELEMENT != 0 && flags & MCI_OPEN_ELEMENT_ID == 0 {
                p.element = read_string(cpu, el, 260)?;
            }
            if flags & MCI_OPEN_ALIAS != 0 {
                p.alias = read_string(cpu, al, 128)?;
            }
            // MCI_DGV_OPEN_PARMSA's style and parent. Other devices
            // give the flags other meanings (MCI_WAVE_OPEN_BUFFER) with
            // shorter structures, so they are read only when there.
            if flags & window_open != 0 && cpu.bus.guest_probe(at, 28, false) {
                p.style = r(cpu, 20);
                p.parent = r(cpu, 24);
            }
            let error = open(cpu, flags, &mut p, false);
            if p.ret != 0 && error != video::NEEDS_CALL {
                cpu.bus.guest_write_32(at + 4, p.ret);
            }
            return Some(error);
        }
        MCI_PLAY => {
            p.from = r(cpu, 4);
            p.to = r(cpu, 8);
        }
        MCI_SEEK => p.to = r(cpu, 4),
        MCI_STEP => p.number = r(cpu, 4),
        video::MCI_SIGNAL => {
            p.signal_position = r(cpu, 4);
            p.signal_value = r(cpu, 12);
        }
        video::MCI_WINDOW => {
            p.hwnd = r(cpu, 4);
            p.cmd_show = r(cpu, 8);
            if flags & video::MCI_DGV_WINDOW_TEXT != 0 {
                let text = r(cpu, 12);
                p.window_text = read_string(cpu, text, 260)?;
            }
        }
        video::MCI_PUT | video::MCI_WHERE | video::MCI_UPDATE => {
            p.rect = [4, 8, 12, 16].map(|off| r(cpu, off) as i32);
            p.hdc = r(cpu, 20);
        }
        MCI_STATUS => {
            p.item = r(cpu, 8);
            p.track = r(cpu, 12);
        }
        MCI_GETDEVCAPS => p.item = r(cpu, 8),
        // MCI_DGV_SETVIDEO_PARMS's and MCI_DGV_SETAUDIO_PARMS's item and
        // value.
        video::MCI_SETVIDEO | video::MCI_SETAUDIO => {
            p.item = r(cpu, 4);
            p.value = r(cpu, 8);
        }
        MCI_SYSINFO => {
            p.number = r(cpu, 12);
            p.dev_type = r(cpu, 16);
        }
        MCI_SET => {
            p.time_format = r(cpu, 4);
            p.audio = r(cpu, 8);
            p.tempo = r(cpu, 12);
            p.port = r(cpu, 16);
            // A waveaudio device's MCI_WAVE_SET_PARMS, which is longer.
            let devices = &cpu.bus.win32.winmm.mci.devices;
            let wave = find(cpu, id).is_some_and(|i| devices[i].kind == MCI_DEVTYPE_WAVEFORM_AUDIO);
            if wave && at != 0 && flags & waveaudio::MCI_WAVE_SET_FORMAT != 0 {
                if !cpu.bus.guest_probe(at, 44, false) {
                    return None;
                }
                p.format_tag = r(cpu, 20) & 0xFFFF;
                p.channels = r(cpu, 24) & 0xFFFF;
                p.samples_per_sec = r(cpu, 28);
                p.bits_per_sample = r(cpu, 40) & 0xFFFF;
            }
        }
        _ => {}
    }
    let error = if msg == MCI_SYSINFO && flags & MCI_SYSINFO_INSTALLNAME != 0 {
        if is_all(id) {
            return Some(MCIERR_CANNOT_USE_ALL);
        }
        let index = find(cpu, id);
        install_name(cpu, index, flags, &mut p)
    } else if msg == MCI_SYSINFO {
        let kind = if is_all(id) {
            None
        } else if let Some(i) = find(cpu, id) {
            Some(device(cpu, i).kind)
        } else {
            Some(p.dev_type)
        };
        sysinfo(cpu, kind, flags, &mut p)
    } else if is_all(id) {
        if msg != MCI_CLOSE {
            return Some(MCIERR_CANNOT_USE_ALL);
        }
        close_all(cpu, flags, &mut p);
        0
    } else {
        let Some(i) = find(cpu, id) else {
            return Some(MCIERR_INVALID_DEVICE_ID);
        };
        device_command(cpu, i, msg, flags, &mut p)
    };
    if error != 0 {
        return Some(error);
    }
    // What the command returns.
    match msg {
        MCI_STATUS | MCI_GETDEVCAPS => cpu.bus.guest_write_32(at + 4, p.ret),
        video::MCI_WHERE => {
            for (k, v) in p.rect.iter().enumerate() {
                cpu.bus.guest_write_32(at + 4 + 4 * k as u32, *v as u32);
            }
        }
        MCI_INFO | MCI_SYSINFO => {
            let (to, room) = (r(cpu, 4), r(cpu, 8));
            if p.ret_kind == Ret::Int {
                // A quantity is a DWORD.
                if room < 4 {
                    return Some(MCIERR_PARAM_OVERFLOW);
                }
                if !cpu.bus.guest_probe(to, 4, true) {
                    return None;
                }
                cpu.bus.guest_write_32(to, p.ret);
            } else {
                if p.text.len() as u32 >= room {
                    return Some(MCIERR_PARAM_OVERFLOW);
                }
                write_text(cpu, to, room, &p.text)?;
            }
        }
        _ => {}
    }
    if wait_for_play(cpu, id, msg, flags, 0) {
        return None;
    }
    // A status the device read without changing anything, and with no
    // notification posted: what it wrote is the answer, in RAM, and the
    // passes of a loop that polls it see the same answer until an event
    // changes the device, which ends a skip anyway. This Means War!'s
    // menu asks the CD audio device's mode in every pass of its
    // PeekMessage loop. The call reads its parameters too.
    if msg == MCI_STATUS && p.steady && flags & MCI_NOTIFY == 0 {
        crate::idle::pure_call(cpu, None);
        crate::idle::reads_arguments(cpu);
        crate::idle::reads_also(cpu, at, size);
    }
    Some(0)
}

/// Close all the running process's devices, each with its notification.
pub fn close_all(cpu: &mut Cpu, flags: u32, p: &mut Parms) {
    while let Some(i) = {
        let pid = crate::win32::user32::current_pid(cpu);
        cpu.bus
            .win32
            .winmm
            .mci
            .devices
            .iter()
            .position(|d| d.pid == pid && d.graph == 0)
    } {
        device_command(cpu, i, MCI_CLOSE, flags, p);
    }
}

/// mciGetDeviceIDA(name): the id of the device of that name, or of all.
pub fn mci_get_device_id(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let name = read_string(cpu, args[0], 260)?;
    if name.eq_ignore_ascii_case("all") {
        return Some(0xFFFF);
    }
    if let Some(i) = find_driver16_name(cpu, &name) {
        return Some(cpu.bus.win32.winmm.mci.drivers16[i].id);
    }
    Some(find_name(cpu, &name).map_or(0, |i| device(cpu, i).id))
}

/// mciGetDeviceIDFromElementIDA(element, type): no device opens by an
/// element id.
pub fn mci_get_device_id_from_element(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(0)
}

/// mciSetYieldProc(id, proc, data).
pub fn mci_set_yield_proc(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[id, proc, data] = args else {
        unreachable!()
    };
    let Some(i) = find(cpu, id) else {
        return Some(FALSE);
    };
    let d = device(cpu, i);
    d.yield_proc = proc;
    d.yield_data = data;
    Some(TRUE)
}

/// mciGetYieldProc(id, data).
pub fn mci_get_yield_proc(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[id, at] = args else { unreachable!() };
    let Some(i) = find(cpu, id) else {
        return Some(0);
    };
    let (proc, data) = {
        let d = device(cpu, i);
        (d.yield_proc, d.yield_data)
    };
    if at != 0 {
        if !cpu.bus.guest_probe(at, 4, true) {
            return None;
        }
        cpu.bus.guest_write_32(at, data);
    }
    Some(proc)
}

/// mciGetCreatorTask(id): the process that opened it.
pub fn mci_get_creator_task(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(find(cpu, args[0]).map_or(0, |i| device(cpu, i).pid))
}

/// The open devices of the process `pid` look at the time `now`: plays
/// that ended end.
pub fn poll(cpu: &mut Cpu, pid: u32, now: u64) {
    let mut i = 0;
    while i < mci(cpu).devices.len() {
        let d = &mci(cpu).devices[i];
        if d.pid != pid {
            i += 1;
            continue;
        }
        let ended = match d.kind {
            MCI_DEVTYPE_CD_AUDIO => cdaudio::poll(cpu, i, now),
            MCI_DEVTYPE_SEQUENCER => sequencer::poll(cpu, i, now),
            MCI_DEVTYPE_WAVEFORM_AUDIO => waveaudio::poll(cpu, i, now),
            video::MCI_DEVTYPE_DIGITAL_VIDEO | video::AVI_VIDEO => video::poll(cpu, i, now),
            _ => false,
        };
        let before = mci(cpu).devices.len();
        if ended {
            play_ended(cpu, i);
        }
        if mci(cpu).devices.len() == before {
            i += 1;
        }
    }
}

/// When the next of the devices' work is due.
pub fn next_due(cpu: &Cpu, pid: Option<u32>) -> Option<u64> {
    cpu.bus
        .win32
        .winmm
        .mci
        .devices
        .iter()
        .filter(|d| pid.is_none_or(|p| d.pid == p))
        .filter_map(|d| match d.kind {
            MCI_DEVTYPE_CD_AUDIO => d.cd.end_at,
            MCI_DEVTYPE_SEQUENCER => sequencer::next_due(d),
            MCI_DEVTYPE_WAVEFORM_AUDIO => waveaudio::end_at(d),
            video::MCI_DEVTYPE_DIGITAL_VIDEO | video::AVI_VIDEO => video::next_due(d),
            _ => None,
        })
        .min()
}

/// A process ended: its devices close. Its 16-bit drivers went with its
/// memory.
pub fn process_ended(cpu: &mut Cpu, pid: u32) {
    mci(cpu).drivers16.retain(|d| d.pid != pid);
    while let Some(i) = mci(cpu).devices.iter().position(|d| d.pid == pid) {
        device(cpu, i).pending = None;
        close_device(cpu, i);
    }
}

pub use string::{mci_execute, mci_get_error_string, mci_send_string};

crate::state_fields!(Device {
    id,
    pid,
    kind,
    name,
    element,
    auto,
    time_format,
    pending,
    yield_proc,
    yield_data,
    cd,
    seq,
    wave,
    video,
    graph,
    procedure_data
});
crate::state_fields!(Driver16 {
    id,
    pid,
    name,
    handle,
    module,
    proc,
    ds,
    driver_id,
    data,
    kind,
    params,
    open
});
crate::state_fields!(Mci {
    devices,
    calls,
    drivers16
});
