//! WINMM.DLL: the multimedia functions: timers, wave audio, MIDI, MCI
//! with CD audio, multimedia files, the mixer and the joystick.
//!
//! ("Sound and input" in docs/builtin-windows-architecture.md.)
//!
//! The devices' work that has to happen at a time (a timer's callback, a
//! MIDI stream's next event, the end of a CD track) happens on the
//! multimedia thread of the process that asked for it (callback.rs),
//! which `poll` runs: there the process's memory is the one mapped, for
//! the headers to write back, and the program's callbacks are called one
//! after another. When the next such time is, `schedule` tells the bus,
//! whose clock stops then (`due`), so that the thread runs at that time
//! to the microsecond.

pub mod callback;
pub mod driver;
pub mod joy;
pub mod mci;
pub mod midi;
pub mod mixer;
pub mod mmio;
pub mod timer;
pub mod wave;

use super::stubs::{Api, Conv, Dll};
use crate::cpu::Cpu;

pub static DLL: Dll = Dll {
    name: "WINMM.DLL",
    base: 0xBFAC_0000,
    apis: APIS,
    vars: &[],
    init: None,
    term: None,
    vtables: &[],
    resources: None,
};

const fn stdcall(
    name: &'static str,
    ordinal: u16,
    args: u8,
    handler: super::stubs::Handler,
) -> Api {
    Api {
        name,
        ordinal,
        args,
        conv: Conv::Stdcall,
        handler,
    }
}

/// The functions. Append only (see `stubs`).
static APIS: &[Api] = &[
    stdcall("timeGetTime", 142, 0, timer::time_get_time),
    Api {
        name: "MmThread",
        ordinal: 0,
        args: 1,
        conv: Conv::Loop,
        handler: callback::mm_thread,
    },
    // Timers, MIDI, MCI, multimedia files, the mixer, the auxiliary
    // device and the joystick.
    stdcall("timeGetSystemTime", 141, 2, timer::time_get_system_time),
    stdcall("timeGetDevCaps", 140, 2, timer::time_get_dev_caps),
    stdcall("timeBeginPeriod", 138, 1, timer::time_begin_period),
    stdcall("timeEndPeriod", 139, 1, timer::time_end_period),
    stdcall("timeSetEvent", 144, 5, timer::time_set_event),
    stdcall("timeKillEvent", 143, 1, timer::time_kill_event),
    stdcall("midiOutGetNumDevs", 81, 0, midi::midi_out_get_num_devs),
    stdcall("midiOutGetDevCapsA", 76, 3, midi::midi_out_get_dev_caps),
    stdcall("midiOutOpen", 85, 5, midi::midi_out_open),
    stdcall("midiOutClose", 75, 1, midi::midi_out_close),
    stdcall("midiOutShortMsg", 89, 2, midi::midi_out_short_msg),
    stdcall("midiOutLongMsg", 83, 3, midi::midi_out_long_msg),
    stdcall("midiOutPrepareHeader", 86, 3, midi::midi_out_prepare_header),
    stdcall(
        "midiOutUnprepareHeader",
        90,
        3,
        midi::midi_out_unprepare_header,
    ),
    stdcall("midiOutReset", 87, 1, midi::midi_out_reset),
    stdcall("midiOutGetVolume", 82, 2, midi::midi_out_get_volume),
    stdcall("midiOutSetVolume", 88, 2, midi::midi_out_set_volume),
    stdcall("midiOutGetID", 80, 2, midi::midi_out_get_id),
    stdcall("midiOutGetErrorTextA", 78, 3, midi::midi_get_error_text),
    stdcall("midiOutMessage", 84, 4, midi::midi_out_message),
    stdcall("midiOutCachePatches", 74, 4, midi::not_supported),
    stdcall("midiOutCacheDrumPatches", 73, 4, midi::not_supported),
    stdcall("midiInGetNumDevs", 65, 0, midi::midi_in_get_num_devs),
    stdcall("midiInGetDevCapsA", 60, 3, input_get_dev_caps),
    stdcall("midiInOpen", 67, 5, midi::midi_in_bad_device),
    stdcall("midiInClose", 59, 1, midi::midi_in_bad_handle),
    stdcall("midiInPrepareHeader", 68, 3, midi::midi_in_bad_handle),
    stdcall("midiInUnprepareHeader", 72, 3, midi::midi_in_bad_handle),
    stdcall("midiInAddBuffer", 58, 3, midi::midi_in_bad_handle),
    stdcall("midiInStart", 70, 1, midi::midi_in_bad_handle),
    stdcall("midiInStop", 71, 1, midi::midi_in_bad_handle),
    stdcall("midiInReset", 69, 1, midi::midi_in_bad_handle),
    stdcall("midiInGetID", 64, 2, midi::midi_in_bad_handle),
    stdcall("midiInMessage", 66, 4, midi::midi_in_bad_handle),
    stdcall("midiInGetErrorTextA", 62, 3, midi::midi_get_error_text),
    stdcall("midiStreamOpen", 92, 6, midi::midi_stream_open),
    stdcall("midiStreamClose", 91, 1, midi::midi_stream_close),
    stdcall("midiStreamOut", 93, 3, midi::midi_stream_out),
    stdcall("midiStreamRestart", 97, 1, midi::midi_stream_restart),
    stdcall("midiStreamPause", 94, 1, midi::midi_stream_pause),
    stdcall("midiStreamStop", 98, 1, midi::midi_stream_stop),
    stdcall("midiStreamPosition", 95, 3, midi::midi_stream_position),
    stdcall("midiStreamProperty", 96, 3, midi::midi_stream_property),
    stdcall("mciSendCommandA", 50, 4, mci::mci_send_command),
    stdcall("mciSendStringA", 52, 4, mci::mci_send_string),
    stdcall("mciGetErrorStringA", 46, 3, mci::mci_get_error_string),
    stdcall("mciGetDeviceIDA", 42, 1, mci::mci_get_device_id),
    stdcall("mciSetYieldProc", 55, 3, mci::mci_set_yield_proc),
    stdcall("mciGetYieldProc", 48, 2, mci::mci_get_yield_proc),
    stdcall("mciGetCreatorTask", 41, 1, mci::mci_get_creator_task),
    stdcall("mciExecute", 39, 1, mci::mci_execute),
    stdcall("mmioOpenA", 123, 3, mmio::mmio_open),
    stdcall("mmioClose", 115, 2, mmio::mmio_close),
    stdcall("mmioRead", 125, 3, mmio::mmio_read),
    stdcall("mmioWrite", 134, 3, mmio::mmio_write),
    stdcall("mmioSeek", 128, 3, mmio::mmio_seek),
    stdcall("mmioGetInfo", 119, 3, mmio::mmio_get_info),
    stdcall("mmioSetInfo", 131, 3, mmio::mmio_set_info),
    stdcall("mmioAdvance", 113, 3, mmio::mmio_advance),
    stdcall("mmioFlush", 118, 2, mmio::mmio_flush),
    stdcall("mmioSetBuffer", 130, 4, mmio::mmio_set_buffer),
    stdcall("mmioSendMessage", 129, 4, mmio::mmio_send_message),
    stdcall("mmioDescend", 117, 4, mmio::mmio_descend),
    stdcall("mmioAscend", 114, 3, mmio::mmio_ascend),
    stdcall("mmioCreateChunk", 116, 3, mmio::mmio_create_chunk),
    stdcall("mmioStringToFOURCCA", 132, 2, mmio::mmio_string_to_fourcc),
    stdcall("mmioInstallIOProcA", 121, 3, mmio::mmio_install_io_proc),
    stdcall("mmioRenameA", 126, 4, mmio::mmio_rename),
    stdcall("mixerGetNumDevs", 109, 0, mixer::mixer_get_num_devs),
    stdcall("mixerGetDevCapsA", 102, 3, mixer::mixer_get_dev_caps),
    stdcall("mixerOpen", 111, 5, mixer::mixer_open),
    stdcall("mixerClose", 99, 1, mixer::mixer_close),
    stdcall("mixerGetID", 104, 3, mixer::mixer_get_id),
    stdcall("mixerGetLineInfoA", 107, 3, mixer::mixer_get_line_info),
    stdcall(
        "mixerGetLineControlsA",
        105,
        3,
        mixer::mixer_get_line_controls,
    ),
    stdcall(
        "mixerGetControlDetailsA",
        100,
        3,
        mixer::mixer_get_control_details,
    ),
    stdcall(
        "mixerSetControlDetails",
        112,
        3,
        mixer::mixer_set_control_details,
    ),
    stdcall("mixerMessage", 110, 4, mixer::mixer_message),
    stdcall("mixerGetDevCapsW", 103, 3, not_supported),
    stdcall("mixerGetLineInfoW", 108, 3, not_supported),
    stdcall("mixerGetLineControlsW", 106, 3, not_supported),
    stdcall("mixerGetControlDetailsW", 101, 3, not_supported),
    stdcall("auxGetNumDevs", 23, 0, mixer::aux_get_num_devs),
    stdcall("auxGetDevCapsA", 21, 3, mixer::aux_get_dev_caps),
    stdcall("auxGetVolume", 24, 2, mixer::aux_get_volume),
    stdcall("auxSetVolume", 26, 2, mixer::aux_set_volume),
    stdcall("auxOutMessage", 25, 4, mixer::aux_out_message),
    stdcall("joyGetNumDevs", 30, 0, joy::joy_get_num_devs),
    stdcall("joyGetDevCapsA", 28, 3, joy::joy_get_dev_caps),
    stdcall("joyGetPos", 31, 2, joy::joy_get_pos),
    stdcall("joyGetPosEx", 32, 2, joy::joy_get_pos_ex),
    stdcall("joyGetThreshold", 33, 2, joy::joy_get_threshold),
    stdcall("joySetThreshold", 36, 2, joy::joy_set_threshold),
    stdcall("joySetCapture", 35, 4, joy::joy_set_capture),
    stdcall("joyReleaseCapture", 34, 1, joy::joy_release_capture),
    stdcall("joyConfigChanged", 27, 1, joy::joy_config_changed),
    stdcall("mmsystemGetVersion", 135, 0, driver::mmsystem_get_version),
    stdcall("DriverCallback", 7, 7, driver::driver_callback),
    stdcall("OpenDriver", 16, 3, driver::open_driver),
    stdcall("CloseDriver", 5, 3, driver::close_driver),
    stdcall("SendDriverMessage", 20, 4, driver::send_driver_message),
    stdcall("DefDriverProc", 6, 5, driver::def_driver_proc),
    stdcall(
        "DrvGetModuleHandle",
        10,
        1,
        driver::get_driver_module_handle,
    ),
    stdcall(
        "GetDriverModuleHandle",
        15,
        1,
        driver::get_driver_module_handle,
    ),
    stdcall("mmTaskCreate", 186, 3, driver::mm_task_create),
    stdcall(
        "mciGetDeviceIDFromElementIDA",
        187,
        2,
        mci::mci_get_device_id_from_element,
    ),
    // Windows 95's Unicode MCI functions, which do nothing.
    stdcall("mciSendCommandW", 51, 4, not_supported),
    stdcall("mciSendStringW", 53, 4, not_supported),
    stdcall("mciGetErrorStringW", 47, 3, returns_false),
    stdcall("mciGetDeviceIDW", 44, 1, returns_false),
    // Wave audio and PlaySound (wave.rs).
    stdcall("waveOutGetNumDevs", 168, 0, wave::wave_out_get_num_devs),
    stdcall("waveOutGetDevCapsA", 163, 3, wave::wave_out_get_dev_caps_a),
    stdcall("waveOutGetDevCapsW", 164, 3, wave::not_supported),
    stdcall("waveOutOpen", 174, 6, wave::wave_out_open),
    stdcall("waveOutClose", 162, 1, wave::wave_out_close),
    stdcall(
        "waveOutPrepareHeader",
        176,
        3,
        wave::wave_out_prepare_header,
    ),
    stdcall(
        "waveOutUnprepareHeader",
        182,
        3,
        wave::wave_out_unprepare_header,
    ),
    stdcall("waveOutWrite", 183, 3, wave::wave_out_write),
    stdcall("waveOutReset", 177, 1, wave::wave_out_reset),
    stdcall("waveOutPause", 175, 1, wave::wave_out_pause),
    stdcall("waveOutRestart", 178, 1, wave::wave_out_restart),
    stdcall("waveOutBreakLoop", 161, 1, wave::wave_out_break_loop),
    stdcall("waveOutGetPosition", 171, 3, wave::wave_out_get_position),
    stdcall("waveOutGetVolume", 172, 2, wave::wave_out_get_volume),
    stdcall("waveOutSetVolume", 181, 2, wave::wave_out_set_volume),
    stdcall("waveOutGetErrorTextA", 165, 3, wave::wave_get_error_text_a),
    stdcall("waveOutGetErrorTextW", 166, 3, wave::not_supported),
    stdcall("waveOutGetID", 167, 2, wave::wave_out_get_id),
    stdcall("waveOutMessage", 173, 4, wave::wave_out_message),
    stdcall("waveOutGetPitch", 169, 2, wave::wave_out_pitch),
    stdcall("waveOutSetPitch", 179, 2, wave::wave_out_pitch),
    stdcall("waveOutGetPlaybackRate", 170, 2, wave::wave_out_pitch),
    stdcall("waveOutSetPlaybackRate", 180, 2, wave::wave_out_pitch),
    stdcall("waveInGetNumDevs", 152, 0, wave::wave_in_get_num_devs),
    stdcall("waveInGetDevCapsA", 147, 3, input_get_dev_caps),
    stdcall("waveInGetDevCapsW", 148, 3, wave::wave_in_bad_device),
    stdcall("waveInOpen", 155, 6, wave::wave_in_bad_device),
    stdcall("waveInClose", 146, 1, wave::wave_in_bad_handle),
    stdcall("waveInPrepareHeader", 156, 3, wave::wave_in_bad_handle),
    stdcall("waveInUnprepareHeader", 160, 3, wave::wave_in_bad_handle),
    stdcall("waveInAddBuffer", 145, 3, wave::wave_in_bad_handle),
    stdcall("waveInStart", 158, 1, wave::wave_in_bad_handle),
    stdcall("waveInStop", 159, 1, wave::wave_in_bad_handle),
    stdcall("waveInReset", 157, 1, wave::wave_in_bad_handle),
    stdcall("waveInGetPosition", 153, 3, wave::wave_in_bad_handle),
    stdcall("waveInGetID", 151, 2, wave::wave_in_bad_handle),
    stdcall("waveInMessage", 154, 4, wave::wave_in_bad_handle),
    stdcall("waveInGetErrorTextA", 149, 3, wave::wave_get_error_text_a),
    stdcall("waveInGetErrorTextW", 150, 3, wave::not_supported),
    stdcall("PlaySoundA", 2, 3, wave::play_sound_a),
    stdcall("PlaySound", 18, 3, wave::play_sound_a),
    stdcall("sndPlaySoundA", 136, 2, wave::snd_play_sound_a),
    stdcall("PlaySoundW", 19, 3, wave::play_sound_w),
    stdcall("sndPlaySoundW", 137, 2, wave::play_sound_w),
];

/// Where the multimedia thread starts (callback.rs).
pub fn mm_thread_address() -> u32 {
    let index = APIS
        .iter()
        .position(|a| a.name == "MmThread")
        .expect("MmThread");
    super::stubs::stub_address(dll_index(), index)
}

/// The address of WINMM's function `name`, for a task to call: in the
/// running process's image of WINMM, which a state from an older table
/// has in that table's order (stub_tables.rs).
pub fn address_of(cpu: &Cpu, name: &str) -> u32 {
    let index = APIS
        .iter()
        .position(|a| a.name == name)
        .unwrap_or_else(|| panic!("WINMM has no {}", name));
    super::stub_tables::address(cpu, dll_index(), index)
}

fn dll_index() -> usize {
    super::stubs::DLLS
        .iter()
        .position(|d| d.name == DLL.name)
        .expect("WINMM is a built-in DLL")
}

/// The mapper, as a device id: WAVE_MAPPER and MIDI_MAPPER.
const MAPPER: u32 = 0xFFFF_FFFF;

/// The device an id names for a function that takes ids and handles:
/// FFFFh is the mapper too, as 16-bit programs have it, and another number
/// above that is no handle. 3-D Ultra Pinball's sound library asks for the
/// mapper with FFFFh (fixtures/probe-winmm-device-id).
fn device_id(id: u32) -> Result<u32, u32> {
    match id {
        0xFFFF | MAPPER => Ok(MAPPER),
        0..0xFFFF => Ok(id),
        _ => Err(MMSYSERR_INVALHANDLE),
    }
}

/// The error for the small id `id` that names no device: a number that was
/// an open device's handle is a bad handle still ("closed wave=5 closed
/// MIDI=5" against "1234=2" in fixtures/probe-winmm-device-id). Windows'
/// handles are above FFFFh, where any number is a bad handle; rust-dos's
/// are small.
fn no_device(cpu: &Cpu, id: u32) -> u32 {
    let s = &cpu.bus.win32.winmm;
    let given = (0x1000..=s.last_handle).contains(&id) && id.is_multiple_of(4);
    if given || wave::was_handle(&s.wave, id) {
        MMSYSERR_INVALHANDLE
    } else {
        MMSYSERR_BADDEVICEID
    }
}

/// The error of a caps function for `id`, which names no device of its
/// kind, with the place `at` for the caps: `error`, but the handle of an
/// open device of another kind is a bad id, no bad handle ("an open MIDI
/// out handle" in fixtures/probe-winmm-device-id). A bad id with no place
/// is a bad parameter.
fn no_caps(cpu: &Cpu, id: u32, at: u32, error: u32) -> u32 {
    let open = wave::is_handle(cpu, id) || midi::is_handle(cpu, id) || mixer::is_handle(cpu, id);
    match error {
        MMSYSERR_INVALHANDLE if !open => MMSYSERR_INVALHANDLE,
        _ if at == 0 => MMSYSERR_INVALPARAM,
        _ => MMSYSERR_BADDEVICEID,
    }
}

/// waveOutMessage, midiOutMessage and auxOutMessage with an id, not an open
/// device's handle: whether a small one has a device isn't looked at.
fn no_message(cpu: &Cpu, id: u32) -> u32 {
    match device_id(id) {
        Ok(id) if id != MAPPER && no_device(cpu, id) == MMSYSERR_INVALHANDLE => {
            MMSYSERR_INVALHANDLE
        }
        Ok(_) => MMSYSERR_INVALPARAM,
        Err(error) => error,
    }
}

/// waveInGetDevCapsA(id, caps, size) and midiInGetDevCapsA: there is no input
/// device. A number that no id can be is a bad handle, as for the output
/// devices.
fn input_get_dev_caps(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (id, at) = (args[0], args[1]);
    let error = match device_id(id) {
        Ok(MAPPER) => MMSYSERR_BADDEVICEID,
        Ok(id) => no_device(cpu, id),
        Err(error) => error,
    };
    Some(no_caps(cpu, id, at, error))
}

/// The device an id names for a function that opens one, or for an aux
/// function: they go by its low word.
fn device_id_to_open(id: u32) -> u32 {
    match id & 0xFFFF {
        0xFFFF => MAPPER,
        id => id,
    }
}

/// The errors of the multimedia functions.
pub const MMSYSERR_NOERROR: u32 = 0;
pub const MMSYSERR_BADDEVICEID: u32 = 2;
pub const MMSYSERR_INVALHANDLE: u32 = 5;
pub const MMSYSERR_NODRIVER: u32 = 6;
pub const MMSYSERR_NOMEM: u32 = 7;
pub const MMSYSERR_NOTSUPPORTED: u32 = 8;
pub const MMSYSERR_BADERRNUM: u32 = 9;
pub const MMSYSERR_INVALFLAG: u32 = 10;
pub const MMSYSERR_INVALPARAM: u32 = 11;
pub const MIDIERR_UNPREPARED: u32 = 64;
pub const MIDIERR_STILLPLAYING: u32 = 65;

pub const TRUE: u32 = 1;
pub const FALSE: u32 = 0;

/// The manufacturer and product ids of the devices' caps.
pub const MM_MICROSOFT: u16 = 1;
pub const MM_MPU401_MIDIOUT: u16 = 10;

/// WinMM's state: the system's.
#[derive(Clone, Debug, Default)]
pub struct State {
    /// The processes' multimedia threads, and the calls queued for them
    /// (callback.rs).
    pub threads: Vec<callback::MmThread>,
    pub queued: Vec<callback::Queued>,
    /// Wave audio's devices and sounds (wave.rs).
    pub wave: wave::Wave,
    /// Whether `tick` runs, so that what it does doesn't run it again.
    ticking: bool,
    /// When the devices' next work is due, by the clock's microseconds
    /// (`schedule`).
    pub due: Option<u64>,
    /// The last handle a device or file was given (`new_handle`).
    pub last_handle: u32,
    pub timers: timer::Timers,
    pub midi: midi::Midi,
    pub mci: mci::Mci,
    pub mmio: mmio::Mmio,
    pub mixer: mixer::Mixer,
    pub joy: joy::Joy,
    /// The installable drivers the processes opened (driver.rs).
    pub drivers: Vec<driver::Driver>,
}

/// A process ended: what it had goes.
pub fn process_ended(cpu: &mut Cpu, pid: u32, _tids: &[u32]) {
    timer::process_ended(cpu, pid);
    midi::process_ended(cpu, pid);
    mci::process_ended(cpu, pid);
    mmio::process_ended(cpu, pid);
    mixer::process_ended(cpu, pid);
    joy::process_ended(cpu, pid);
    driver::process_ended(cpu, pid);
    callback::process_ended(cpu, pid);
    wave::process_ended(cpu, pid);
    schedule(cpu);
}

/// Time passed (thread::wake): the devices' work that is due is done,
/// whichever process runs.
pub fn tick(cpu: &mut Cpu) {
    if cpu.bus.win32.winmm.ticking {
        return;
    }
    cpu.bus.win32.winmm.ticking = true;
    wave::tick(cpu);
    cpu.bus.win32.winmm.ticking = false;
}

/// The multimedia thread of the process `pid` looks for due work at
/// `now` (callback.rs): it queues the calls due, and returns when it is
/// to look again, if it is to before a call is queued.
pub fn poll(cpu: &mut Cpu, pid: u32, now: u64) -> Option<u64> {
    timer::poll(cpu, pid, now);
    midi::poll(cpu, pid, now);
    mci::poll(cpu, pid, now);
    joy::poll(cpu, pid, now);
    super::dmusic::poll(cpu, pid, now);
    super::dshow::poll(cpu, pid, now);
    schedule(cpu);
    next_due(cpu, pid)
}

/// When the process `pid` next has work due.
fn next_due(cpu: &Cpu, pid: u32) -> Option<u64> {
    [
        timer::next_due(cpu, Some(pid)),
        midi::next_due(cpu, Some(pid)),
        mci::next_due(cpu, Some(pid)),
        joy::next_due(cpu, Some(pid)),
        super::dmusic::next_due(cpu, Some(pid)),
        super::dshow::next_due(cpu, Some(pid)),
    ]
    .into_iter()
    .flatten()
    .min()
}

/// The devices' times changed: the multimedia threads with work due now
/// are woken, and the bus is told when the next work after now is due.
pub fn schedule(cpu: &mut Cpu) {
    let now = cpu.bus.clock.now_micros();
    let pids: Vec<u32> = cpu.bus.win32.winmm.threads.iter().map(|t| t.pid).collect();
    let mut due: Option<u64> = None;
    for pid in pids {
        match next_due(cpu, pid) {
            Some(t) if t <= now => callback::wake_thread(cpu, pid),
            Some(t) => due = Some(due.map_or(t, |d| d.min(t))),
            None => {}
        }
    }
    cpu.bus.win32.winmm.due = due;
    cpu.bus.reschedule_timers();
}

/// A new handle for a device or a file: small numbers, as Windows 95's
/// 16-bit multimedia handles were, none 0.
pub fn new_handle(cpu: &mut Cpu) -> u32 {
    let s = &mut cpu.bus.win32.winmm;
    s.last_handle = if (0x1000..0xFFFC).contains(&s.last_handle) {
        s.last_handle + 4
    } else {
        0x1000
    };
    s.last_handle
}

/// A name in a structure's field of `len` bytes, cut short to leave
/// room for its 0.
pub fn name_field(name: &str, len: usize) -> Vec<u8> {
    let mut field = vec![0; len];
    let bytes = name.as_bytes();
    let n = bytes.len().min(len.saturating_sub(1));
    field[..n].copy_from_slice(&bytes[..n]);
    field
}

/// Write `bytes`, a structure, to `at`, as much of it as the program's
/// `size` has room for: MMSYSERR_NOERROR, or None when the page isn't
/// there.
pub fn write_struct(cpu: &mut Cpu, at: u32, size: u32, bytes: &[u8]) -> Option<u32> {
    let n = (size as usize).min(bytes.len());
    if !cpu.bus.guest_probe(at, n, true) {
        return None;
    }
    cpu.bus.guest_write_bytes(at, &bytes[..n]);
    Some(MMSYSERR_NOERROR)
}

/// The string at `at`, at most `max` bytes of it, or None when its page
/// isn't there.
pub fn read_string(cpu: &mut Cpu, at: u32, max: usize) -> Option<String> {
    let bytes = cpu.bus.guest_read_asciiz(at, max);
    if cpu.bus.guest_faulted() {
        return None;
    }
    Some(bytes.iter().map(|&b| b as char).collect())
}

/// Write `text` and its 0 to the buffer `at` of `size` bytes, cut short
/// to fit. None when the page isn't there.
pub fn write_text(cpu: &mut Cpu, at: u32, size: u32, text: &str) -> Option<()> {
    if size == 0 {
        return Some(());
    }
    let mut bytes: Vec<u8> = text.chars().map(|c| c as u32 as u8).collect();
    bytes.truncate(size as usize - 1);
    bytes.push(0);
    if !cpu.bus.guest_probe(at, bytes.len(), true) {
        return None;
    }
    cpu.bus.guest_write_bytes(at, &bytes);
    Some(())
}

/// The text of a multimedia error, as Windows 95 has it.
pub fn error_text(error: u32) -> Option<&'static str> {
    Some(match error {
        0 => "The specified command was carried out.",
        1 => "Undefined external error.",
        2 => "A device ID has been used that is out of range for your system.",
        3 => "The driver was not enabled.",
        4 => {
            "The specified device is already in use. Wait until it is free, and then try \
             again."
        }
        5 => "The specified device handle is invalid.",
        6 => "There is no driver installed on your system.",
        7 => {
            "There is not enough memory available for this task. Quit one or more \
             applications to increase available memory, and then try again."
        }
        8 => {
            "This function is not supported. Use the Capabilities function to determine \
             which functions and messages the driver supports."
        }
        9 => "An error number was specified that is not defined in the system.",
        10 => "An invalid flag was passed to a system function.",
        11 => "An invalid parameter was passed to a system function.",
        12 => {
            "The specified format is not supported or cannot be translated. Use the \
             Capabilities function to determine the supported formats."
        }
        13 => {
            "The specified operation cannot be performed while the data is being played. \
             Reset the device, or wait until the data is finished playing."
        }
        14 => {
            "The wave header was not prepared. Use the Prepare function to prepare the \
             header, and then try again."
        }
        15 => "The specified registry key was not found.",
        16 => "The registry could not be read.",
        17 => "The registry could not be written.",
        18 => "The registry key could not be deleted.",
        19 => "The specified registry value was not found.",
        20 => "The driver did not generate a valid OPEN callback.",
        64 => {
            "The MIDI header was not prepared. Use the Prepare function to prepare the \
             header, and then try again."
        }
        65 => {
            "Cannot perform this operation while media data is still playing. Reset the \
             device, or wait until the data is finished playing."
        }
        66 => {
            "The MIDI map was not found. There may be a problem with the driver, or the \
             MIDIMAP.CFG file may be corrupt or missing."
        }
        67 => {
            "The port is transmitting data to the device. Wait until the data has been \
             transmitted, and then try again."
        }
        68 => {
            "The current MIDI Mapper setup refers to a MIDI device that is not installed \
             on the system."
        }
        69 => {
            "The current MIDI setup is damaged. Copy the original MIDIMAP.CFG file to the \
             Windows SYSTEM directory, and then try again."
        }
        _ => return None,
    })
}

/// The error functions (error, text, size): the text of `error` in the
/// buffer.
pub fn error_text_to(cpu: &mut Cpu, error: u32, at: u32, size: u32) -> Option<u32> {
    if at == 0 {
        return Some(MMSYSERR_INVALPARAM);
    }
    if size == 0 {
        return Some(MMSYSERR_NOERROR);
    }
    let Some(text) = error_text(error) else {
        return Some(MMSYSERR_BADERRNUM);
    };
    write_text(cpu, at, size, text)?;
    Some(MMSYSERR_NOERROR)
}

/// A function the built-in devices don't do.
fn not_supported(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(MMSYSERR_NOTSUPPORTED)
}

fn returns_false(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(FALSE)
}

crate::state_fields!(State {
    threads,
    queued,
    due,
    last_handle,
    timers,
    midi,
    mci,
    mmio,
    mixer,
    joy,
    wave,
    drivers
} skip { ticking });

#[cfg(test)]
mod tests {
    use super::*;

    /// FFFFh is the mapper, which 3-D Ultra Pinball's sound library asks
    /// for, and an id with a high word is a bad handle for a function that
    /// takes either. The functions that open a device and the aux ones go
    /// by the low word. As on Windows 98 SE
    /// (fixtures/probe-winmm-device-id).
    #[test]
    fn a_device_id_of_ffffh_is_the_mapper() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        let cpu = &mut cpu;
        // Opening a device makes the process's multimedia thread, unless it
        // has one.
        crate::win32::user32::message::tests::process_with_threads(cpu, &[1, 2]);
        let thread = callback::MmThread {
            pid: crate::win32::user32::current_pid(cpu),
            tid: 2,
            ..Default::default()
        };
        cpu.bus.win32.winmm.threads.push(thread);
        let at = 0x2_0000;
        // What the caps functions give, with no place for the answer too,
        // and the message functions.
        for (id, caps, nowhere, message) in [
            (0, 0, 11, 11),
            (1, 2, 11, 11),
            (0xFFFF, 0, 11, 11),
            (MAPPER, 0, 11, 11),
            (0x1_0000, 5, 5, 5),
            (0x1_FFFF, 5, 5, 5),
        ] {
            type Call = fn(&mut Cpu, &[u32]) -> Option<u32>;
            let calls: [Call; 2] = [wave::wave_out_get_dev_caps_a, midi::midi_out_get_dev_caps];
            for call in calls {
                assert_eq!(call(cpu, &[id, at, 52]), Some(caps), "{id:X}");
                assert_eq!(call(cpu, &[id, 0, 52]), Some(nowhere), "{id:X}");
            }
            let volumes: [Call; 2] = [wave::wave_out_get_volume, midi::midi_out_get_volume];
            for call in volumes {
                assert_eq!(call(cpu, &[id, at]), Some(caps), "{id:X}");
                assert_eq!(call(cpu, &[id, 0]), Some(nowhere), "{id:X}");
            }
            assert_eq!(input_get_dev_caps(cpu, &[id, 0, 48]), Some(nowhere));
            let input = if id > 0xFFFF && id != MAPPER { 5 } else { 2 };
            assert_eq!(input_get_dev_caps(cpu, &[id, at, 48]), Some(input));
            // An aux function needs a place whatever the id.
            assert_eq!(mixer::aux_get_dev_caps(cpu, &[id, 0, 48]), Some(11));
            let calls: [Call; 3] = [
                wave::wave_out_message,
                midi::midi_out_message,
                mixer::aux_out_message,
            ];
            for call in calls {
                assert_eq!(call(cpu, &[id, 0x7FF0, 0, 0]), Some(message), "{id:X}");
            }
        }
        // An open device's handle isn't a bad one.
        assert_eq!(midi::midi_out_open(cpu, &[at, MAPPER, 0, 0, 0]), Some(0));
        let handle = cpu.bus.guest_read_32(at);
        let sent = midi::midi_out_message(cpu, &[handle, 0x7FF0, 0, 0]);
        assert_eq!(sent, Some(MMSYSERR_NOTSUPPORTED));
        assert_eq!(midi::midi_out_close(cpu, &[handle]), Some(MMSYSERR_NOERROR));
        // 11025 Hz, 8 bits, mono; WAVE_MAPPED opens the mapper.
        for (i, word) in [0x1_0001, 11025, 11025, 0x8_0001, 0].iter().enumerate() {
            cpu.bus.guest_write_32(at + 0x40 + 4 * i as u32, *word);
        }
        let opened = wave::wave_out_open(cpu, &[at, 0, at + 0x40, 0, 0, 4]);
        assert_eq!(opened, Some(0));
        let handle = cpu.bus.guest_read_32(at);
        let sent = wave::wave_out_message(cpu, &[handle, 0x7FF0, 0, 0]);
        assert_eq!(sent, Some(MMSYSERR_NOTSUPPORTED));
        assert_eq!(wave::wave_out_get_id(cpu, &[handle, at]), Some(0));
        assert_eq!(cpu.bus.guest_read_32(at), MAPPER);
        for id in [0, 0xFFFF, MAPPER, 0x1_0000, 0x1_FFFF] {
            let opened = midi::midi_out_open(cpu, &[at, id, 0, 0, 0]);
            assert_eq!(opened, Some(MMSYSERR_NOERROR), "{id:X}");
            let handle = cpu.bus.guest_read_32(at);
            assert_eq!(midi::midi_out_close(cpu, &[handle]), Some(MMSYSERR_NOERROR));
        }
        assert_eq!(
            mixer::aux_get_volume(cpu, &[0x1_0000, at]),
            Some(MMSYSERR_NOERROR)
        );
        assert_eq!(
            mixer::aux_get_volume(cpu, &[0xFFFF, at]),
            Some(MMSYSERR_BADDEVICEID)
        );
    }

    /// To a caps function the handle of an open device of another kind is
    /// a bad id, where to a volume function it is a bad handle. Once closed
    /// it is a bad handle to both. A MIDI stream's handle has a volume but
    /// no caps and no id. As on Windows 98 SE
    /// (fixtures/probe-winmm-device-id).
    #[test]
    fn the_caps_take_an_open_handle_of_another_kind_for_a_bad_id() {
        type Call = fn(&mut Cpu, &[u32]) -> Option<u32>;
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        let cpu = &mut cpu;
        crate::win32::user32::message::tests::process_with_threads(cpu, &[1, 2]);
        let thread = callback::MmThread {
            pid: crate::win32::user32::current_pid(cpu),
            tid: 2,
            ..Default::default()
        };
        cpu.bus.win32.winmm.threads.push(thread);
        let at = 0x2_0000;
        // 11025 Hz, 8 bits, mono.
        for (i, word) in [0x1_0001, 11025, 11025, 0x8_0001, 0].iter().enumerate() {
            cpu.bus.guest_write_32(at + 0x40 + 4 * i as u32, *word);
        }
        let opened = wave::wave_out_open(cpu, &[at, 0, at + 0x40, 0, 0, 0]);
        assert_eq!(opened, Some(0));
        let wave_out = cpu.bus.guest_read_32(at);
        assert_eq!(midi::midi_out_open(cpu, &[at, 0, 0, 0, 0]), Some(0));
        let midi_out = cpu.bus.guest_read_32(at);
        assert_eq!(mixer::mixer_open(cpu, &[at, 0, 0, 0, 0]), Some(0));
        let mixer = cpu.bus.guest_read_32(at);
        cpu.bus.guest_write_32(at + 4, 0);
        let opened = midi::midi_stream_open(cpu, &[at, at + 4, 1, 0, 0, 0]);
        assert_eq!(opened, Some(0));
        let stream = cpu.bus.guest_read_32(at);
        let handles = [wave_out, midi_out, mixer, stream];
        let wave_caps: Call = wave::wave_out_get_dev_caps_a;
        let midi_caps: Call = midi::midi_out_get_dev_caps;
        let cases = [
            (wave_caps, [0, 2, 2, 2]),
            (midi_caps, [2, 0, 2, 2]),
            (input_get_dev_caps, [2, 2, 2, 2]),
        ];
        for (call, results) in cases {
            for (handle, result) in handles.into_iter().zip(results) {
                assert_eq!(call(cpu, &[handle, at, 48]), Some(result), "{handle:X}");
                assert_eq!(call(cpu, &[handle, 0, 48]), Some(11), "{handle:X}");
            }
        }
        for at in [at, 0] {
            assert_eq!(wave::wave_out_get_volume(cpu, &[midi_out, at]), Some(5));
            assert_eq!(midi::midi_out_get_volume(cpu, &[wave_out, at]), Some(5));
            assert_eq!(midi::midi_out_get_id(cpu, &[stream, at]), Some(5));
        }
        assert_eq!(midi::midi_out_close(cpu, &[midi_out]), Some(0));
        for at in [at, 0] {
            assert_eq!(input_get_dev_caps(cpu, &[midi_out, at, 48]), Some(5));
        }
    }
}
