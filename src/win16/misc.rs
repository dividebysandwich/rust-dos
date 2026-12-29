//! The smaller system modules: KEYBOARD, SOUND, SYSTEM, WIN87EM,
//! TOOLHELP, SHELL, COMMDLG, MMSYSTEM, LZEXPAND, VER, WING and DISPLAY
//! (DDEML has a file of its own, ddeml.rs). Most of their functions go
//! on to the built-in DLL that has them in Win32 (USER32, WINMM,
//! COMDLG32, VERSION); the rest are done here, or answer as Windows 3.1
//! does when there is no such device.

use super::builtin::{Def, register, rust, win32};
use super::global::{HeapItem, HeapPlace};
use super::ldt;
use super::lz;
use super::mcidrv;
use super::notify;
use super::thunk;
use super::user::P_MISC;
use crate::cpu::Cpu;
use crate::dpmi::Context;
use crate::win32::winmm::{joy, midi as wmidi, wave as wwave};

const U: &str = "USER32.DLL";
const K: &str = "KERNEL32.DLL";
const G: &str = "GDI32.DLL";
const MM: &str = "WINMM.DLL";
const SH: &str = "SHELL32.DLL";
const CD: &str = "COMDLG32.DLL";
const V: &str = "VERSION.DLL";

pub static KEYBOARD: Def = Def {
    name: "KEYBOARD",
    file: "KEYBOARD.DRV",
    apis: &[
        win32("ToAscii", 4, "wwppw", U, "ToAscii", b'w'),
        win32("AnsiToOem", 5, "pp", U, "CharToOemA", b'w'),
        win32("OemToAnsi", 6, "pp", U, "OemToCharA", b'w'),
        rust("SetSpeed", 7, "w", minus_one),
        win32("OemKeyScan", 128, "w", U, "OemKeyScan", b'w'),
        win32("VkKeyScan", 129, "w", U, "VkKeyScanA", b'w'),
        win32("GetKeyboardType", 130, "s", U, "GetKeyboardType", b'w'),
        win32("MapVirtualKey", 131, "ww", U, "MapVirtualKeyA", b'w'),
        rust("GetKBCodePage", 132, "", code_page),
        win32("GetKeyNameText", 133, "lps", U, "GetKeyNameTextA", b'w'),
        win32("AnsiToOemBuff", 134, "ppw", U, "CharToOemBuffA", b'w'),
        win32("OemToAnsiBuff", 135, "ppw", U, "OemToCharBuffA", b'w'),
    ],
    library: true,
};

/// SOUND: the PC speaker's voices, which no program gets: OpenSound
/// answers S_SERDVNA, the device is in use.
pub static SOUND: Def = Def {
    name: "SOUND",
    file: "SOUND.DRV",
    apis: &[
        rust("OpenSound", 1, "", minus_one),
        rust("CloseSound", 2, "", zero),
        rust("SetVoiceQueueSize", 3, "ww", zero),
        rust("SetVoiceNote", 4, "wwww", zero),
        rust("SetVoiceAccent", 5, "wwwww", zero),
        rust("SetVoiceEnvelope", 6, "www", zero),
        rust("SetSoundNoise", 7, "ww", zero),
        rust("SetVoiceSound", 8, "wlw", zero),
        rust("StartSound", 9, "", zero),
        rust("StopSound", 10, "", zero),
        rust("WaitSoundState", 11, "w", zero),
        rust("SyncAllVoices", 12, "", zero),
        rust("CountVoiceNotes", 13, "w", zero),
    ],
    library: true,
};

pub static SYSTEM: Def = Def {
    name: "SYSTEM",
    file: "SYSTEM.DRV",
    apis: &[
        rust("InquireSystem", 1, "ww", inquire_system),
        rust("CreateSystemTimer", 2, "wS", zero),
        rust("KillSystemTimer", 3, "w", zero),
        rust("EnableSystemTimers", 4, "", zero),
        rust("DisableSystemTimers", 5, "", zero),
        win32("GetSystemMSecCount", 6, "", K, "GetTickCount", b'w'),
        rust("Get80x87SaveSize", 7, "", fpu_save_size),
        rust("Save80x87State", 8, "p", zero),
        rust("Restore80x87State", 9, "p", zero),
        rust("A20_Proc", 20, "w", zero),
    ],
    library: true,
};

/// WIN87EM: the coprocessor emulator's interface. The processor has a
/// coprocessor, so there is no instruction to emulate; `fp_math` has
/// __fpMath's functions.
pub static WIN87EM: Def = Def {
    name: "WIN87EM",
    file: "WIN87EM.DLL",
    apis: &[
        register("__fpMath", 1, fp_math),
        rust("__Win87EmInfo", 3, "pw", zero),
        rust("__Win87EmRestore", 4, "pw", zero),
        rust("__Win87EmSave", 5, "pw", zero),
    ],
    library: true,
};

pub static TOOLHELP: Def = Def {
    name: "TOOLHELP",
    file: "TOOLHELP.DLL",
    apis: &[
        rust("GlobalHandleToSel", 50, "w", global_handle_to_sel),
        rust("GlobalFirst", 51, "pw", global_first),
        rust("GlobalNext", 52, "pw", global_next),
        rust("GlobalInfo", 53, "p", global_info),
        rust("GlobalEntryHandle", 54, "pw", global_entry_handle),
        rust("GlobalEntryModule", 55, "pww", global_entry_module),
        rust("LocalInfo", 56, "pw", local_info),
        rust("LocalFirst", 57, "pw", local_first),
        rust("LocalNext", 58, "p", local_next),
        rust("ModuleFirst", 59, "p", module_first),
        rust("ModuleNext", 60, "p", module_next),
        rust("ModuleFindName", 61, "pp", module_find_name),
        rust("ModuleFindHandle", 62, "pw", module_find_handle),
        rust("TaskFirst", 63, "p", task_first),
        rust("TaskNext", 64, "p", task_next),
        rust("TaskFindHandle", 65, "pw", task_find_handle),
        rust("StackTraceFirst", 66, "pw", zero),
        rust("StackTraceCSIPFirst", 67, "pwwww", zero),
        rust("StackTraceNext", 68, "p", zero),
        rust("SystemHeapInfo", 71, "p", system_heap_info),
        rust("MemManInfo", 72, "p", mem_man_info),
        rust("NotifyRegister", 73, "wSw", notify::notify_register),
        rust("NotifyUnregister", 74, "w", notify::notify_unregister),
        rust("InterruptRegister", 75, "wS", one),
        rust("InterruptUnRegister", 76, "w", one),
        rust("TerminateApp", 77, "ww", zero),
        rust("MemoryRead", 78, "wlpl", memory_read),
        rust("MemoryWrite", 79, "wlpl", memory_write),
        rust("TimerCount", 80, "p", timer_count),
    ],
    library: true,
};

pub static SHELL: Def = Def {
    name: "SHELL",
    file: "SHELL.DLL",
    apis: &[
        rust("RegOpenKey", 1, "lpp", super::kernel::reg_open_key),
        rust("RegCreateKey", 2, "lpp", super::kernel::reg_create_key),
        rust("RegCloseKey", 3, "l", super::kernel::reg_close_key),
        rust("RegDeleteKey", 4, "lp", super::kernel::reg_delete_key),
        rust("RegSetValue", 5, "lplpl", super::kernel::reg_set_value),
        rust("RegQueryValue", 6, "lppp", super::kernel::reg_query_value),
        rust("RegEnumKey", 7, "llpl", super::kernel::reg_enum_key),
        win32("DragAcceptFiles", 9, "ww", SH, "DragAcceptFiles", b'w'),
        win32("DragQueryFile", 11, "wspw", SH, "DragQueryFileA", b'w'),
        win32("DragFinish", 12, "w", SH, "DragFinish", b'w'),
        win32("DragQueryPoint", 13, "wP", SH, "DragQueryPoint", b'b'),
        rust("ShellExecute", 20, "wpppps", shell_execute),
        win32("FindExecutable", 21, "ppp", SH, "FindExecutableA", b'w'),
        win32("ShellAbout", 22, "wppi", SH, "ShellAboutA", b'b'),
        // The index -1 (FFFFh) asks for the count: it stays -1.
        win32("ExtractIcon", 34, "nps", SH, "ExtractIconA", b'i'),
        rust("RegisterShellHook", 102, "ww", zero),
        rust("DriveType", 262, "l", drive_type),
    ],
    library: true,
};

pub static COMMDLG: Def = Def {
    name: "COMMDLG",
    file: "COMMDLG.DLL",
    apis: &[
        rust("GetOpenFileName", 1, "p", get_open_file_name),
        rust("GetSaveFileName", 2, "p", get_save_file_name),
        rust("ChooseColor", 5, "p", choose_color),
        rust("FindText", 11, "p", no_dialog),
        rust("ReplaceText", 12, "p", no_dialog),
        win32("ChooseFont", 15, "l", CD, "ChooseFont16", b'b'),
        win32("PrintDlg", 20, "p", CD, "PrintDlg16", b'b'),
        win32(
            "CommDlgExtendedError",
            26,
            "",
            CD,
            "CommDlgExtendedError",
            b'd',
        ),
        win32("GetFileTitle", 27, "ppw", CD, "GetFileTitleA", b'w'),
    ],
    library: true,
};

pub static MMSYSTEM: Def = Def {
    name: "MMSYSTEM",
    file: "MMSYSTEM.DLL",
    apis: &[
        win32("sndPlaySound", 2, "pw", MM, "sndPlaySoundA", b'b'),
        rust("PlaySound", 3, "pwl", play_sound),
        rust("mmsystemGetVersion", 5, "", mmsystem_version),
        win32("joyGetNumDevs", 101, "", MM, "joyGetNumDevs", b'w'),
        rust("joyGetDevCaps", 102, "wpw", joy_get_dev_caps),
        rust("joyGetPos", 103, "wp", joy_get_pos),
        rust("joyGetThreshold", 104, "wp", joy_get_threshold),
        win32("joyReleaseCapture", 105, "w", MM, "joyReleaseCapture", b'w'),
        win32("joySetCapture", 106, "wwww", MM, "joySetCapture", b'w'),
        win32("joySetThreshold", 107, "ww", MM, "joySetThreshold", b'w'),
        rust("joySetCalibration", 109, "w", joy_unplugged),
        win32("midiOutGetNumDevs", 201, "", MM, "midiOutGetNumDevs", b'w'),
        rust("midiOutGetDevCaps", 202, "wpw", midi_out_get_dev_caps),
        rust("midiOutOpen", 204, "pwlll", midi_out_open),
        rust("midiOutClose", 205, "w", midi_out_close),
        win32("midiOutShortMsg", 208, "wl", MM, "midiOutShortMsg", b'w'),
        rust("midiOutReset", 210, "w", midi_out_reset),
        win32("auxGetNumDevs", 350, "", MM, "auxGetNumDevs", b'w'),
        win32("waveOutGetNumDevs", 401, "", MM, "waveOutGetNumDevs", b'w'),
        rust("waveOutGetDevCaps", 402, "wpw", wave_out_get_dev_caps),
        win32(
            "waveOutGetErrorText",
            403,
            "wpw",
            MM,
            "waveOutGetErrorTextA",
            b'w',
        ),
        rust("waveOutOpen", 404, "pwplll", wave_out_open),
        rust("waveOutClose", 405, "w", wave_out_close),
        rust("waveOutPrepareHeader", 406, "wSw", wave_out_prepare_header),
        rust(
            "waveOutUnprepareHeader",
            407,
            "wSw",
            wave_out_unprepare_header,
        ),
        rust("waveOutWrite", 408, "wSw", wave_out_write),
        win32("waveOutPause", 409, "w", MM, "waveOutPause", b'w'),
        win32("waveOutRestart", 410, "w", MM, "waveOutRestart", b'w'),
        rust("waveOutReset", 411, "w", wave_out_reset),
        rust("waveOutGetPosition", 412, "wpw", wave_out_get_position),
        rust("waveOutGetVolume", 415, "wp", wave_out_get_volume),
        rust("waveOutSetVolume", 416, "wl", wave_out_set_volume),
        win32("waveOutBreakLoop", 419, "w", MM, "waveOutBreakLoop", b'w'),
        rust("timeGetSystemTime", 601, "pw", time_get_system_time),
        rust("timeSetEvent", 602, "wwSlw", time_set_event),
        win32("timeKillEvent", 603, "w", MM, "timeKillEvent", b'w'),
        rust("timeGetDevCaps", 604, "pw", time_get_dev_caps),
        win32("timeBeginPeriod", 605, "w", MM, "timeBeginPeriod", b'w'),
        win32("timeEndPeriod", 606, "w", MM, "timeEndPeriod", b'w'),
        win32("timeGetTime", 607, "", MM, "timeGetTime", b'w'),
        rust("mmioOpen", 1210, "pSl", mmio_open),
        rust("mmioClose", 1211, "ww", mmio_close),
        win32("mmioRead", 1212, "wpl", MM, "mmioRead", b'w'),
        win32("mmioWrite", 1213, "wpl", MM, "mmioWrite", b'w'),
        win32("mmioSeek", 1214, "wlw", MM, "mmioSeek", b'w'),
        rust("mmioGetInfo", 1215, "wSw", mmio_get_info),
        rust("mmioSetInfo", 1216, "wSw", mmio_set_info),
        rust("mmioSetBuffer", 1217, "wSlw", mmio_set_buffer),
        win32("mmioFlush", 1218, "ww", MM, "mmioFlush", b'w'),
        rust("mmioAdvance", 1219, "wSw", mmio_advance),
        win32(
            "mmioStringToFOURCC",
            1220,
            "pw",
            MM,
            "mmioStringToFOURCCA",
            b'w',
        ),
        win32("mmioDescend", 1223, "wppw", MM, "mmioDescend", b'w'),
        win32("mmioAscend", 1224, "wpw", MM, "mmioAscend", b'w'),
        win32("mmioCreateChunk", 1225, "wpw", MM, "mmioCreateChunk", b'w'),
        rust("mciSendCommand", 701, "wwll", mci_send_command),
        win32("mciSendString", 702, "ppww", MM, "mciSendStringA", b'w'),
        win32("mciGetDeviceID", 703, "p", MM, "mciGetDeviceIDA", b'w'),
        win32(
            "mciGetErrorString",
            706,
            "lpw",
            MM,
            "mciGetErrorStringA",
            b'b',
        ),
        // Saved states keep the stubs in this order: new functions go
        // after the others (src/win32/stub_tables.rs).
        rust("midiOutGetVolume", 211, "wp", midi_out_get_volume),
        rust("midiOutSetVolume", 212, "wl", midi_out_set_volume),
        rust("midiOutGetID", 215, "wp", midi_out_get_id),
        rust("auxGetDevCaps", 351, "wpw", aux_get_dev_caps),
        rust("auxGetVolume", 352, "wp", aux_get_volume),
        rust("auxSetVolume", 353, "wl", aux_set_volume),
        rust("waveOutGetID", 420, "wp", wave_out_get_id),
        win32(
            "midiOutGetErrorText",
            203,
            "wpw",
            MM,
            "midiOutGetErrorTextA",
            b'w',
        ),
        rust("midiOutPrepareHeader", 206, "wSw", midi_out_prepare_header),
        rust(
            "midiOutUnprepareHeader",
            207,
            "wSw",
            midi_out_unprepare_header,
        ),
        rust("midiOutLongMsg", 209, "wSw", midi_out_long_msg),
        win32(
            "midiOutCachePatches",
            213,
            "wwpw",
            MM,
            "midiOutCachePatches",
            b'w',
        ),
        win32(
            "midiOutCacheDrumPatches",
            214,
            "wwpw",
            MM,
            "midiOutCacheDrumPatches",
            b'w',
        ),
        // waveIn: there is no input device, as WINMM has it.
        win32("waveInGetNumDevs", 501, "", MM, "waveInGetNumDevs", b'w'),
        rust("waveInGetDevCaps", 502, "wpw", wave_in_get_dev_caps),
        win32(
            "waveInGetErrorText",
            503,
            "wpw",
            MM,
            "waveInGetErrorTextA",
            b'w',
        ),
        rust("waveInOpen", 504, "pwplll", wwave::wave_in_bad_device),
        rust("waveInClose", 505, "w", wwave::wave_in_bad_handle),
        rust("waveInPrepareHeader", 506, "wSw", wwave::wave_in_bad_handle),
        rust(
            "waveInUnprepareHeader",
            507,
            "wSw",
            wwave::wave_in_bad_handle,
        ),
        rust("waveInAddBuffer", 508, "wSw", wwave::wave_in_bad_handle),
        rust("waveInStart", 509, "w", wwave::wave_in_bad_handle),
        rust("waveInStop", 510, "w", wwave::wave_in_bad_handle),
        rust("waveInReset", 511, "w", wwave::wave_in_bad_handle),
        rust("waveInGetPosition", 512, "wpw", wwave::wave_in_bad_handle),
        rust("waveInGetID", 513, "wp", wwave::wave_in_bad_handle),
        rust("waveInMessage", 514, "wwll", wwave::wave_in_bad_handle),
        // midiIn: there is no input device either.
        win32("midiInGetNumDevs", 301, "", MM, "midiInGetNumDevs", b'w'),
        rust("midiInGetDevCaps", 302, "wpw", wmidi::midi_in_bad_device),
        win32(
            "midiInGetErrorText",
            303,
            "wpw",
            MM,
            "midiInGetErrorTextA",
            b'w',
        ),
        rust("midiInOpen", 304, "pwlll", wmidi::midi_in_bad_device),
        rust("midiInClose", 305, "w", wmidi::midi_in_bad_handle),
        rust("midiInPrepareHeader", 306, "wSw", wmidi::midi_in_bad_handle),
        rust(
            "midiInUnprepareHeader",
            307,
            "wSw",
            wmidi::midi_in_bad_handle,
        ),
        rust("midiInAddBuffer", 308, "wSw", wmidi::midi_in_bad_handle),
        rust("midiInStart", 309, "w", wmidi::midi_in_bad_handle),
        rust("midiInStop", 310, "w", wmidi::midi_in_bad_handle),
        rust("midiInReset", 311, "w", wmidi::midi_in_bad_handle),
        rust("midiInGetID", 312, "wp", wmidi::midi_in_bad_handle),
        rust("midiInMessage", 313, "wwll", wmidi::midi_in_bad_handle),
        rust(
            "OutputDebugStr",
            30,
            "p",
            super::kernel::output_debug_string,
        ),
        rust("mmioInstallIOProc", 1221, "lll", mmio_install_io_proc),
        win32("mmioSendMessage", 1222, "wwll", MM, "mmioSendMessage", b'w'),
        // No device has a pitch or playback rate control, as in WINMM,
        // but programs look the functions up: Authorware's runtime
        // stops at start when one is missing.
        win32("waveOutGetPitch", 413, "wp", MM, "waveOutGetPitch", b'w'),
        win32("waveOutSetPitch", 414, "wl", MM, "waveOutSetPitch", b'w'),
        win32(
            "waveOutGetPlaybackRate",
            417,
            "wp",
            MM,
            "waveOutGetPlaybackRate",
            b'w',
        ),
        win32(
            "waveOutSetPlaybackRate",
            418,
            "wl",
            MM,
            "waveOutSetPlaybackRate",
            b'w',
        ),
        // For the installable MCI drivers (mcidrv.rs).
        rust("mciSetDriverData", 707, "wl", mcidrv::mci_set_driver_data),
        rust("mciGetDriverData", 708, "w", mcidrv::mci_get_driver_data),
        rust("mciDriverYield", 710, "w", mcidrv::mci_driver_yield),
        rust("mciDriverNotify", 711, "www", mcidrv::mci_driver_notify),
        rust("DrvDefDriverProc", 1104, "lwwll", def_driver_proc),
        // Visual Basic programs declare it: Dare to Dream plays its music
        // with it.
        win32("mciExecute", 712, "p", MM, "mciExecute", b'w'),
        // For QuickTime for Windows' MCI driver, MCIQTW.DRV: Critical Path.
        rust("DriverCallback", 31, "lwwwlll", driver_callback),
        rust(
            "mciLoadCommandResource",
            705,
            "wrw",
            mci_load_command_resource,
        ),
        rust(
            "mciFreeCommandResource",
            713,
            "w",
            mci_free_command_resource,
        ),
    ],
    library: true,
};

/// DefDriverProc(id, driver, message, p1, p2), USER's and MMSYSTEM's
/// DrvDefDriverProc: WINMM's answers.
pub(super) fn def_driver_proc(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    crate::win32::winmm::driver::def_driver_proc(cpu, args)
}

/// LZEXPAND: compressed files read expanded (lz.rs).
pub static LZEXPAND: Def = Def {
    name: "LZEXPAND",
    file: "LZEXPAND.DLL",
    apis: &[
        rust("LZCopy", 1, "ww", lz::lz_copy),
        rust("LZOpenFile", 2, "ppw", lz::lz_open_file),
        rust("LZInit", 3, "w", lz::lz_init),
        rust("LZSeek", 4, "wlw", lz::lz_seek),
        rust("LZRead", 5, "wpw", lz::lz_read),
        rust("LZClose", 6, "w", lz::lz_close),
        rust("LZStart", 7, "", one),
        rust("CopyLZFile", 8, "ww", lz::lz_copy),
        rust("LZDone", 9, "", zero),
        rust("GetExpandedName", 10, "pp", lz::get_expanded_name),
    ],
    library: true,
};

pub static VER: Def = Def {
    name: "VER",
    file: "VER.DLL",
    apis: &[
        win32(
            "GetFileVersionInfoSize",
            6,
            "pp",
            V,
            "GetFileVersionInfoSizeA",
            b'w',
        ),
        win32(
            "GetFileVersionInfo",
            7,
            "pllp",
            V,
            "GetFileVersionInfoA",
            b'b',
        ),
        rust("VerFindFile", 8, "wppppppp", crate::win32::ver_find_file16),
        win32("VerInstallFile", 9, "wppppppp", V, "VerInstallFileA", b'w'),
        win32("VerLanguageName", 10, "wpw", V, "VerLanguageNameA", b'w'),
        rust("VerQueryValue", 11, "Sppp", ver_query_value),
    ],
    library: true,
};

pub static WING: Def = Def {
    name: "WING",
    file: "WING.DLL",
    apis: &[
        rust("WinGCreateDC", 1001, "", wing_create_dc),
        rust(
            "WinGRecommendDIBFormat",
            1002,
            "p",
            wing_recommend_dib_format,
        ),
        rust("WinGCreateBitmap", 1003, "wpp", wing_create_bitmap),
        rust("WinGGetDIBPointer", 1004, "wp", wing_get_dib_pointer),
        win32(
            "WinGGetDIBColorTable",
            1005,
            "wwwp",
            G,
            "GetDIBColorTable",
            b'w',
        ),
        win32(
            "WinGSetDIBColorTable",
            1006,
            "wwwp",
            G,
            "SetDIBColorTable",
            b'w',
        ),
        rust("WinGCreateHalfTonePalette", 1007, "", wing_halftone_palette),
        rust("WinGCreateHalfToneBrush", 1008, "wlw", wing_halftone_brush),
        rust("WinGStretchBlt", 1009, "wsssswssss", wing_stretch_blt),
        rust("WinGBitBlt", 1010, "wsssswss", wing_bit_blt),
    ],
    library: true,
};

/// DISPLAY: the display driver, which programs import for its resources
/// (the system's cursors and icons) more than its functions.
pub static DISPLAY: Def = Def {
    name: "DISPLAY",
    file: "DISPLAY.DRV",
    apis: &[],
    library: true,
};

fn zero(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(0)
}

fn one(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(1)
}

fn minus_one(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(0xFFFF)
}

/// GetKBCodePage: the system's OEM code page, as the 32-bit one says.
fn code_page(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(crate::win32::nls::oem(cpu).number())
}

fn r16(cpu: &Cpu, at: u32) -> u32 {
    super::read_16(cpu, at) as u32
}

fn r32(cpu: &Cpu, at: u32) -> u32 {
    super::read_32(cpu, at)
}

fn w32(cpu: &mut Cpu, at: u32, value: u32) {
    cpu.bus.guest_write_32(at, value);
}

/// The address of the built-in DLL `dll`'s function `name`.
fn api(cpu: &Cpu, dll: &str, name: &str) -> u32 {
    super::builtin::win32_address(cpu, dll, name).unwrap_or_else(|| panic!("{} has no {}", dll, name))
}

/// Go on to `dll`'s `name` with `args`, the 32-bit stack below `top`,
/// `post` seeing to what it returns with `data` when there is any.
fn go_at(
    cpu: &mut Cpu,
    top: u32,
    dll: &str,
    name: &str,
    args: &[u32],
    data: Vec<u32>,
) -> Option<u32> {
    let ctx = Context::of(cpu);
    let post = if data.is_empty() {
        thunk::POST_PLAIN
    } else {
        thunk::POST_USER
    };
    let target = api(cpu, dll, name);
    thunk::enter32_at(cpu, ctx, top, target, args, post, data);
    None
}

pub(super) fn go(
    cpu: &mut Cpu,
    dll: &str,
    name: &str,
    args: &[u32],
    data: Vec<u32>,
) -> Option<u32> {
    let top = thunk::scratch32(cpu, 0);
    go_at(cpu, top, dll, name, args, data)
}

/// What `post` does: `data[0]`.
const P_OFN: u32 = P_MISC;
const P_COLOR: u32 = P_MISC + 1;
const P_TIMER: u32 = P_MISC + 2;
const P_WAVE_CAPS: u32 = P_MISC + 3;
const P_WAVE_OPEN: u32 = P_MISC + 4;
const P_UNPREPARE: u32 = P_MISC + 5;
const P_MMTIME: u32 = P_MISC + 6;
const P_WING_BITMAP: u32 = P_MISC + 7;
const P_SEGPTR: u32 = P_MISC + 8;
const P_MCI: u32 = P_MISC + 9;
const P_CALLS: u32 = P_MISC + 10;
const P_UINT: u32 = P_MISC + 11;
const P_DWORD: u32 = P_MISC + 12;
const P_AUX_CAPS: u32 = P_MISC + 13;
const P_MIDI_OPEN: u32 = P_MISC + 14;
const P_MIDI_CAPS: u32 = P_MISC + 15;
const P_HEADER: u32 = P_MISC + 16;
const P_HEADER_CALLS: u32 = P_MISC + 17;
const P_DEVICE: u32 = P_MISC + 18;
const P_JOY_CAPS: u32 = P_MISC + 19;
const P_JOY_INFO: u32 = P_MISC + 20;

/// The size of Windows 3.1's MMTIME: wType and a union of 6 bytes, its
/// SMPTE time being hour, minute, second, frame, fps and a pad byte
/// (Win32's has two, and a DWORD wType).
const MMTIME16_SIZE: u32 = 8;
/// MMTIME's kinds whose union is SMPTE time; the others are a DWORD.
const TIME_SMPTE: u32 = 8;
/// What a short structure gets from the wave functions, and from
/// timeGetDevCaps.
const MMSYSERR_INVALPARAM: u32 = 11;
const TIMERR_NOCANDO: u32 = 97;

/// What a caps or volume function gives a 16-bit program for WINMM's
/// `value`: a number that names no device is a bad id, a closed handle too,
/// where WINMM calls that a bad handle ("closed wave=2" in
/// fixtures/probe-winmm-device-id/results16-win98se-86box.txt).
fn device_result(value: u32) -> u32 {
    if value == MMSYSERR_INVALHANDLE {
        MMSYSERR_BADDEVICEID
    } else {
        value
    }
}

/// A 32-bit function returned `value`: what 16-bit code gets, None
/// when 16-bit code is called before the function returns (`ctx`).
pub fn post(cpu: &mut Cpu, value: u32, data: &[u32], ctx: &mut Context) -> Option<u32> {
    let d = |i: usize| data.get(i).copied().unwrap_or(0);
    match d(0) {
        P_OFN => {
            let (ofn, ofn16) = (d(1), d(2));
            // nFilterIndex, Flags, nFileOffset and nFileExtension.
            let index = r32(cpu, ofn + 24);
            super::write_32(cpu, ofn16 + 20, index);
            let flags = r32(cpu, ofn + 52) & !HOOK_FLAGS | d(3);
            super::write_32(cpu, ofn16 + 48, flags);
            let offsets = r32(cpu, ofn + 56);
            super::write_32(cpu, ofn16 + 52, offsets);
            Some((value != 0) as u32)
        }
        P_COLOR => {
            let rgb = r32(cpu, d(1) + 12);
            super::write_32(cpu, d(2) + 8, rgb);
            Some((value != 0) as u32)
        }
        P_TIMER => {
            // TIMERINFO: its size, then the milliseconds since Windows
            // started and since the virtual machine did.
            super::write_32(cpu, d(1) + 4, value);
            super::write_32(cpu, d(1) + 8, value);
            Some(1)
        }
        P_WAVE_CAPS => {
            if value == 0 {
                wave_caps16(cpu, d(1), d(2), d(3));
            }
            Some(device_result(value))
        }
        P_WAVE_OPEN | P_MIDI_OPEN => {
            if value == 0 && d(2) != 0 {
                let handle = r32(cpu, d(1));
                super::write_16(cpu, d(2), handle as u16);
                if d(3) != 0 {
                    let tid = super::task(cpu).tid;
                    if d(0) == P_WAVE_OPEN {
                        wwave::call16_on(cpu, handle, tid, d(3));
                    } else {
                        wmidi::call16_on(cpu, handle, tid, d(3));
                    }
                }
            }
            return_after_calls(cpu, value, ctx)
        }
        P_CALLS => return_after_calls(cpu, value, ctx),
        P_UINT => {
            // A UINT the 32-bit function wrote at d(1), as Windows 3.1's
            // 16-bit one at d(2); nothing when it failed.
            if value == 0 {
                let v = r32(cpu, d(1));
                super::write_16(cpu, d(2), v as u16);
            }
            Some(value)
        }
        P_DWORD => {
            if value == 0 {
                let v = r32(cpu, d(1));
                super::write_32(cpu, d(2), v);
            }
            Some(device_result(value))
        }
        P_DEVICE => Some(device_result(value)),
        P_JOY_CAPS => {
            if value == 0 {
                joy_caps16(cpu, d(1), d(2), d(3));
            }
            Some(value)
        }
        P_JOY_INFO => {
            // JOYINFO's three axes and buttons as 16-bit UINTs; nothing
            // when it failed.
            if value == 0 {
                for i in 0..4 {
                    let v = r32(cpu, d(1) + 4 * i);
                    super::write_16(cpu, d(2) + 2 * i, v as u16);
                }
            }
            Some(value)
        }
        P_AUX_CAPS => {
            if value == 0 {
                aux_caps16(cpu, d(1), d(2), d(3));
            }
            Some(device_result(value))
        }
        P_MIDI_CAPS => {
            if value == 0 {
                midi_caps16(cpu, d(1), d(2), d(3));
            }
            Some(device_result(value))
        }
        P_UNPREPARE => {
            if value == 0 || d(2) != 0 {
                unprepared(cpu, d(1));
            }
            Some(value)
        }
        P_HEADER | P_HEADER_CALLS => {
            // A header kept for this call alone goes again when WINMM
            // refused it (`program_header`).
            if value != 0 && d(2) != 0 {
                unprepared(cpu, d(1));
            }
            if d(0) == P_HEADER_CALLS {
                return_after_calls(cpu, value, ctx)
            } else {
                Some(value)
            }
        }
        P_MMTIME => {
            if value == 0 {
                mmtime16(cpu, d(1), d(2));
            }
            Some(value)
        }
        P_WING_BITMAP => Some(wing_bitmap_made(cpu, value, d(1))),
        P_MCI => {
            if value == 0 || d(3) == wmci::MCI_OPEN {
                mci_returned(cpu, d(1), d(2), d(3));
            }
            // A status's answer, copied to the program's block, and the
            // error code in DX:AX as it is: WINMM's function already
            // said whether an idle proof goes through the command.
            if d(3) == wmci::MCI_STATUS {
                crate::idle::pure_call(cpu, None);
                crate::idle::reads_arguments(cpu);
                crate::idle::reads_also(cpu, d(1) + 4, 4);
                crate::idle::resumed16(cpu, true);
            }
            Some(value)
        }
        P_SEGPTR => {
            // VerQueryValue: the pointer it wrote at d(1), flat, as a
            // 16:16 one into the block at d(2) (flat) and d(3) (16:16).
            if value != 0 {
                let flat = r32(cpu, d(1));
                let segptr = d(3).wrapping_add(flat.wrapping_sub(d(2)));
                super::write_32(cpu, d(4), segptr);
                let len = r32(cpu, d(1) + 4);
                super::write_16(cpu, d(5), len as u16);
            }
            Some((value != 0) as u32)
        }
        _ => Some(value),
    }
}

// SYSTEM, WIN87EM, TOOLHELP.

fn inquire_system(_: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(match args[0] {
        // The timer's period in microseconds.
        0 => 54925,
        // The drive's kind: A: and B: removable, the others fixed.
        1 => {
            if args[1] < 2 {
                2
            } else {
                3
            }
        }
        // Whether the system has a coprocessor... and the rest.
        _ => 1,
    })
}

fn fpu_save_size(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(94)
}

/// The control word __fpMath's start and reset give a program.
const EM_CONTROL: u16 = 0x1332;
/// The control word's bits that WIN87EM clears before it loads one: invalid
/// operations and denormal operands stay unmasked, whatever the program
/// asks for, and so do two reserved bits. Function 5 still answers what the
/// program set.
const EM_KEPT: u16 = 0x00C3;
/// The control word's bits the coprocessor keeps, and the one that reads
/// as 1 whatever was loaded.
const CONTROL_BITS: u16 = 0x1F3F;
const CONTROL_ONE: u16 = 0x0040;
/// The control word's rounding control.
const ROUNDING: u16 = 0x0C00;

/// The W32 version whose saves have the control word given to WIN87EM
/// (`State::em_control`).
pub const EM_CONTROL_SAVED: u16 = 220;

/// Give the coprocessor `control` as WIN87EM does: what it loaded.
fn em_control(cpu: &mut Cpu, control: u16) -> u16 {
    let loaded = control & !EM_KEPT;
    cpu.fpu_control = loaded & CONTROL_BITS | CONTROL_ONE;
    *cpu.bus.win32.win16.em_control = Some(control);
    loaded
}

/// FRNDINT under the control word `control`, with a stack fault for an
/// empty register.
fn round_top(cpu: &mut Cpu, control: u16) {
    use crate::cpu::{FPU_TAG_VALID, FpuFlags};
    let empty = cpu.fpu_is_empty(0);
    let before = std::mem::replace(&mut cpu.fpu_control, control);
    crate::instructions::fpu::arithmetic::frndint(cpu);
    cpu.fpu_control = before;
    if empty {
        cpu.fpu_tags[cpu.fpu_top] = FPU_TAG_VALID;
        cpu.set_fpu_flag(FpuFlags::IE | FpuFlags::SF, true);
    }
}

/// __fpMath: the function in BX, as Windows 98 SE's WIN87EM does it with
/// a coprocessor (fixtures/probe-win16-win87em). BX comes back changed, CF
/// is set by the reset and the end alone, and the registers that nothing is
/// said of are the caller's. (Windows leaves other values in CX after most,
/// and in DX after the start.) Visual Basic's `Int` is function
/// 6 with AX=0400h.
///
/// Function 3 sets the program's handler of floating-point errors, which
/// isn't called: the x87 raises no unmasked exceptions (#914).
fn fp_math(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    use crate::cpu::{CpuFlags, FpuFlags};
    use crate::instructions::fpu::control::fninit;
    let function = cpu.bx();
    let argument = cpu.ax();
    let nearest = cpu.fpu_control & !ROUNDING;
    let rounding = nearest | (argument & ROUNDING);
    cpu.set_cpu_flag(CpuFlags::CF, matches!(function, 1 | 2));
    match function {
        // Start, reset and end: an empty stack and the default control
        // word.
        0..=2 => {
            fninit(cpu);
            em_control(cpu, EM_CONTROL);
            cpu.set_ax(0);
        }
        // Set the error handler DX:AX. DX comes back with the AX given.
        // (Windows leaves something else in AX, which isn't known.)
        3 => cpu.set_dx(argument),
        // Set the control word: AX comes back without the bits kept.
        4 => {
            let loaded = em_control(cpu, argument);
            cpu.set_ax(loaded);
        }
        // The control word that a program set last, whichever task it was.
        5 => {
            let set = *cpu.bus.win32.win16.em_control;
            cpu.set_ax(set.unwrap_or(EM_CONTROL));
        }
        // Round the top of the stack to an integer, by AX's rounding
        // control.
        6 => {
            round_top(cpu, rounding);
            cpu.set_ax(rounding);
            cpu.set_cx(nearest);
        }
        // Pop the top of the stack to a long in DX:AX, rounded in the
        // same way. 80000000h, with IE and no PE, is what a long doesn't
        // hold where the control word masks invalid operations. Where it
        // doesn't, as after the start, it isn't measured (#914).
        7 => {
            let before = cpu.get_fpu_flags();
            round_top(cpu, rounding);
            let n = cpu.fpu_get_f64(0);
            let long = if n >= i32::MIN as f64 && n <= i32::MAX as f64 {
                n as i32
            } else {
                let fault = cpu.get_fpu_flags() & FpuFlags::SF;
                cpu.set_fpu_flags(before | fault | FpuFlags::IE);
                cpu.set_fpu_flag(FpuFlags::C1, false);
                i32::MIN
            };
            cpu.fpu_drop();
            cpu.set_ax(long as u16);
            cpu.set_dx((long >> 16) as u16);
            cpu.set_cx(nearest);
        }
        // How many values the coprocessor's stack holds.
        10 => {
            let values = (0..8).filter(|&i| !cpu.fpu_is_empty(i)).count() as u16;
            cpu.set_ax(values);
            cpu.set_cx(0);
            cpu.set_dx(values);
        }
        // Whether there is a coprocessor.
        11 => cpu.set_ax(1),
        // 8, 9 and what is past 11, which the probe doesn't call.
        _ => return Some(0),
    }
    // What the dispatch leaves in BX.
    cpu.set_bx(if function == 10 { 12 } else { 2 * function });
    None
}

fn global_handle_to_sel(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    crate::win32::shims::win31::gdi_heap::reached(cpu, args[0] as u16);
    Some(super::global::handle_to_sel(args[0] as u16) as u32)
}

/// GlobalFirst's and GlobalNext's flags: every block and free piece, the
/// blocks of the LRU list, or the free pieces.
const GLOBAL_ALL: u32 = 0;
const GLOBAL_LRU: u32 = 1;
const GLOBAL_FREE: u32 = 2;

/// GLOBALENTRY's size, which its dwSize must be, and its wFlags' bit
/// for a block a task owns. The low byte of wFlags is KERNEL's flags of
/// the block.
const GLOBALENTRY_SIZE: u32 = 36;
const GF_PDB_OWNER: u16 = 0x0100;

/// Whether `place` is on the list GlobalFirst's `flags` walk.
fn on_list(place: &HeapPlace, flags: u32) -> bool {
    match flags {
        GLOBAL_ALL => true,
        GLOBAL_LRU => place.lru,
        GLOBAL_FREE => place.is_free(),
        _ => false,
    }
}

/// Whether `at` is a GLOBALENTRY whose dwSize is set, as TOOLHELP checks
/// before it writes one.
fn global_entry_at(cpu: &Cpu, at: u32) -> bool {
    at != 0 && super::read_32(cpu, at) == GLOBALENTRY_SIZE
}

/// Fill the GLOBALENTRY at `at` with `item`. dwNext is the address of
/// the item after it in the heap (`places`), and dwNextAlt that of the
/// item after it on the LRU or free list it is on, 0 at a list's end
/// and for a discarded block, which isn't in the heap; GlobalNext goes
/// on from there.
fn fill_global_entry(cpu: &mut Cpu, at: u32, places: &[HeapPlace], item: &HeapItem) {
    let after = |list: Option<u32>| {
        if item.address == 0 {
            return 0;
        }
        places
            .iter()
            .find(|p| p.address > item.address && list.is_none_or(|f| on_list(p, f)))
            .map_or(0, |p| p.address)
    };
    let alt = if item.lru {
        Some(GLOBAL_LRU)
    } else if item.kind == super::global::GT_FREE {
        Some(GLOBAL_FREE)
    } else {
        None
    };
    let next = after(None);
    let next_alt = alt.map_or(0, |f| after(Some(f)));
    super::write_32(cpu, at + 4, item.address);
    super::write_32(cpu, at + 8, item.size);
    let words = [
        item.handle,
        item.lock,
        item.page_lock,
        item.flags as u16 | if item.pdb_owner { GF_PDB_OWNER } else { 0 },
        item.heap_present as u16,
        item.owner,
        item.kind,
        item.data,
    ];
    for (i, w) in words.into_iter().enumerate() {
        super::write_16(cpu, at + 12 + 2 * i as u32, w);
    }
    super::write_32(cpu, at + 28, next);
    super::write_32(cpu, at + 32, next_alt);
}

/// GlobalFirst(lpGlobal, wFlags): the first item of the list `wFlags`
/// names.
fn global_first(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (at, flags) = (args[0], args[1] & 0xFFFF);
    if !global_entry_at(cpu, at) {
        return Some(0);
    }
    let places = super::global::heap_places(cpu);
    let Some(place) = places.iter().find(|p| on_list(p, flags)) else {
        return Some(0);
    };
    let item = super::global::place_item(cpu, place);
    fill_global_entry(cpu, at, &places, &item);
    Some(1)
}

/// GlobalNext(lpGlobal, wFlags): the item the entry's dwNext (for
/// GLOBAL_ALL) or dwNextAlt (for the LRU and free lists) points to, or
/// the first one after it if that block is gone.
fn global_next(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (at, flags) = (args[0], args[1] & 0xFFFF);
    if !global_entry_at(cpu, at) {
        return Some(0);
    }
    let cursor = super::read_32(cpu, at + if flags == GLOBAL_ALL { 28 } else { 32 });
    if cursor == 0 {
        return Some(0);
    }
    let places = super::global::heap_places(cpu);
    let found = places
        .iter()
        .find(|p| p.address >= cursor && on_list(p, flags));
    let Some(place) = found else {
        return Some(0);
    };
    let item = super::global::place_item(cpu, place);
    fill_global_entry(cpu, at, &places, &item);
    Some(1)
}

/// GlobalInfo(lpGlobalInfo): GLOBALINFO's counts of the heap's items,
/// its free pieces and the LRU list's blocks.
fn global_info(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let at = args[0];
    if at == 0 {
        return Some(0);
    }
    let places = super::global::heap_places(cpu);
    let count = |flags| places.iter().filter(|p| on_list(p, flags)).count() as u16;
    let counts = [count(GLOBAL_ALL), count(GLOBAL_FREE), count(GLOBAL_LRU)];
    for (i, v) in counts.into_iter().enumerate() {
        super::write_16(cpu, at + 4 + 2 * i as u32, v);
    }
    Some(1)
}

/// Fill the GLOBALENTRY at `at` with the block whose handle or selector
/// is `handle`: whether there is one.
fn entry_of_block(cpu: &mut Cpu, at: u32, handle: u16) -> u32 {
    if !global_entry_at(cpu, at) {
        return 0;
    }
    let Some(item) = super::global::heap_item(cpu, handle) else {
        return 0;
    };
    let places = if item.address == 0 {
        Vec::new()
    } else {
        super::global::heap_places(cpu)
    };
    fill_global_entry(cpu, at, &places, &item);
    1
}

/// GlobalEntryHandle(lpGlobal, hItem): the block whose handle or
/// selector is `hItem`.
fn global_entry_handle(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(entry_of_block(cpu, args[0], args[1] as u16))
}

/// GlobalEntryModule(lpGlobal, hModule, wSeg): the block of segment
/// `wSeg` (from 1) of the module `hModule` (or its instance).
fn global_entry_module(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (at, module, seg) = (args[0], args[1] as u16, args[2] as u16);
    let sel = super::module_index(cpu, module).and_then(|i| {
        let m = &cpu.bus.win32.win16.modules[i];
        let n = u8::try_from(seg).ok()?;
        super::module::segment_selector(cpu, m, n)
    });
    Some(sel.map_or(0, |sel| entry_of_block(cpu, at, sel)))
}

fn system_heap_info(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    // SYSHEAPINFO: dwSize, wUserFreePercent, wGDIFreePercent,
    // hUserSegment, hGDISegment: the libraries' data segments. GDI's has
    // the bitmaps (shims/win31/gdi_heap.rs), USER's nothing.
    let at = args[0];
    let gdi = crate::win32::shims::win31::gdi_heap::system_heap_info(cpu);
    let mut modules = cpu.bus.win32.win16.modules.iter();
    let user = modules.find(|m| m.builtin.is_some() && m.name == "USER");
    let user = user.map_or(0, |m| m.dgroup);
    for (i, v) in [80u16, 80, user, gdi].into_iter().enumerate() {
        super::write_16(cpu, at + 4 + 2 * i as u32, v);
    }
    Some(1)
}

fn mem_man_info(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    // MEMMANINFO: dwSize and nine counts of bytes and pages, then the
    // page's size.
    let at = args[0];
    let values = super::kernel::memory_info(cpu).fields();
    for (i, v) in values.into_iter().enumerate() {
        super::write_32(cpu, at + 4 + 4 * i as u32, v);
    }
    super::write_16(cpu, at + 40, 4096);
    Some(1)
}

/// Whether the structure at `at` has `size` in its dwSize, as TOOLHELP
/// checks before it fills one.
fn sized(cpu: &Cpu, at: u32, size: u32) -> bool {
    at != 0 && super::read_32(cpu, at) == size
}

/// Write `name` into the `len` bytes at `at`, cut short and ended with
/// a NUL, the rest zeroed.
fn put_name(cpu: &mut Cpu, at: u32, len: usize, name: &[u8]) {
    let mut bytes = name[..name.len().min(len - 1)].to_vec();
    bytes.resize(len, 0);
    super::poke(cpu, at, &bytes);
}

/// TASKENTRY's size: dwSize, hTask, hTaskParent, hInst, hModule, wSS,
/// wSP, wStackTop, wStackMinimum, wStackBottom, wcEvents, hQueue,
/// szModule[10], wPSPOffset, hNext.
const TASKENTRY_SIZE: u32 = 0x28;

/// The tasks TaskFirst and TaskNext walk: those that haven't ended, in
/// the order they started, the first the one GetCurrentTask gives in DX.
fn live_tasks(cpu: &Cpu) -> Vec<usize> {
    let tasks = &cpu.bus.win32.win16.tasks;
    (0..tasks.len())
        .filter(|&t| tasks[t].exit_code.is_none())
        .collect()
}

/// Fill the TASKENTRY at `at` with the task whose handle is `handle`:
/// whether there is one. hNext is the next task's handle, 0 after the
/// last.
fn fill_task_entry(cpu: &mut Cpu, at: u32, handle: u16) -> u32 {
    if handle == 0 || !sized(cpu, at, TASKENTRY_SIZE) {
        return 0;
    }
    let live = live_tasks(cpu);
    let Some(place) = live
        .iter()
        .position(|&t| cpu.bus.win32.win16.tasks[t].handle == handle)
    else {
        return 0;
    };
    let t = live[place];
    let task = cpu.bus.win32.win16.tasks[t].clone();
    let next = live
        .get(place + 1)
        .map_or(0, |&n| cpu.bus.win32.win16.tasks[n].handle);
    let (ss, sp) = thunk::task_stack16(cpu, t);
    // INSTANCEDATA at the start of the automatic data segment: the
    // stack's top, its lowest SP so far and its bottom, as InitTask set
    // them.
    let data = super::lin(cpu, super::global::handle_to_sel(task.instance), 0);
    let (top, min, bottom) = if task.instance == 0 {
        (0, 0, 0)
    } else {
        (
            super::read_16(cpu, data + 0x0A),
            super::read_16(cpu, data + 0x0C),
            super::read_16(cpu, data + 0x0E),
        )
    };
    let name = super::module_index(cpu, task.module)
        .map(|i| cpu.bus.win32.win16.modules[i].name.clone())
        .unwrap_or_default();
    // hQueue and wcEvents: the message queue is USER32's thread queue,
    // which has no 16-bit handle, so both are 0.
    let words = [
        task.handle,
        task.parent,
        task.instance,
        task.module,
        ss,
        sp,
        top,
        min,
        bottom,
        0,
        0,
    ];
    for (i, w) in words.into_iter().enumerate() {
        super::write_16(cpu, at + 4 + 2 * i as u32, w);
    }
    put_name(cpu, at + 0x1A, 10, name.as_bytes());
    // The PDB is at 100h in the task database.
    super::write_16(cpu, at + 0x24, 0x100);
    super::write_16(cpu, at + 0x26, next);
    1
}

/// TaskFirst(lpte): the first task.
fn task_first(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let first = live_tasks(cpu)
        .first()
        .map_or(0, |&t| cpu.bus.win32.win16.tasks[t].handle);
    Some(fill_task_entry(cpu, args[0], first))
}

/// TaskNext(lpte): the task the entry's hNext names.
fn task_next(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let at = args[0];
    if !sized(cpu, at, TASKENTRY_SIZE) {
        return Some(0);
    }
    let next = super::read_16(cpu, at + 0x26);
    Some(fill_task_entry(cpu, at, next))
}

/// TaskFindHandle(lpte, hTask): the task `hTask`.
fn task_find_handle(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(fill_task_entry(cpu, args[0], args[1] as u16))
}

/// MODULEENTRY's size: dwSize, szModule[10], hModule, wcUsage,
/// szExePath[256], wNext.
const MODULEENTRY_SIZE: u32 = 0x114;

/// Fill the MODULEENTRY at `at` with the module `modules[index]`. wNext
/// is the next module's handle, 0 after the last; the system's modules
/// come first, KERNEL the first of them, as in Windows' module list.
fn fill_module_entry(cpu: &mut Cpu, at: u32, index: usize) -> u32 {
    let modules = &cpu.bus.win32.win16.modules;
    let m = &modules[index];
    let (name, handle, refs) = (m.name.clone(), m.handle, m.refs);
    let path = crate::dosstr::to_bytes(&m.path);
    let next = modules.get(index + 1).map_or(0, |n| n.handle);
    put_name(cpu, at + 4, 10, name.as_bytes());
    super::write_16(cpu, at + 0x0E, handle);
    super::write_16(cpu, at + 0x10, refs);
    put_name(cpu, at + 0x12, 256, &path);
    super::write_16(cpu, at + 0x112, next);
    1
}

/// Fill the MODULEENTRY at `at` with the module whose handle is exactly
/// `handle`, after checking dwSize.
fn module_entry_of(cpu: &mut Cpu, at: u32, handle: u16) -> u32 {
    if handle == 0 || !sized(cpu, at, MODULEENTRY_SIZE) {
        return 0;
    }
    let modules = &cpu.bus.win32.win16.modules;
    match modules.iter().position(|m| m.handle == handle) {
        Some(i) => fill_module_entry(cpu, at, i),
        None => 0,
    }
}

/// ModuleFirst(lpme): the first module, KERNEL.
fn module_first(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let first = cpu.bus.win32.win16.modules.first().map_or(0, |m| m.handle);
    Some(module_entry_of(cpu, args[0], first))
}

/// ModuleNext(lpme): the module the entry's wNext names.
fn module_next(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let at = args[0];
    if !sized(cpu, at, MODULEENTRY_SIZE) {
        return Some(0);
    }
    let next = super::read_16(cpu, at + 0x112);
    Some(module_entry_of(cpu, at, next))
}

/// ModuleFindName(lpme, lpszName): the module named `lpszName`, in any
/// case.
fn module_find_name(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if args[1] == 0 {
        return Some(0);
    }
    let name = super::string(cpu, args[1]).to_ascii_uppercase();
    let handle = cpu
        .bus
        .win32
        .win16
        .modules
        .iter()
        .find(|m| m.name == name)
        .map_or(0, |m| m.handle);
    Some(module_entry_of(cpu, args[0], handle))
}

/// ModuleFindHandle(lpme, hModule): the module `hModule`, or the one
/// whose instance or segment it is, as GetExePtr takes them.
fn module_find_handle(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let handle = super::module_index(cpu, args[1] as u16)
        .map_or(0, |i| cpu.bus.win32.win16.modules[i].handle);
    Some(module_entry_of(cpu, args[0], handle))
}

/// LOCALINFO's and LOCALENTRY's sizes. LOCALENTRY: dwSize, hHandle,
/// wAddress, wSize, wFlags, wcLock, wType, hHeap, wHeapType, wNext.
const LOCALINFO_SIZE: u32 = 6;
const LOCALENTRY_SIZE: u32 = 0x16;
/// LOCALENTRY's wFlags: a fixed, free or moveable block. wType is
/// LT_NORMAL for a block and LT_FREE for a free piece, and wHeapType
/// NORMAL_HEAP: USER's and GDI's heaps are USER32's and GDI32's.
const LF_FIXED: u16 = 1;
const LF_FREE: u16 = 2;
const LF_MOVEABLE: u16 = 4;
const LT_NORMAL: u16 = 0;
const LT_FREE: u16 = 0xFF;

/// The items of the local heap in the segment whose handle or selector
/// is `heap`.
fn local_items(cpu: &Cpu, heap: u16) -> Option<Vec<super::local::WalkItem>> {
    super::local::walk(cpu, super::global::handle_to_sel(heap))
}

/// LocalInfo(lpli, hHeap): the number of items in the heap.
fn local_info(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let at = args[0];
    if !sized(cpu, at, LOCALINFO_SIZE) {
        return Some(0);
    }
    let Some(items) = local_items(cpu, args[1] as u16) else {
        return Some(0);
    };
    super::write_16(cpu, at + 4, items.len() as u16);
    Some(1)
}

/// Fill the LOCALENTRY at `at` with the item of the heap `heap` whose
/// arena starts at `arena`, or the first one for None. wNext is where
/// the next item's arena starts, 0 after the last.
fn fill_local_entry(cpu: &mut Cpu, at: u32, heap: u16, arena: Option<u16>) -> u32 {
    let Some(items) = local_items(cpu, heap) else {
        return 0;
    };
    let place = match arena {
        None => 0,
        Some(a) => match items.iter().position(|i| i.arena == a) {
            Some(p) => p,
            None => return 0,
        },
    };
    let Some(item) = items.get(place) else {
        return 0;
    };
    let next = items.get(place + 1).map_or(0, |n| n.arena);
    let (flags, kind) = if item.free {
        (LF_FREE, LT_FREE)
    } else if item.moveable {
        (LF_MOVEABLE, LT_NORMAL)
    } else {
        (LF_FIXED, LT_NORMAL)
    };
    let words = [
        item.handle,
        item.address,
        item.size,
        flags,
        item.lock as u16,
        kind,
        heap,
        0,
        next,
    ];
    for (i, w) in words.into_iter().enumerate() {
        super::write_16(cpu, at + 4 + 2 * i as u32, w);
    }
    1
}

/// LocalFirst(lple, hHeap): the heap's first item.
fn local_first(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let at = args[0];
    if !sized(cpu, at, LOCALENTRY_SIZE) {
        return Some(0);
    }
    Some(fill_local_entry(cpu, at, args[1] as u16, None))
}

/// LocalNext(lple): the item the entry's wNext names, in the heap its
/// hHeap names.
fn local_next(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let at = args[0];
    if !sized(cpu, at, LOCALENTRY_SIZE) {
        return Some(0);
    }
    let heap = super::read_16(cpu, at + 0x10);
    let next = super::read_16(cpu, at + 0x14);
    if next == 0 {
        return Some(0);
    }
    Some(fill_local_entry(cpu, at, heap, Some(next)))
}

fn memory_read(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let from = super::lin(cpu, args[0] as u16, 0).wrapping_add(args[1]);
    let len = args[3].min(0x10_0000) as usize;
    let Some(bytes) = super::peek(cpu, from, len) else {
        return Some(0);
    };
    super::poke(cpu, args[2], &bytes);
    Some(len as u32)
}

fn memory_write(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let to = super::lin(cpu, args[0] as u16, 0).wrapping_add(args[1]);
    let len = args[3].min(0x10_0000) as usize;
    let Some(bytes) = super::peek(cpu, args[2], len) else {
        return Some(0);
    };
    super::poke(cpu, to, &bytes);
    Some(len as u32)
}

/// TimerCount: milliseconds accurate to the millisecond on Windows 3.1
/// (Microsoft KB Q81592), from the clock timeGetTime reads, so a task with
/// Windows 3.1's GetTickCount (`Shim::Win31Ticks`) doesn't find them in its
/// steps of a tick.
fn timer_count(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    go(cpu, MM, "timeGetTime", &[], vec![P_TIMER, args[0]])
}

// SHELL.

fn shell_execute(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    go(
        cpu,
        SH,
        "ShellExecuteA",
        &[args[0], args[1], args[2], args[3], args[4], args[5]],
        Vec::new(),
    )
}

fn drive_type(_: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(if args[0] < 2 { 2 } else { 3 })
}

// COMMDLG: the 16-bit structures as the 32-bit ones; templates of 16-bit
// code are left out, and so are hooks but for ChooseFont's.

/// OFN_ENABLEHOOK, OFN_ENABLETEMPLATE and OFN_ENABLETEMPLATEHANDLE.
const HOOK_FLAGS: u32 = 0xE0;

fn open_file_name(cpu: &mut Cpu, name: &str, ofn16: u32) -> Option<u32> {
    let ofn = thunk::scratch32(cpu, 76);
    let p = |cpu: &Cpu, off: u32| super::linear(cpu, r32(cpu, ofn16 + off));
    let instance = super::handles::instance32(cpu, r16(cpu, ofn16 + 6) as u16);
    let flags = r32(cpu, ofn16 + 48);
    let fields = [
        76,
        r16(cpu, ofn16 + 4),
        instance,
        p(cpu, 8),
        p(cpu, 12),
        r32(cpu, ofn16 + 16),
        r32(cpu, ofn16 + 20),
        p(cpu, 24),
        r32(cpu, ofn16 + 28),
        p(cpu, 32),
        r32(cpu, ofn16 + 36),
        p(cpu, 40),
        p(cpu, 44),
        flags & !HOOK_FLAGS,
        r32(cpu, ofn16 + 52),
        p(cpu, 56),
        r32(cpu, ofn16 + 60),
        0,
        0,
    ];
    for (i, f) in fields.into_iter().enumerate() {
        w32(cpu, ofn + 4 * i as u32, f);
    }
    go_at(
        cpu,
        ofn,
        CD,
        name,
        &[ofn],
        vec![P_OFN, ofn, ofn16, flags & HOOK_FLAGS],
    )
}

fn get_open_file_name(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    open_file_name(cpu, "GetOpenFileName16", args[0])
}

fn get_save_file_name(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    open_file_name(cpu, "GetSaveFileName16", args[0])
}

fn choose_color(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let cc16 = args[0];
    let cc = thunk::scratch32(cpu, 36);
    let instance = super::handles::instance32(cpu, r16(cpu, cc16 + 6) as u16);
    let custom = super::linear(cpu, r32(cpu, cc16 + 12));
    let fields = [
        36,
        r16(cpu, cc16 + 4),
        instance,
        r32(cpu, cc16 + 8),
        custom,
        // CC_ENABLEHOOK, CC_ENABLETEMPLATE and CC_ENABLETEMPLATEHANDLE.
        r32(cpu, cc16 + 16) & !0x70,
        r32(cpu, cc16 + 20),
        0,
        0,
    ];
    for (i, f) in fields.into_iter().enumerate() {
        w32(cpu, cc + 4 * i as u32, f);
    }
    go_at(cpu, cc, CD, "ChooseColorA", &[cc], vec![P_COLOR, cc, cc16])
}

/// The dialogs whose structures aren't converted: cancelled, with no
/// extended error, so that CommDlgExtendedError doesn't give the error
/// of an earlier dialog.
fn no_dialog(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    cpu.bus
        .log_string("[W16] A common dialog that isn't there was cancelled");
    crate::win32::set_comdlg_error(cpu, 0);
    Some(0)
}

// MMSYSTEM.

fn mmsystem_version(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(0x030A)
}

fn play_sound(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    // SND_RESOURCE (0x40004) names a resource of the module; there are
    // no 16-bit ones in WINMM's reach, so those play nothing.
    if args[2] & 0x0004_0004 == 0x0004_0004 {
        return Some(0);
    }
    go(cpu, MM, "PlaySoundA", &[args[0], 0, args[2]], Vec::new())
}

/// JOYERR_UNPLUGGED.
fn joy_unplugged(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(167)
}

/// Whether there is no joystick and `id` is past the ones that Windows
/// takes, which gives MMSYSERR_NODRIVER on Windows 98 SE
/// (fixtures/probe-joystick-none, JOYN16.EXE).
fn past_joystick_ids(cpu: &Cpu, id: u32) -> bool {
    joy::none(cpu) && id >= joy::IDS
}

/// MMSYSERR_NODRIVER.
const NO_DRIVER: u32 = 6;

/// The bytes of JOYCAPSA that Windows 3.1's structure has too.
const JOYCAPS31_SIZE: u32 = 72;

/// JOYCAPSA at `caps` as Windows 3.1's JOYCAPS at `caps16`, `size` bytes
/// of it at most: wMid, wPid, the 32 bytes of szPname, and then 16-bit
/// UINTs (the least and most of X, Y and Z, the buttons, and the least and
/// most period). Windows 98 SE writes the same 54 bytes
/// (fixtures/probe-joystick-none, JOYN16.EXE's id 65535).
fn joy_caps16(cpu: &mut Cpu, caps: u32, caps16: u32, size: u32) {
    let mut b = super::peek(cpu, caps, 36).unwrap_or(vec![0; 36]);
    for at in (36..JOYCAPS31_SIZE).step_by(4) {
        b.extend_from_slice(&(r32(cpu, caps + at) as u16).to_le_bytes());
    }
    b.truncate(size as usize);
    super::poke(cpu, caps16, &b);
}

/// joyGetDevCaps(id, caps, size).
fn joy_get_dev_caps(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let caps = thunk::scratch32(cpu, JOYCAPS31_SIZE);
    let out = if args[1] == 0 { 0 } else { caps };
    // Without room for any of it the call can succeed.
    let size = if args[2] == 0 { 0 } else { JOYCAPS31_SIZE };
    go_at(
        cpu,
        caps,
        MM,
        "joyGetDevCapsA",
        &[device32(args[0]), out, size],
        vec![P_JOY_CAPS, caps, args[1], args[2]],
    )
}

fn joy_get_pos(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if args[1] != 0 && past_joystick_ids(cpu, args[0]) {
        return Some(NO_DRIVER);
    }
    let info = thunk::scratch32(cpu, 16);
    let out = if args[1] == 0 { 0 } else { info };
    go_at(
        cpu,
        info,
        MM,
        "joyGetPos",
        &[args[0], out],
        vec![P_JOY_INFO, info, args[1]],
    )
}

/// joyGetThreshold(id, threshold): WINMM's answer, as a 16-bit UINT.
fn joy_get_threshold(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let threshold = thunk::scratch32(cpu, 4);
    let out = if args[1] == 0 { 0 } else { threshold };
    go_at(
        cpu,
        threshold,
        MM,
        "joyGetThreshold",
        &[args[0], out],
        vec![P_UINT, threshold, args[1]],
    )
}

/// waveOutGetID(handle, id): WINMM's answer, written as the 16-bit UINT
/// Windows 3.1 has. A null `id` goes to WINMM as null, which refuses it
/// after it has checked the handle, as Windows does.
fn wave_out_get_id(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let id = thunk::scratch32(cpu, 4);
    let out = if args[1] == 0 { 0 } else { id };
    go_at(
        cpu,
        id,
        MM,
        "waveOutGetID",
        &[args[0], out],
        vec![P_UINT, id, args[1]],
    )
}

/// The 32-bit device id of a 16-bit one: WAVE_MAPPER, MIDI_MAPPER,
/// AUX_MAPPER and the joystick driver's, FFFFh, are -1 in Win32. WINMM has no aux mapper, and
/// answers -1 as a bad id. A device's handle stays as it is: WINMM's
/// handles are below FFFFh, so that 16-bit programs can hold them.
fn device32(id: u32) -> u32 {
    if id == 0xFFFF { u32::MAX } else { id }
}

/// The head the 16-bit caps structures share, from a Win32 one at
/// `caps`: wMid, wPid, the driver's version as a WORD (a DWORD in Win32)
/// and the 32 bytes of szPname. Win32's structure goes on at `caps` + 40,
/// the 16-bit one at 38.
fn caps16_head(cpu: &Cpu, caps: u32) -> Vec<u8> {
    let mut b = Vec::with_capacity(52);
    b.extend_from_slice(&(r16(cpu, caps) as u16).to_le_bytes());
    b.extend_from_slice(&(r16(cpu, caps + 2) as u16).to_le_bytes());
    b.extend_from_slice(&(r32(cpu, caps + 4) as u16).to_le_bytes());
    b.extend(super::peek(cpu, caps + 8, 32).unwrap_or(vec![0; 32]));
    b
}

/// AUXCAPSA at `caps` as AUXCAPS16 at `caps16`, `size` bytes of it at
/// most: the driver's version is a WORD, and there is no wReserved1.
fn aux_caps16(cpu: &mut Cpu, caps: u32, caps16: u32, size: u32) {
    let mut b = caps16_head(cpu, caps);
    b.extend_from_slice(&(r16(cpu, caps + 40) as u16).to_le_bytes());
    b.extend_from_slice(&r32(cpu, caps + 44).to_le_bytes());
    b.truncate(size as usize);
    super::poke(cpu, caps16, &b);
}

fn aux_get_dev_caps(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if args[1] == 0 {
        return Some(MMSYSERR_INVALPARAM);
    }
    let caps = thunk::scratch32(cpu, 48);
    go_at(
        cpu,
        caps,
        MM,
        "auxGetDevCapsA",
        &[device32(args[0]), caps, 48],
        vec![P_AUX_CAPS, caps, args[1], args[2]],
    )
}

fn aux_get_volume(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if args[1] == 0 {
        return Some(MMSYSERR_INVALPARAM);
    }
    let volume = thunk::scratch32(cpu, 4);
    go_at(
        cpu,
        volume,
        MM,
        "auxGetVolume",
        &[device32(args[0]), volume],
        vec![P_DWORD, volume, args[1]],
    )
}

fn aux_set_volume(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    go(
        cpu,
        MM,
        "auxSetVolume",
        &[device32(args[0]), args[1]],
        vec![P_DEVICE],
    )
}

/// WAVEOUTCAPSA at `caps` as WAVEOUTCAPS16 at `caps16`, `size` bytes of
/// it at most.
fn wave_caps16(cpu: &mut Cpu, caps: u32, caps16: u32, size: u32) {
    let mut b = caps16_head(cpu, caps);
    b.extend_from_slice(&r32(cpu, caps + 40).to_le_bytes());
    b.extend_from_slice(&(r16(cpu, caps + 44) as u16).to_le_bytes());
    b.extend_from_slice(&r32(cpu, caps + 48).to_le_bytes());
    b.truncate(size as usize);
    super::poke(cpu, caps16, &b);
}

/// waveOutGetDevCaps(device, caps, size). This and the functions below that
/// give a device's caps or volume refuse a null pointer before they look at
/// the device, as on Windows 98 SE ("no place for the answer" in
/// fixtures/probe-winmm-device-id/results16-win98se-86box.txt).
fn wave_out_get_dev_caps(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if args[1] == 0 {
        return Some(MMSYSERR_INVALPARAM);
    }
    let caps = thunk::scratch32(cpu, 52);
    go_at(
        cpu,
        caps,
        MM,
        "waveOutGetDevCapsA",
        &[device32(args[0]), caps, 52],
        vec![P_WAVE_CAPS, caps, args[1], args[2]],
    )
}

/// waveInGetDevCaps(device, caps, size): there is no input device.
fn wave_in_get_dev_caps(_: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(if args[1] == 0 {
        MMSYSERR_INVALPARAM
    } else {
        MMSYSERR_BADDEVICEID
    })
}

/// waveOutGetVolume(device or handle, volume): the DWORD WINMM gives.
fn wave_out_get_volume(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if args[1] == 0 {
        return Some(MMSYSERR_INVALPARAM);
    }
    let volume = thunk::scratch32(cpu, 4);
    go_at(
        cpu,
        volume,
        MM,
        "waveOutGetVolume",
        &[device32(args[0]), volume],
        vec![P_DWORD, volume, args[1]],
    )
}

fn wave_out_set_volume(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    go(
        cpu,
        MM,
        "waveOutSetVolume",
        &[device32(args[0]), args[1]],
        vec![P_DEVICE],
    )
}

/// The callback kinds of waveOutOpen's and midiOutOpen's flags.
const CALLBACK_TYPEMASK: u32 = 0x0007_0000;
const CALLBACK_WINDOW: u32 = 0x0001_0000;
const CALLBACK_TASK: u32 = 0x0002_0000;
const CALLBACK_FUNCTION: u32 = 0x0003_0000;

/// The callback of a 16-bit waveOutOpen or midiOutOpen, `callback` with
/// `flags`, as WINMM's function takes it: the flags, the callback, and
/// the 16-bit function to call (`queue_call16`), or 0. A window is the
/// same handle in Win32, and a task is its thread. WINMM opens the
/// device without a function, and is given it once the device is open
/// (`P_WAVE_OPEN`, `P_MIDI_OPEN`); that needs the handle, so there is no
/// function when the program gave no place for it (`opens`).
fn callback16(cpu: &Cpu, callback: u32, flags: u32, opens: bool) -> (u32, u32, u32) {
    let function = match flags & CALLBACK_TYPEMASK {
        CALLBACK_FUNCTION if opens => callback,
        _ => 0,
    };
    let callback = match flags & CALLBACK_TYPEMASK {
        CALLBACK_WINDOW => callback & 0xFFFF,
        CALLBACK_TASK => {
            let win16 = &cpu.bus.win32.win16;
            super::live_task(win16, callback as u16).map_or(0, |t| win16.tasks[t].tid)
        }
        _ => return (flags & !CALLBACK_TYPEMASK, 0, function),
    };
    (flags, callback, function)
}

/// waveOutOpen(handle *, device, format, callback, instance, flags): a
/// window or a task is told about the buffers played, as in Win32, and a
/// 16-bit function is called in its task (`queue_call16`).
fn wave_out_open(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let out = thunk::scratch32(cpu, 4);
    w32(cpu, out, 0);
    let device = device32(args[1]);
    let (flags, callback, function) = callback16(cpu, args[3], args[5], args[0] != 0);
    let target = if args[0] == 0 { 0 } else { out };
    go_at(
        cpu,
        out,
        MM,
        "waveOutOpen",
        &[target, device, args[2], callback, args[4], flags],
        vec![P_WAVE_OPEN, out, args[0], function],
    )
}

/// MIDIOUTCAPSA at `caps` as MIDIOUTCAPS16 at `caps16`, `size` bytes of
/// it at most: the head the caps share, then wTechnology, wVoices,
/// wNotes, wChannelMask and dwSupport as they are, 50 bytes in all.
fn midi_caps16(cpu: &mut Cpu, caps: u32, caps16: u32, size: u32) {
    let mut b = caps16_head(cpu, caps);
    b.extend(super::peek(cpu, caps + 40, 12).unwrap_or(vec![0; 12]));
    b.truncate(size as usize);
    super::poke(cpu, caps16, &b);
}

/// midiOutGetDevCaps(device, caps, size): WINMM's synthesizer or its
/// MIDI mapper (FFFFh).
fn midi_out_get_dev_caps(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if args[1] == 0 {
        return Some(MMSYSERR_INVALPARAM);
    }
    let caps = thunk::scratch32(cpu, 52);
    go_at(
        cpu,
        caps,
        MM,
        "midiOutGetDevCapsA",
        &[device32(args[0]), caps, 52],
        vec![P_MIDI_CAPS, caps, args[1], args[2]],
    )
}

/// midiOutOpen(handle *, device, callback, instance, flags): WINMM's
/// device, whose 32-bit handle fits the program's HMIDIOUT, with the
/// callback as waveOutOpen's (`callback16`). MM_MOM_OPEN reaches a
/// function before midiOutOpen returns, as on Windows 3.1.
fn midi_out_open(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let out = thunk::scratch32(cpu, 4);
    w32(cpu, out, 0);
    let (flags, callback, function) = callback16(cpu, args[2], args[4], args[0] != 0);
    let target = if args[0] == 0 { 0 } else { out };
    go_at(
        cpu,
        out,
        MM,
        "midiOutOpen",
        &[target, device32(args[1]), callback, args[3], flags],
        vec![P_MIDI_OPEN, out, args[0], function],
    )
}

/// midiOutClose(handle): MM_MOM_CLOSE reaches a function before it
/// returns.
fn midi_out_close(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    go(cpu, MM, "midiOutClose", &[args[0]], vec![P_CALLS])
}

/// midiOutReset(handle): every note and the sustain end on every
/// channel.
fn midi_out_reset(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    go(cpu, MM, "midiOutReset", &[args[0]], vec![P_CALLS])
}

/// midiOutPrepareHeader(handle, header, size): the MIDIHDR at 16:16
/// `header` goes to WINMM where it is (`program_header`). Windows 3.1's
/// MIDIHDR is Win32's without dwOffset and what follows it; WINMM takes
/// the 28 bytes they share, and refuses fewer, as Windows does.
fn midi_out_prepare_header(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (at, new) = program_header(cpu, args[1]);
    go(
        cpu,
        MM,
        "midiOutPrepareHeader",
        &[args[0], at, args[2]],
        vec![P_HEADER, at, new],
    )
}

fn midi_out_unprepare_header(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (at, new) = program_header(cpu, args[1]);
    go(
        cpu,
        MM,
        "midiOutUnprepareHeader",
        &[args[0], at, args[2]],
        vec![P_UNPREPARE, at, new],
    )
}

/// midiOutLongMsg(handle, header, size): WINMM sends the buffer whole
/// and is done with it before it returns, so MM_MOM_DONE, with the
/// program's 16:16 pointer to the header, reaches a function before
/// midiOutLongMsg returns; when a callback function calls it, as soon
/// as that function returns (`make_call16`).
fn midi_out_long_msg(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (at, new) = program_header(cpu, args[1]);
    go(
        cpu,
        MM,
        "midiOutLongMsg",
        &[args[0], at, args[2]],
        vec![P_HEADER_CALLS, at, new],
    )
}

/// midiOutGetVolume(device or handle, volume): the DWORD WINMM gives.
fn midi_out_get_volume(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if args[1] == 0 {
        return Some(MMSYSERR_INVALPARAM);
    }
    let volume = thunk::scratch32(cpu, 4);
    go_at(
        cpu,
        volume,
        MM,
        "midiOutGetVolume",
        &[device32(args[0]), volume],
        vec![P_DWORD, volume, args[1]],
    )
}

fn midi_out_set_volume(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    go(
        cpu,
        MM,
        "midiOutSetVolume",
        &[device32(args[0]), args[1]],
        vec![P_DEVICE],
    )
}

/// midiOutGetID(handle, id): WINMM's answer as a 16-bit UINT, so that
/// MIDI_MAPPER is FFFFh.
fn midi_out_get_id(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let id = thunk::scratch32(cpu, 4);
    let out = if args[1] == 0 { 0 } else { id };
    go_at(
        cpu,
        id,
        MM,
        "midiOutGetID",
        &[args[0], out],
        vec![P_UINT, id, args[1]],
    )
}

/// What `Mmsystem` keeps of a call: the task's thread, the function and
/// its five arguments.
pub type MmCall = [u32; 7];

/// Queue the call of the 16-bit function `function` with `args` (the
/// device's handle, the message, the instance and two parameters) for
/// the task whose thread is `tid`. Windows 3.1 calls such a function at
/// interrupt time, whatever the task is doing: the task makes the call
/// when it next runs its own 16-bit code after an interrupt, a timer
/// event, a switch of threads or a 32-bit function it called
/// (`interrupt_calls16`, `win32::timer`, `thunk::win16_return`), when it
/// asks for a message (`call_queued16`), or before the MMSYSTEM
/// function it is in returns (`return_after_calls`). A task that waits
/// is given WM_NULL, so that it asks; one that has ended makes no calls.
pub fn queue_call16(cpu: &mut Cpu, tid: u32, function: u32, args: [u32; 5]) {
    let Some((p, t)) = crate::win32::thread::find(&cpu.bus.win32, tid) else {
        return;
    };
    // An ended thread stays in its process's list until the process
    // ends, and its task makes no more calls.
    let thread = &cpu.bus.win32.processes[p].threads[t];
    if thread.exit_code.is_some() {
        return;
    }
    let waits = thread.wait.is_some();
    let [a, b, c, d, e] = args;
    let calls = &mut cpu.bus.win32.win16.mmsystem.calls;
    calls.push([tid, function, a, b, c, d, e]);
    // Each call, not only the first: a task that went on to wait in
    // WaitMessage with a call queued would otherwise never be woken. One
    // held for the CD makes it as the drive reads.
    if waits && !crate::win32::thread::cd_hold_makes_calls(cpu, tid) {
        crate::win32::user32::message::post_thread_message(cpu, &[tid, 0, 0, 0]);
    }
}

/// Make the first call queued for the running task (`queue_call16`);
/// the ones after it follow when it returns (`then_calls16`), and then
/// the task goes on with `resume`. False when there is none.
///
/// The calls don't nest. While the task is in a function of the queue,
/// such as a timer's function that calls midiOutLongMsg or midiOutReset,
/// the calls queued meanwhile wait until that function returns, as the
/// multimedia thread makes a 32-bit program's calls one at a time
/// (winmm/callback.rs). Otherwise a periodic timer that fell due again
/// would call its function inside itself, where Windows 95's timer
/// thread makes the calls one after another (winmm/timer.rs).
fn make_call16(cpu: &mut Cpu, resume: Context) -> bool {
    let Some(i) = next_call16(cpu) else {
        return false;
    };
    let calls = &mut cpu.bus.win32.win16.mmsystem.calls;
    let [_, function, handle, msg, instance, p1, p2] = calls.remove(i);
    // void CALLBACK f(HANDLE, UINT, DWORD, DWORD, DWORD), Pascal's.
    let words = [
        handle as u16,
        msg as u16,
        (instance >> 16) as u16,
        instance as u16,
        (p1 >> 16) as u16,
        p1 as u16,
        (p2 >> 16) as u16,
        p2 as u16,
    ];
    thunk::call16(
        cpu,
        function,
        &words,
        0,
        resume,
        thunk::THEN_CALLS16,
        Vec::new(),
    );
    true
}

/// The place in the queue of the call `make_call16` would make next for
/// the running task: None when there is none, or when the task is in a
/// function of the queue.
fn next_call16(cpu: &Cpu) -> Option<usize> {
    let calls = &cpu.bus.win32.win16.mmsystem.calls;
    if calls.is_empty() {
        return None;
    }
    let task = &cpu.bus.win32.win16.tasks[super::current_task(cpu)?];
    let in_call = task
        .frames
        .iter()
        .any(|f| matches!(f, super::Frame::To16 { then, .. } if *then == thunk::THEN_CALLS16));
    if in_call {
        return None;
    }
    calls.iter().position(|c| c[0] == task.tid)
}

/// A function `make_call16` called returned: the task's next call, or
/// the context it was to go on with, all its registers as they were
/// there (`call_return16` puts the value given in EAX, and loads EDX
/// and the rest from `ctx`): the call may have interrupted the task
/// anywhere (`interrupt_calls16`), in code that keeps a value in EAX's
/// high word.
pub(super) fn then_calls16(cpu: &mut Cpu, _: u32, _: &[u32], ctx: &mut Context) -> Option<u32> {
    if make_call16(cpu, *ctx) {
        None
    } else {
        Some(ctx.gpr[thunk::EAX])
    }
}

/// The running task goes on in its 16-bit code after an interrupt or a
/// timer event, as its thread gets the processor back, or as a 32-bit
/// function it called returns: it makes the calls queued for it
/// (`queue_call16`) first, and then goes on where it was, with its
/// registers as they were. Windows 3.1 makes them at interrupt time, so
/// a task that spins on what its function sets, as WAVEMIX.DLL does
/// after it writes its first buffers, sees the change without asking
/// for a message, and one that spins until a block has WHDR_DONE, as
/// WAIL16.DLL does, sees it only after its function had MM_WOM_DONE.
/// The function runs on the task's stack, below where the task's code
/// left it. Windows runs it on the locked stack its DPMI host gives
/// protected-mode interrupt handlers, which is why the function has to
/// be in a DLL, whose code doesn't take SS for DS (issue #3434).
/// Windows' virtual interrupt flag isn't kept (`task::passes_over`),
/// so a task's CLI doesn't hold the calls back (issue #3435). True when
/// a call is made.
pub fn interrupt_calls16(cpu: &mut Cpu) -> bool {
    // Most interrupts find nothing to call: the stack is touched only
    // for a call the task is to make.
    if cpu.bus.win32.win16.mmsystem.calls.is_empty()
        || !super::in_16bit_code(cpu)
        || next_call16(cpu).is_none()
    {
        return false;
    }
    // The call's frame goes through the task's page tables, as the
    // task's own pushes would, also on the way back from real-mode code,
    // where no service has them set.
    let saved = cpu.bus.guest_paging;
    cpu.bus.guest_paging = Some(cpu.guest_paging(true));
    let ctx = Context::of(cpu);
    let made = stack_ready(cpu, &ctx) && make_call16(cpu, ctx);
    cpu.bus.guest_paging = saved;
    if std::mem::take(&mut cpu.bus.win32.tlb_stale) {
        cpu.tlb.flush();
    }
    made
}

/// Whether the call's frame, the `CALL_FRAME` words `call16` pushes
/// below SS:SP of `ctx`, is there to be written: a page of it that the
/// system would have to make room for, or grow the stack for, isn't,
/// and the calls wait for the task to touch it or to ask for a message.
/// Nor is a 32-bit stack whose ESP is above FFFFh, as `call16` pushes
/// by SP alone and would write over what lies at SP's offset.
fn stack_ready(cpu: &mut Cpu, ctx: &Context) -> bool {
    let ss = ctx.seg[crate::cpu::Seg::SS as usize];
    let Some((base, _, attr)) = super::selector_base(cpu, ss) else {
        return false;
    };
    let esp = ctx.gpr[thunk::ESP];
    if attr & crate::cpu::ATTR_DB != 0 && esp > 0xFFFF {
        return false;
    }
    // A fault a service left is its own: it isn't taken here.
    if cpu.bus.guest_faulted() {
        return false;
    }
    // Word by word, as `call16_regs` writes them: SP wraps within the
    // segment.
    let mut sp = esp as u16;
    let mut ready = true;
    for _ in 0..CALL_FRAME {
        sp = sp.wrapping_sub(2);
        if !cpu.bus.guest_probe(base.wrapping_add(sp as u32), 2, true) {
            ready = false;
            break;
        }
    }
    cpu.bus.guest_fault = None;
    ready
}

/// The words a call of `make_call16` pushes: its eight words of
/// arguments and the far return address.
const CALL_FRAME: usize = 10;

/// The running task, as it asks for a message, makes the calls queued
/// for it (`queue_call16`), and asks again when they are made. False
/// when there are none, or when the running thread isn't a task's.
///
/// USER's GetMessage and PeekMessage start with this, and so do
/// USER32's: a wait in GetMessageA starts over there as it ends, and
/// USER32's own loops, which track a menu or a scroll bar or run a
/// message box, ask there. None of the task's 16-bit code may run in
/// those loops, so nothing else would make the calls.
pub fn call_queued16(cpu: &mut Cpu) -> bool {
    if next_call16(cpu).is_none() {
        return false;
    }
    let mut resume = Context::of(cpu);
    resume.eip = resume.eip.wrapping_sub(crate::win32::TRAP_LEN);
    make_call16(cpu, resume)
}

/// An MMSYSTEM function that returns `value` to the 16-bit context
/// `ctx` makes the calls its WINMM function queued for the task before
/// it returns, as Windows 3.1 calls the function within waveOutOpen
/// (MM_WOM_OPEN), waveOutReset (MM_WOM_DONE) and waveOutClose
/// (MM_WOM_CLOSE). A program may free the headers and the function's
/// library once they return. Called from a function of the queue, the
/// function returns first, and the calls follow when that one returns
/// (`make_call16`).
fn return_after_calls(cpu: &mut Cpu, value: u32, ctx: &Context) -> Option<u32> {
    let mut resume = *ctx;
    resume.gpr[thunk::EAX] = resume.gpr[thunk::EAX] & 0xFFFF_0000 | value & 0xFFFF;
    resume.gpr[thunk::EDX] = resume.gpr[thunk::EDX] & 0xFFFF_0000 | value >> 16;
    if make_call16(cpu, resume) {
        None
    } else {
        Some(value)
    }
}

/// DriverCallback(callback, flags, device, message, user, p1, p2): a
/// driver's call to the program that uses it. A function is called before
/// this returns; a window or a task is posted the message, with the device
/// in wParam and `p1` in lParam. AX and DX stay the caller's whatever
/// became of it, as on Windows 98 SE (fixtures/probe-win16-mcitable).
fn driver_callback(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    const DCB_WINDOW: u32 = 1;
    const DCB_TASK: u32 = 2;
    const DCB_FUNCTION: u32 = 3;
    /// The kind of callback; DCB_NOSWITCH (8), which keeps the stack the
    /// driver is on, is no part of it.
    const DCB_TYPEMASK: u32 = 7;

    let &[callback, flags, device, msg, user, p1, p2] = args else {
        unreachable!()
    };
    let kept = (cpu.dx() as u32) << 16 | cpu.ax() as u32;
    match flags & DCB_TYPEMASK {
        DCB_WINDOW if callback & 0xFFFF != 0 => {
            let hwnd = callback & 0xFFFF;
            let ((msg, wp, lp), _) = super::message::posted32(cpu, &[hwnd, msg, device, p1]);
            crate::win32::user32::message::post_message(cpu, &[hwnd, msg, wp, lp]);
        }
        DCB_TASK => {
            // Without a task the message goes to the running one.
            let win16 = &cpu.bus.win32.win16;
            let task = match callback as u16 {
                0 => super::current_task(cpu),
                task => super::live_task(win16, task),
            };
            if let Some(tid) = task.map(|t| win16.tasks[t].tid) {
                let ((msg, wp, lp), _) = super::message::posted32(cpu, &[0, msg, device, p1]);
                crate::win32::user32::message::post_thread_message(cpu, &[tid, msg, wp, lp]);
            }
        }
        DCB_FUNCTION if callback != 0 => {
            let resume = Context::of(cpu);
            let long = |v: u32| [(v >> 16) as u16, v as u16];
            let mut words = vec![device as u16, msg as u16];
            for v in [user, p1, p2] {
                words.extend(long(v));
            }
            thunk::call16(
                cpu,
                callback,
                &words,
                0,
                resume,
                thunk::THEN_KEEP,
                Vec::new(),
            );
            return None;
        }
        _ => {}
    }
    Some(kept)
}

/// mciLoadCommandResource(instance, name, type): the number of a driver's
/// table of commands, the lowest from 1 that is free, or -1 without the
/// resource (fixtures/probe-win16-mcitable).
///
/// rust-dos's mciSendString doesn't look in the tables, so a driver's own
/// words are unknown there. The probe doesn't ask what Windows' does.
fn mci_load_command_resource(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    const NONE: u32 = 0xFFFF;
    const RT_RCDATA: u16 = 10;

    let name = super::resource::res_id(cpu, args[1]);
    let kind = rust_dos_ne::ResId::Int(RT_RCDATA);
    if super::resource::find(cpu, args[0] as u16, &name, &kind) == 0 {
        cpu.bus.log_string(&format!(
            "[W16] mciLoadCommandResource: no table {name:?} in {:04X}",
            args[0]
        ));
        return Some(NONE);
    }
    let tables = &mut *cpu.bus.win32.win16.mci_tables;
    let free = tables.iter().position(|used| !used);
    let at = free.unwrap_or_else(|| {
        tables.push(false);
        tables.len() - 1
    });
    tables[at] = true;
    Some(at as u32 + 1)
}

/// mciFreeCommandResource(table): TRUE for a number that was given out,
/// free or not (fixtures/probe-win16-mcitable).
fn mci_free_command_resource(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let tables = &mut *cpu.bus.win32.win16.mci_tables;
    let table = (args[0] as usize)
        .checked_sub(1)
        .and_then(|at| tables.get_mut(at));
    Some(table.map_or(0, |used| {
        *used = false;
        1
    }))
}

/// A task ended: its multimedia timers, its captures of a joystick and the
/// calls queued for it go.
pub fn task_ended(cpu: &mut Cpu, tid: u32) {
    joy::task_ended16(cpu, tid);
    crate::win32::winmm::timer::task_ended16(cpu, tid);
    cpu.bus.win32.win16.mmsystem.calls.retain(|c| c[0] != tid);
}

/// The calls of the 16-bit `function` that the timer `id` queued for the
/// task whose thread is `tid` go unmade (`queue_call16`). A timer's call
/// has the message 0, which no device's has: a program may give a
/// device and a timer the same function, and a device's handle may be
/// the same number as a timer's id.
pub fn cancel_timer_calls16(cpu: &mut Cpu, tid: u32, function: u32, id: u32) {
    let calls = &mut cpu.bus.win32.win16.mmsystem.calls;
    calls.retain(|c| !(c[0] == tid && c[1] == function && c[2] == id && c[3] == 0));
}

/// What MMSYSTEM keeps for the 16-bit programs: the wave and MIDI
/// headers WINMM has (`program_header`), each one's process, linear
/// address and 16:16 address, and the calls of callback functions that
/// wait for their tasks (`queue_call16`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Mmsystem {
    pub headers: Vec<[u32; 3]>,
    pub calls: Vec<MmCall>,
}

/// The W32 section's version that first keeps `Mmsystem`. An older
/// rust-dos kept the wave headers alone, and put the data's flat address
/// in the program's own header while WINMM had it. Their headers are
/// forgotten on loading: WINMM then tells the program about them by
/// their linear addresses.
const MMSYSTEM_SAVED: u16 = 74;

/// The W32 version whose saves have the numbers of the MCI drivers'
/// command tables (`State::mci_tables`).
pub const MCI_TABLES_SAVED: u16 = 246;

impl crate::savestate::State for Mmsystem {
    fn save(&self, w: &mut crate::savestate::Writer) {
        crate::savestate::State::save(&self.headers, w);
        crate::savestate::State::save(&self.calls, w);
    }

    fn load(&mut self, r: &mut crate::savestate::Reader) -> crate::savestate::Result<()> {
        // Bytes outside a section are in this rust-dos's own layout.
        if r.version().is_some_and(|v| v < MMSYSTEM_SAVED) {
            let mut old: Vec<[u32; 4]> = Vec::new();
            crate::savestate::State::load(&mut old, r)?;
            *self = Mmsystem::default();
            return Ok(());
        }
        crate::savestate::State::load(&mut self.headers, r)?;
        crate::savestate::State::load(&mut self.calls, r)
    }
}

/// The WAVEHDR or MIDIHDR at 16:16 `segptr`, given to WINMM where it
/// is, as Windows 98's MMSYSTEM gives a 16-bit program's own header to
/// the driver: its linear address. The 16-bit layouts are Win32's (a
/// MIDIHDR without its tail), and the header keeps what the program
/// wrote, its data's 16:16 pointer too; WINMM changes only dwFlags. The
/// header's process and addresses are kept, so that WINMM reads the
/// data's pointer as a 16:16 one (`header_data`) and gives the program
/// its own pointer to the header in MM_WOM_DONE and MM_MOM_DONE
/// (`header16`). The linear address, and 1 when the header wasn't kept
/// before: it goes again if WINMM refuses the call (`P_HEADER`), so that
/// failed calls leave nothing behind.
fn program_header(cpu: &mut Cpu, segptr: u32) -> (u32, u32) {
    let at = super::linear(cpu, segptr);
    if at == 0 {
        return (0, 0);
    }
    let pid = crate::win32::user32::current_pid(cpu);
    let headers = &mut cpu.bus.win32.win16.mmsystem.headers;
    match headers.iter_mut().find(|h| h[0] == pid && h[1] == at) {
        Some(h) => {
            h[2] = segptr;
            (at, 0)
        }
        None => {
            headers.push([pid, at, segptr]);
            (at, 1)
        }
    }
}

/// WINMM let go of the header at `at`.
fn unprepared(cpu: &mut Cpu, at: u32) {
    let pid = crate::win32::user32::current_pid(cpu);
    let headers = &mut cpu.bus.win32.win16.mmsystem.headers;
    headers.retain(|h| h[0] != pid || h[1] != at);
}

/// The 16:16 address of the 16-bit program's header at the linear `at`
/// in the process `pid`, if it is one.
fn header_of(cpu: &Cpu, pid: u32, at: u32) -> Option<u32> {
    let headers = &cpu.bus.win32.win16.mmsystem.headers;
    headers
        .iter()
        .find(|h| h[0] == pid && h[1] == at)
        .map(|h| h[2])
}

/// The 16:16 address of the wave or MIDI header at the linear `at` in
/// the process `pid`, which WINMM puts in MM_WOM_DONE and MM_MOM_DONE
/// for a 16-bit program; `at` for a header that isn't a 16-bit
/// program's.
pub fn header16(cpu: &Cpu, pid: u32, at: u32) -> u32 {
    header_of(cpu, pid, at).unwrap_or(at)
}

/// The linear address of the data `data` that the wave or MIDI header
/// at the linear `at` in the process `pid` points to: a 16-bit program's
/// header has a 16:16 pointer there, the others a flat one.
pub fn header_data(cpu: &Cpu, pid: u32, at: u32, data: u32) -> u32 {
    match header_of(cpu, pid, at) {
        Some(_) => super::linear(cpu, data),
        None => data,
    }
}

fn wave_out_prepare_header(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (at, new) = program_header(cpu, args[1]);
    go(
        cpu,
        MM,
        "waveOutPrepareHeader",
        &[args[0], at, 32],
        vec![P_HEADER, at, new],
    )
}

fn wave_out_unprepare_header(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (at, new) = program_header(cpu, args[1]);
    go(
        cpu,
        MM,
        "waveOutUnprepareHeader",
        &[args[0], at, 32],
        vec![P_UNPREPARE, at, new],
    )
}

fn wave_out_write(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (at, new) = program_header(cpu, args[1]);
    go(
        cpu,
        MM,
        "waveOutWrite",
        &[args[0], at, 32],
        vec![P_HEADER, at, new],
    )
}

fn wave_out_reset(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    go(cpu, MM, "waveOutReset", &[args[0]], vec![P_CALLS])
}

fn wave_out_close(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    go(cpu, MM, "waveOutClose", &[args[0]], vec![P_CALLS])
}

fn wave_out_get_position(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if args[1] == 0 || args[2] < MMTIME16_SIZE {
        return Some(MMSYSERR_INVALPARAM);
    }
    let time = thunk::scratch32(cpu, 12);
    let kind = r16(cpu, args[1]);
    w32(cpu, time, kind);
    go_at(
        cpu,
        time,
        MM,
        "waveOutGetPosition",
        &[args[0], time, 12],
        vec![P_MMTIME, time, args[1]],
    )
}

/// timeGetSystemTime: with a short MMTIME or none, nothing is written
/// and the answer is still 0, as Windows has it.
fn time_get_system_time(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if args[0] == 0 || args[1] < MMTIME16_SIZE {
        return Some(0);
    }
    let time = thunk::scratch32(cpu, 12);
    go_at(
        cpu,
        time,
        MM,
        "timeGetSystemTime",
        &[time, 12],
        vec![P_MMTIME, time, args[0]],
    )
}

/// The MMTIME at `time` as Windows 3.1's at `time16`: wType, and the
/// union as far as its kind fills it (6 bytes of SMPTE time, else a
/// DWORD), as MMSYSTEM leaves the rest of the caller's MMTIME as it was.
/// The caller's size was checked to hold it.
fn mmtime16(cpu: &mut Cpu, time: u32, time16: u32) {
    let kind = r32(cpu, time);
    let len = if kind == TIME_SMPTE { 6 } else { 4 };
    let mut bytes = (kind as u16).to_le_bytes().to_vec();
    bytes.extend(super::peek(cpu, time + 4, len).unwrap_or(vec![0; len]));
    super::poke(cpu, time16, &bytes);
}

fn time_get_dev_caps(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    // TIMECAPS16: the shortest and the longest period, 4 bytes.
    if args[0] == 0 || args[1] < 4 {
        return Some(TIMERR_NOCANDO);
    }
    super::write_16(cpu, args[0], 1);
    super::write_16(cpu, args[0] + 2, 0xFFFF);
    Some(0)
}

/// timeSetEvent(delay, resolution, function, user, flags): WINMM's
/// timer, whose function the task calls. Windows 3.1 calls it at
/// interrupt time, which tasks taking turns have no room for: the task
/// calls it when it next asks for a message (`queue_call16`), as it
/// calls the wave and MIDI callbacks.
fn time_set_event(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let tid = super::task(cpu).tid;
    crate::win32::winmm::timer::time_set_event16(cpu, args, tid)
}

// MMIO: WINMM's functions, called here with MMIOINFO16 translated to and
// from MMIOINFO, which has dwords where it has words. A file's buffer is
// the program's or a block of the global heap, so that its pointers can
// be 16:16 ones for 16-bit code: `mmio_buffers` has each buffer's 16:16
// and flat addresses.

use crate::win32::winmm::mmio as wmmio;

const MMIO_ALLOCBUF: u32 = 0x0001_0000;
const MMIO_PARSE: u32 = 0x0100;
const MMIO_EXIST: u32 = 0x4000;
const MMIO_GETTEMP: u32 = 0x0002_0000;
const MMIO_DEFAULTBUFFER: u32 = 8192;
const MMIOERR_CANNOTOPEN: u32 = 259;
const MMIOERR_OUTOFMEMORY: u32 = 258;
const MMSYSERR_INVALHANDLE: u32 = 5;
const MMSYSERR_BADDEVICEID: u32 = 2;

/// A block of the global heap of `size` bytes for a file's buffer: its
/// 16:16 and flat addresses and its handle.
fn mmio_alloc(cpu: &mut Cpu, size: u32) -> Option<[u32; 3]> {
    let handle = super::global::alloc(cpu, 0, size.max(1), 0, false);
    if handle == 0 {
        return None;
    }
    let sel = super::global::handle_to_sel(handle);
    let flat = super::lin(cpu, sel, 0);
    Some([(sel as u32) << 16, flat, handle as u32])
}

/// The file `hmmio`'s buffer: [hmmio, 16:16, flat, global handle].
fn mmio_buffer(cpu: &Cpu, hmmio: u32) -> Option<[u32; 4]> {
    let list = &cpu.bus.win32.win16.mmio_buffers;
    list.iter().find(|b| b[0] == hmmio).copied()
}

/// The file `hmmio` has the buffer `entry` from now on, or none; the
/// global block it had is freed.
fn mmio_keep_buffer(cpu: &mut Cpu, hmmio: u32, entry: Option<[u32; 4]>) {
    if let Some(old) = mmio_buffer(cpu, hmmio) {
        if old[3] != 0 {
            super::global::free(cpu, old[3] as u16);
        }
        cpu.bus.win32.win16.mmio_buffers.retain(|b| b[0] != hmmio);
    }
    if let Some(e) = entry {
        cpu.bus.win32.win16.mmio_buffers.push(e);
    }
}

/// How many 64 KB tiles the buffer at the 16:16 `segptr` reaches from
/// its selector: those its limit covers, up to the most a block has, and
/// one for a selector that isn't there. Each selector of a huge block
/// has a limit to the block's end, so this holds for a buffer in any
/// tile of one, a global block's or not.
fn mmio_tiles(cpu: &Cpu, segptr: u32) -> u32 {
    super::selector_base(cpu, (segptr >> 16) as u16)
        .map_or(1, |(_, limit, _)| (limit >> 16) + 1)
        .min(u32::from(super::ldt::tiles(u32::MAX)))
}

/// A flat pointer into the file's buffer as a 16:16 one. A buffer past
/// 64 KB is a huge block, so a pointer into its later tiles, or just past
/// its end as pchEndRead and pchEndWrite are for a full buffer, has the
/// selector `__AHINCR` on for each 64 KB, as 16-bit MMSYSTEM's huge
/// pointer arithmetic gives.
fn mmio_to16(cpu: &Cpu, buffer: Option<[u32; 4]>, flat: u32) -> u32 {
    let Some([_, segptr, base, _]) = buffer else {
        return 0;
    };
    let Some(delta) = flat.checked_sub(base) else {
        return 0;
    };
    let at = (segptr & 0xFFFF).saturating_add(delta);
    if at > mmio_tiles(cpu, segptr) << 16 {
        return 0;
    }
    let sel = (segptr >> 16) + (at >> 16) * u32::from(super::ldt::AHINCR);
    ((sel & 0xFFFF) << 16) | (at & 0xFFFF)
}

/// A 16:16 pointer into the file's buffer, in any of its tiles or just
/// past its last one (the selector after them at offset 0), as a flat
/// one: the bounds `mmio_to16` gives pointers in.
fn mmio_to32(cpu: &Cpu, buffer: Option<[u32; 4]>, segptr: u32) -> u32 {
    if let Some([_, seg, base, _]) = buffer {
        let step = ((segptr >> 16) as u16).wrapping_sub((seg >> 16) as u16);
        let at = (u32::from(step / super::ldt::AHINCR) << 16) | (segptr & 0xFFFF);
        if step.is_multiple_of(super::ldt::AHINCR) && at <= mmio_tiles(cpu, seg) << 16 {
            return base.wrapping_add(at).wrapping_sub(seg & 0xFFFF);
        }
    }
    super::linear(cpu, segptr)
}

/// Write the MMIOINFO at `at` as the MMIOINFO16 at `at16`: dwFlags,
/// fccIOProc, pIOProc, wErrorRet, hTask, cchBuffer, the four buffer
/// pointers, lBufOffset, lDiskOffset, adwInfo[3], two reserved dwords
/// and hmmio, a word.
fn mmio_info16(cpu: &mut Cpu, hmmio: u32, at: u32, at16: u32) {
    let buffer = mmio_buffer(cpu, hmmio);
    let f = |i: u32| r32(cpu, at + 4 * i);
    let io_proc = thunk::thunk32_of(cpu, f(2)).map_or(0, |t| t.target);
    let words = [
        f(0),
        f(1),
        io_proc,
        f(3) & 0xFFFF,
        f(5),
        mmio_to16(cpu, buffer, f(6)),
        mmio_to16(cpu, buffer, f(7)),
        mmio_to16(cpu, buffer, f(8)),
        mmio_to16(cpu, buffer, f(9)),
        f(10),
        f(11),
        f(12),
        f(13),
        f(14),
        0,
        0,
    ];
    let mut bytes: Vec<u8> = words.iter().flat_map(|w| w.to_le_bytes()).collect();
    bytes.extend_from_slice(&(hmmio as u16).to_le_bytes());
    super::poke(cpu, at16, &bytes);
}

/// The file's MMIOINFO in 32-bit scratch space, with the flags and the
/// buffer pointers of the MMIOINFO16 at `at16`, for mmioSetInfo and
/// mmioAdvance. None if `hmmio` isn't a file.
fn mmio_info32(cpu: &mut Cpu, hmmio: u32, at16: u32) -> Option<u32> {
    let at = thunk::scratch32(cpu, 72);
    if wmmio::mmio_get_info(cpu, &[hmmio, at, 0])? != 0 {
        return None;
    }
    let buffer = mmio_buffer(cpu, hmmio);
    w32(cpu, at, r32(cpu, at16));
    for (o16, o32) in [(24, 28), (28, 32), (32, 36)] {
        let p = mmio_to32(cpu, buffer, r32(cpu, at16 + o16));
        w32(cpu, at + o32, p);
    }
    Some(at)
}

/// mmioOpen(name, info, flags): with a 32-bit copy of the MMIOINFO16 if
/// there is one, whose error and handle go back to it. A buffer that
/// MMIO_ALLOCBUF, or a size without a buffer, asks for is a block of the
/// global heap. Its pIOProc, a 16-bit I/O procedure, is given to WINMM
/// as the procedure's 32-bit slot (`call_io_proc16`).
fn mmio_open(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (name, info16, mut flags) = (args[0], args[1], args[2]);
    // MMIO_PARSE, MMIO_EXIST and MMIO_GETTEMP open no file: TRUE or FALSE,
    // with no buffer to give.
    if flags & (MMIO_PARSE | MMIO_EXIST | MMIO_GETTEMP) != 0 {
        return wmmio::mmio_open(cpu, &[name, 0, flags]);
    }
    let at16 = super::linear(cpu, info16);
    let r = |cpu: &Cpu, o: u32| if at16 == 0 { 0 } else { r32(cpu, at16 + o) };
    // A 16-bit I/O procedure is called through a 32-bit slot of its own.
    let io_proc = thunk::proc32(cpu, r(cpu, 8), thunk::KIND_IOPROC, 0);
    if r(cpu, 8) != 0 && io_proc == 0 {
        super::write_16(cpu, at16 + 12, MMIOERR_CANNOTOPEN as u16);
        return Some(0);
    }
    // MMIOINFO: dwFlags, fccIOProc, pIOProc, wErrorRet, htask,
    // cchBuffer, pchBuffer, the other pointers, the offsets, adwInfo.
    let info = thunk::scratch32(cpu, 72);
    super::poke(cpu, info, &[0; 72]);
    let mut cch = r(cpu, 16);
    let mut buffer = None;
    if at16 != 0 {
        w32(cpu, info, r(cpu, 0));
        w32(cpu, info + 4, r(cpu, 4));
        w32(cpu, info + 8, io_proc);
        for i in 0..3 {
            w32(cpu, info + 48 + 4 * i, r(cpu, 44 + 4 * i));
        }
        let segptr = r(cpu, 20);
        if segptr != 0 {
            buffer = Some([segptr, super::linear(cpu, segptr), 0]);
        }
    }
    if buffer.is_none() && (flags & MMIO_ALLOCBUF != 0 || cch != 0) {
        if cch == 0 {
            cch = MMIO_DEFAULTBUFFER;
        }
        let Some(block) = mmio_alloc(cpu, cch) else {
            if at16 != 0 {
                super::write_16(cpu, at16 + 12, MMIOERR_OUTOFMEMORY as u16);
            }
            return Some(0);
        };
        buffer = Some(block);
    }
    flags &= !MMIO_ALLOCBUF;
    if let Some([_, flat, _]) = buffer {
        w32(cpu, info + 20, cch);
        w32(cpu, info + 24, flat);
    }
    // WINMM's mmioOpenA runs as 32-bit code, as it may call the file's
    // I/O procedure; its MMIOINFO is above the stack it gets.
    let [segptr, flat, handle] = buffer.unwrap_or([0; 3]);
    let data = vec![info, at16, buffer.is_some() as u32, segptr, flat, handle];
    let target = api(cpu, MM, "mmioOpenA");
    let ctx = Context::of(cpu);
    thunk::enter32_at(
        cpu,
        ctx,
        info,
        target,
        &[name, info, flags],
        thunk::POST_MMIO_OPEN,
        data,
    );
    None
}

/// WINMM's mmioOpenA returned the file `hmmio` (`mmio_open`): its error
/// and handle go to the MMIOINFO16, and the file keeps the buffer made
/// for it, or the buffer goes.
pub(super) fn post_mmio_open(
    cpu: &mut Cpu,
    hmmio: u32,
    data: &[u32],
    _: &mut Context,
) -> Option<u32> {
    let &[info, at16, has_buffer, segptr, flat, handle] = data else {
        return Some(hmmio);
    };
    if at16 != 0 {
        let error = r32(cpu, info + 12);
        super::write_16(cpu, at16 + 12, error as u16);
        super::write_16(cpu, at16 + 64, hmmio as u16);
    }
    if has_buffer != 0 {
        if hmmio != 0 {
            mmio_keep_buffer(cpu, hmmio, Some([hmmio, segptr, flat, handle]));
        } else if handle != 0 {
            super::global::free(cpu, handle as u16);
        }
    }
    Some(hmmio)
}

/// mmioClose(hmmio, flags): WINMM's, as 32-bit code that may call the
/// file's I/O procedure, and the global block of its buffer is freed.
fn mmio_close(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let target = api(cpu, MM, "mmioClose");
    let data = vec![args[0]];
    thunk::call32(
        cpu,
        target,
        &[args[0], args[1]],
        thunk::POST_MMIO_CLOSE,
        data,
    );
    None
}

/// WINMM's mmioClose returned (`mmio_close`). The buffer goes once the
/// file is closed: a file of a program's procedure is, whatever its
/// MMIOM_CLOSE returned.
pub(super) fn post_mmio_close(
    cpu: &mut Cpu,
    result: u32,
    data: &[u32],
    _: &mut Context,
) -> Option<u32> {
    if let Some(&hmmio) = data.first()
        && wmmio::mmio_get_info(cpu, &[hmmio, 0, 0]) == Some(MMSYSERR_INVALHANDLE)
    {
        mmio_keep_buffer(cpu, hmmio, None);
    }
    Some(result)
}

/// mmioGetInfo(hmmio, info, flags).
fn mmio_get_info(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let at16 = super::linear(cpu, args[1]);
    let at = if at16 == 0 {
        0
    } else {
        thunk::scratch32(cpu, 72)
    };
    let result = wmmio::mmio_get_info(cpu, &[args[0], at, 0])?;
    if result == 0 {
        mmio_info16(cpu, args[0], at, at16);
    }
    Some(result)
}

/// mmioSetInfo(hmmio, info, flags).
fn mmio_set_info(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let at16 = super::linear(cpu, args[1]);
    if at16 == 0 {
        return wmmio::mmio_set_info(cpu, &[args[0], 0, 0]);
    }
    match mmio_info32(cpu, args[0], at16) {
        Some(at) => wmmio::mmio_set_info(cpu, &[args[0], at, 0]),
        None => Some(MMSYSERR_INVALHANDLE),
    }
}

/// mmioAdvance(hmmio, info, flags).
fn mmio_advance(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let at16 = super::linear(cpu, args[1]);
    if at16 == 0 {
        return wmmio::mmio_advance(cpu, &[args[0], 0, args[2]]);
    }
    let Some(at) = mmio_info32(cpu, args[0], at16) else {
        return Some(MMSYSERR_INVALHANDLE);
    };
    let result = wmmio::mmio_advance(cpu, &[args[0], at, args[2]])?;
    if result == 0 {
        mmio_info16(cpu, args[0], at, at16);
    }
    Some(result)
}

/// mmioSetBuffer(hmmio, buffer, size, flags): the program's buffer, or
/// without one a block of the global heap of `size` bytes.
fn mmio_set_buffer(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (hmmio, segptr, cch) = (args[0], args[1], args[2]);
    // With no MMIOINFO, mmioGetInfo tells a file from a handle that isn't.
    if wmmio::mmio_get_info(cpu, &[hmmio, 0, 0])? == MMSYSERR_INVALHANDLE {
        return Some(MMSYSERR_INVALHANDLE);
    }
    let entry = if segptr != 0 {
        Some([hmmio, segptr, super::linear(cpu, segptr), 0])
    } else if cch != 0 {
        let Some([seg, flat, handle]) = mmio_alloc(cpu, cch) else {
            return Some(MMIOERR_OUTOFMEMORY);
        };
        Some([hmmio, seg, flat, handle])
    } else {
        None
    };
    let flat = entry.map_or(0, |e| e[2]);
    let result = wmmio::mmio_set_buffer(cpu, &[hmmio, flat, cch, 0])?;
    if result == 0 {
        mmio_keep_buffer(cpu, hmmio, entry);
    } else if let Some(e) = entry
        && e[3] != 0
    {
        super::global::free(cpu, e[3] as u16);
    }
    Some(result)
}

// MCI: WINMM's mciSendCommandA, called with the program's parameter
// block made a 32-bit one, as Windows 95's MMSYSTEM thunks to WINMM.
// The blocks of Windows 3.1 have the 32-bit ones' layout but for their
// UINT and HWND fields, which are words (most of them followed by a
// reserved word, so the offsets stay), their RECTs, which have words,
// and their strings, which are 16:16 pointers. A callback window's
// handle is its 32-bit one, as for the wave functions.

use crate::win32::winmm::mci::{self as wmci, video};

/// The longest block WINMM reads: MCI_WAVE_SET_PARMS, 44 bytes.
const MCI_BLOCK: u32 = 48;

/// mciSendCommand(id, message, flags, parms).
fn mci_send_command(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    // A device of an installable driver's, or an open of one.
    if let Some(result) = mcidrv::send_command(cpu, args) {
        return result;
    }
    let (id, msg, flags, segptr) = (args[0], args[1], args[2], args[3]);
    let at16 = super::linear(cpu, segptr);
    let block = thunk::scratch32(cpu, MCI_BLOCK);
    let target = if at16 == 0 {
        0
    } else {
        mci_block32(cpu, segptr, at16, block, msg, flags);
        block
    };
    // A status's block is copied as it is, into the 32-bit stack's
    // scratch space: WINMM's function says for itself whether an idle
    // proof goes through the command (`mci::send_command`), and `post`
    // whether it goes through what comes back.
    if msg == wmci::MCI_STATUS && at16 != 0 {
        let room = super::segment_room(cpu, segptr).min(MCI_BLOCK);
        crate::idle::pure_call(cpu, None);
        crate::idle::reads_arguments(cpu);
        crate::idle::reads_also(cpu, at16, room);
    }
    // The program's block goes to `post` as its 16:16 pointer: the
    // command can call into USER32, whose messages run the program's
    // window procedures, and a segment they grow can move.
    go_at(
        cpu,
        block,
        MM,
        "mciSendCommandA",
        &[id, msg, flags, target],
        vec![P_MCI, block, segptr, msg],
    )
}

/// The 32-bit block at `block` made from the program's at `segptr`
/// (`at16` linear) for the command `msg`.
fn mci_block32(cpu: &mut Cpu, segptr: u32, at16: u32, block: u32, msg: u32, flags: u32) {
    // The bytes up to the end of the program's segment, at most the
    // block's.
    let room = super::segment_room(cpu, segptr).min(MCI_BLOCK);
    let mut bytes = super::peek_upto(cpu, at16, room as usize);
    bytes.resize(MCI_BLOCK as usize, 0);
    super::poke(cpu, block, &bytes);
    let word = |at: u32| u16::from_le_bytes([bytes[at as usize], bytes[at as usize + 1]]) as u32;
    let signed = |at: u32| word(at) as i16 as u32;
    // The field at `at`, a word, made a DWORD at the same offset.
    let widen = |cpu: &mut Cpu, at: u32| w32(cpu, block + at, word(at));
    // The 16:16 pointer at `at` made flat.
    let pointer = |cpu: &mut Cpu, at: u32| {
        let p = super::linear(cpu, r32(cpu, block + at));
        w32(cpu, block + at, p);
    };
    // The RECT of words at `at` made one of longs.
    let rect = |cpu: &mut Cpu, at: u32| {
        let longs = [0, 2, 4, 6].map(|k| signed(at + k));
        for (k, v) in longs.into_iter().enumerate() {
            w32(cpu, block + at + 4 * k as u32, v);
        }
    };
    // dwCallback's window is its low word.
    widen(cpu, 0);
    match msg {
        wmci::MCI_OPEN => {
            // wDeviceID comes back, 0 while none is written; the strings are 16:16 unless they
            // are numbers (the _ID flags). MCI_ANIM_OPEN_PARMS's and
            // MCI_DGV_OPEN_PARMS's hWndParent is a word.
            if flags & wmci::MCI_OPEN_TYPE != 0 && flags & wmci::MCI_OPEN_TYPE_ID == 0 {
                pointer(cpu, 8);
            }
            if flags & wmci::MCI_OPEN_ELEMENT != 0 && flags & wmci::MCI_OPEN_ELEMENT_ID == 0 {
                pointer(cpu, 12);
            }
            if flags & wmci::MCI_OPEN_ALIAS != 0 {
                pointer(cpu, 16);
            }
            widen(cpu, 24);
            w32(cpu, block + 4, 0);
        }
        wmci::MCI_INFO | wmci::MCI_SYSINFO => {
            // lpstrReturn; MCI_SYSINFO_PARMS's wDeviceType is a word.
            pointer(cpu, 4);
            if msg == wmci::MCI_SYSINFO {
                widen(cpu, 16);
            }
        }
        wmci::MCI_LOAD | wmci::MCI_SAVE => {
            // The file, and the RECT of words that MCI_OVLY_LOAD_PARMS,
            // MCI_OVLY_SAVE_PARMS and MCI_DGV_SAVE_PARMS have after it
            // (MCI_OVLY_RECT and MCI_DGV_RECT).
            pointer(cpu, 4);
            rect(cpu, 8);
        }
        video::MCI_WINDOW => {
            // hWnd and nCmdShow are words, lpstrText a 16:16 pointer.
            widen(cpu, 4);
            w32(cpu, block + 8, signed(8));
            if flags & video::MCI_DGV_WINDOW_TEXT != 0 {
                pointer(cpu, 12);
            }
        }
        video::MCI_PUT | video::MCI_WHERE | video::MCI_UPDATE => {
            // A RECT of words, and MCI_UPDATE's hDC after it.
            rect(cpu, 4);
            let hdc = if msg == video::MCI_UPDATE {
                word(12)
            } else {
                0
            };
            w32(cpu, block + 20, hdc);
        }
        wmci::MCI_BREAK => {
            // nVirtKey and hwndBreak.
            w32(cpu, block + 4, signed(4));
            widen(cpu, 8);
        }
        _ => {}
    }
}

/// mciSendCommandA returned 0: what the command gives back, from the
/// 32-bit block to the program's at `segptr`.
fn mci_returned(cpu: &mut Cpu, block: u32, segptr: u32, msg: u32) {
    let at16 = super::linear(cpu, segptr);
    if at16 == 0 {
        return;
    }
    match msg {
        wmci::MCI_OPEN => {
            // An open that failed leaves an ID too if its device refused
            // the element (fixtures/probe-mci-empty-element).
            let id = r32(cpu, block + 4);
            if id != 0 {
                super::write_16(cpu, at16 + 4, id as u16);
            }
        }
        wmci::MCI_STATUS | wmci::MCI_GETDEVCAPS => {
            let value = r32(cpu, block + 4);
            super::write_32(cpu, at16 + 4, value);
        }
        video::MCI_WHERE => {
            for k in 0..4 {
                let v = r32(cpu, block + 4 + 4 * k);
                super::write_16(cpu, at16 + 4 + 2 * k, v as u16);
            }
        }
        _ => {}
    }
}

// VER.

/// VerQueryValue(block, sub-block, buffer *, length *): VERSION's, its
/// pointer into the block made a 16:16 one into the program's.
fn ver_query_value(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let block = super::linear(cpu, args[0]);
    let out = thunk::scratch32(cpu, 8);
    w32(cpu, out, 0);
    w32(cpu, out + 4, 0);
    go_at(
        cpu,
        out,
        V,
        "VerQueryValueA",
        &[block, args[1], out, out + 4],
        vec![P_SEGPTR, out, block, args[0], args[2], args[3]],
    )
}

// WING: its DCs and bitmaps are GDI's; a WinG bitmap's bits are a DIB
// section's, which 16-bit code gets selectors for.

fn wing_create_dc(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    go(cpu, G, "CreateCompatibleDC", &[0], Vec::new())
}

/// The format WinG's bitmaps are fastest in: 8 bits a pixel, bottom-up
/// (a height of +1), as the WinG that the Windows 3.1 version of Where in
/// the U.S.A. Is Carmen Sandiego? installs answers on Windows 98 SE at 8
/// and at 16 bits a pixel (fixtures/probe-wing). The colour table after
/// the header is left alone.
fn wing_recommend_dib_format(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let at = args[0];
    if at == 0 {
        return Some(0);
    }
    let header: [u32; 10] = [40, 1, 1, 0x0008_0001, 0, 0, 0, 0, 0, 0];
    for (i, v) in header.into_iter().enumerate() {
        super::write_32(cpu, at + 4 * i as u32, v);
    }
    Some(1)
}

fn wing_create_bitmap(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (hdc, bmi, bits16) = (args[0], args[1], args[2]);
    let out = thunk::scratch32(cpu, 4);
    w32(cpu, out, 0);
    go_at(
        cpu,
        out,
        G,
        "CreateDIBSection",
        &[hdc, bmi, 0, out, 0, 0],
        vec![P_WING_BITMAP, bits16],
    )
}

/// CreateDIBSection made the bitmap `bitmap`: the 16:16 pointer to its
/// bits goes to `bits16` when that isn't null. The bitmap's handle.
fn wing_bitmap_made(cpu: &mut Cpu, bitmap: u32, bits16: u32) -> u32 {
    if bitmap == 0 {
        return 0;
    }
    let segptr = wing_bits(cpu, bitmap);
    if bits16 != 0 {
        super::write_32(cpu, bits16, segptr);
    }
    bitmap
}

/// WinGGetDIBPointer(bitmap, info): `wing_bits`, with the bitmap's header
/// at `info` when that isn't null. The colours after it are left alone,
/// where WING32's writes one (fixtures/probe-win16-wing-palette).
fn wing_get_dib_pointer(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (bitmap, info) = (args[0], args[1]);
    if info != 0 {
        let header = crate::win32::wing_info_header(cpu, bitmap);
        super::poke(cpu, info, &header);
    }
    Some(wing_bits(cpu, bitmap))
}

/// The 16:16 pointer to the bits of the DIB section `bitmap`, or 0 for a
/// bitmap that isn't one. The first call makes the selectors, for one
/// that WinG didn't make too: a bitmap compatible with WinG's DC has a
/// pointer on Windows 98 SE (fixtures/probe-win16-wing-palette). For a
/// deleted bitmap, a null handle or a palette Windows gives the pointer of
/// an earlier call; here it is 0, a choice made so that no program gets
/// the address of memory that is gone.
pub(super) fn wing_bits(cpu: &mut Cpu, bitmap: u32) -> u32 {
    let Some((bits, size)) = crate::win32::dib_section_bits(cpu, bitmap) else {
        return 0;
    };
    // The same one each time, also when the program freed the selector with
    // FreeSelector: GetObject still gives it on Windows 98 SE
    // (fixtures/probe-win16-task-psp).
    let made = &cpu.bus.win32.win16.wing_bitmaps;
    if let Some(b) = made.iter().find(|b| b.0 & 0xFFFF == bitmap & 0xFFFF) {
        return b.1;
    }
    // The selectors aren't a block of the global heap: GlobalSize and
    // TOOLHELP don't find them on Windows 98 SE, and neither the end of
    // the task nor WING.DLL's unloading frees them
    // (fixtures/probe-win16-task-psp).
    let Some(sel) = cpu.bus.win32.win16.ldt.alloc(ldt::tiles(size)) else {
        return 0;
    };
    // A block whose selector the program freed with FreeSelector is still
    // in the arena, and its end would free the selector again.
    for index in ldt::index(sel)..ldt::index(sel) + ldt::tiles(size) {
        if cpu.bus.win32.win16.arena.remove(&index).is_some() {
            super::thhook::note(cpu, index);
        }
    }
    let system = super::win16(cpu).system;
    ldt::set_block(cpu, system, sel, bits, size, ldt::ACCESS_DATA, false);
    let segptr = u32::from(sel) << 16;
    cpu.bus.win32.win16.wing_bitmaps.push((bitmap, segptr));
    segptr
}

/// GDI freed the bitmap `handle`, of `size` bytes: the selectors of its
/// bits, if it had any, go with it, so that a later bitmap with that
/// handle doesn't get them (#5263). On Windows 98 SE one that the program
/// freed with FreeSelector, and got again from AllocSelector, went too
/// (fixtures/probe-win16-task-psp). The size says how many they are, as a
/// program can change their limits. The system's own of real-mode segments
/// stay, rust-dos's choice. At the end of the Win16 process GDI frees what
/// is left after the process and its global heap are gone.
pub(crate) fn bitmap_freed(cpu: &mut Cpu, handle: u32, size: u32) {
    let made = &mut cpu.bus.win32.win16.wing_bitmaps;
    let Some(i) = made.iter().position(|b| b.0 & 0xFFFF == handle & 0xFFFF) else {
        return;
    };
    let (_, bits) = made.remove(i);
    if super::win16_ref(cpu).is_some() {
        let sel = (bits >> 16) as u16;
        // After FreeSelector a block can have the selectors. One that starts
        // at the first goes as a whole. One that has another of them loses
        // it, which no probe has tried (#5419).
        super::global::free(cpu, sel);
        for i in 0..ldt::tiles(size) {
            super::dpmi::free_unless_real(cpu, sel + i * ldt::AHINCR);
        }
        // It is still in the table in a state saved while the selectors
        // were a block of the heap (`global::mend_wing_blocks`).
        super::thhook::note(cpu, ldt::index(sel));
    }
}

fn wing_halftone_palette(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(crate::win32::wing_create_halftone_palette(cpu))
}

fn wing_halftone_brush(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    go(cpu, G, "CreateSolidBrush", &[args[1]], Vec::new())
}

/// SRCCOPY.
const SRCCOPY: u32 = 0x00CC_0020;

/// WinGStretchBlt: as WING32's, dropping rows and columns whatever the
/// destination's stretch mode, where GDI's StretchBlt merges a shrink's
/// pixels in BLACKONWHITE (`wing32::stretch_blt`). The WinG help
/// (WING.HLP, WinGStretchBlt, Comments) says it "uses the
/// STRETCH_DELETESCANS mode when expanding or shrinking an image".
fn wing_stretch_blt(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    crate::win32::wing_stretch_blt(cpu, args)
}

fn wing_bit_blt(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let mut all = args[..8].to_vec();
    all.push(SRCCOPY);
    go(cpu, G, "BitBlt", &all, Vec::new())
}

// 16-bit I/O procedures. WINMM's mmio keeps the procedures and calls
// them: a 16-bit one is installed and named in MMIOINFOs as its 32-bit
// slot (`thunk::proc32`), which calls it with a 16-bit MMIOINFO and the
// pointers its messages pass made 16:16 ones.

const MMIOM_READ: u32 = 0;
const MMIOM_WRITE: u32 = 1;
const MMIOM_OPEN: u32 = 3;
const MMIOM_RENAME: u32 = 6;
/// The size of an MMIOINFO16.
const INFO16_SIZE: u32 = 66;
/// What a 16-bit procedure is asked to read or write at once for a count
/// that doesn't fit a word, as mmio's own read of the whole file asks:
/// the procedure may take the count as a word, and the buffer's alias
/// covers 64 KB. A count that fits goes as it is, as Windows passes the
/// program's. Fewer bytes than were asked for is an answer mmio takes.
const IO16_MAX: u32 = 0x8000;
/// The most bytes of a file name copied to the 16-bit stack.
const NAME16_MAX: usize = 260;

/// mmioInstallIOProc(fccIOProc, pIOProc, dwFlags): WINMM's, with the
/// 16-bit procedure's 32-bit slot, and the 16-bit procedure given back.
fn mmio_install_io_proc(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[fcc, proc16, flags] = args else {
        unreachable!()
    };
    let slot = thunk::proc32(cpu, proc16, thunk::KIND_IOPROC, 0);
    if proc16 != 0 && slot == 0 {
        return Some(0);
    }
    let found = wmmio::mmio_install_io_proc(cpu, &[fcc, slot, flags])?;
    Some(thunk::thunk32_of(cpu, found).map_or(0, |t| t.target))
}

/// WINMM called the 32-bit slot of a 16-bit I/O procedure,
/// IOProc(lpmmioinfo, uMsg, lParam1, lParam2), stdcall: the procedure
/// runs with a 16-bit copy of the MMIOINFO on its stack, a file name
/// (MMIOM_OPEN, MMIOM_RENAME) copied there too, and the buffer of
/// MMIOM_READ and MMIOM_WRITE mapped as MapLS maps it. Other messages
/// pass their values as they are, as a program's own (MMIOM_USER and
/// up) come from mmioSendMessage as the program gave them.
pub(super) fn call_io_proc16(cpu: &mut Cpu, thunk: &super::Thunk) {
    let esp = cpu.esp();
    let [ret, info, msg, p1, p2] = [0, 4, 8, 12, 16].map(|o| r32(cpu, esp + o));
    let mut resume = Context::of(cpu);
    resume.eip = ret;
    resume.gpr[thunk::ESP] = esp + 20;
    let at = thunk::stack16_for(cpu, &resume);
    let mut stack = super::message::Stack16::new(cpu, at);
    let (info16, info16_at) = stack.alloc(INFO16_SIZE);
    io_info16(cpu, info, info16_at, thunk.target);
    let mut alias = 0;
    let (l1, l2) = match msg {
        MMIOM_OPEN | MMIOM_RENAME => {
            let mut names = [p1, p2];
            for (i, p) in names.iter_mut().enumerate() {
                if *p == 0 || (i == 1 && msg == MMIOM_OPEN) {
                    continue;
                }
                let mut bytes = super::string_bytes(cpu, *p, NAME16_MAX);
                bytes.push(0);
                let (p16, lin) = stack.alloc(bytes.len() as u32);
                super::poke(cpu, lin, &bytes);
                *p = p16;
            }
            (names[0], names[1])
        }
        MMIOM_READ | MMIOM_WRITE => {
            alias = super::flat::map_ls(cpu, p1);
            if alias == 0 && p1 != 0 {
                // No selector for the buffer: the call fails, as a
                // procedure's -1 says, rather than give it a null one.
                resume.gpr[thunk::EAX] = u32::MAX;
                crate::win32::system::load_context(cpu, &resume);
                return;
            }
            (alias, if p2 > 0xFFFF { IO16_MAX } else { p2 })
        }
        _ => (p1, p2),
    };
    let words = [
        (info16 >> 16) as u16,
        info16 as u16,
        msg as u16,
        (l1 >> 16) as u16,
        l1 as u16,
        (l2 >> 16) as u16,
        l2 as u16,
    ];
    let data = vec![info, info16_at, alias];
    let at = (stack.ss, stack.sp);
    thunk::call16_at(
        cpu,
        thunk.target,
        &words,
        0,
        resume,
        thunk::THEN_IO_PROC,
        data,
        at,
    );
}

/// Write the 32-bit MMIOINFO at `info` as the MMIOINFO16 at `at` for the
/// 16-bit procedure `proc16`: what a procedure reads (the flags, the
/// FOURCC, the error, the offsets, adwInfo and the handle), and no
/// buffer, which mmio keeps to itself.
fn io_info16(cpu: &mut Cpu, info: u32, at: u32, proc16: u32) {
    let f = |i: u32| r32(cpu, info + 4 * i);
    let dwords = [
        f(0),
        f(1),
        proc16,
        f(3) & 0xFFFF | (f(4) & 0xFFFF) << 16,
        f(5),
        0,
        0,
        0,
        0,
        f(10),
        f(11),
        f(12),
        f(13),
        f(14),
        f(15),
        f(16),
    ];
    let mut bytes: Vec<u8> = dwords.iter().flat_map(|d| d.to_le_bytes()).collect();
    bytes.extend_from_slice(&(f(17) as u16).to_le_bytes());
    super::poke(cpu, at, &bytes);
}

/// A 16-bit I/O procedure returned (`call_io_proc16`): what it changed of
/// its MMIOINFO (the error, the disk offset and adwInfo) goes back to
/// WINMM's, the buffer's alias goes, and WINMM gets the LRESULT.
pub(super) fn then_io_proc(
    cpu: &mut Cpu,
    value: u32,
    data: &[u32],
    _: &mut Context,
) -> Option<u32> {
    let &[info, at16, alias] = data else {
        return Some(value);
    };
    w32(cpu, info + 12, super::read_16(cpu, at16 + 12) as u32);
    for i in 0..4 {
        w32(cpu, info + 44 + 4 * i, r32(cpu, at16 + 40 + 4 * i));
    }
    if alias != 0 {
        super::flat::unmap_ls(cpu, alias);
    }
    Some(value)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cpu::CpuFlags;
    use crate::f80::F80;
    use crate::instructions::fpu::control::{fninit, set_status_word, status_word, tag_word};
    use crate::win32::user32::message::tests::win16_process;

    /// DeleteObject frees every selector of a WinG bitmap of more than 64
    /// KB, whatever limit the program set, and no other one. A block that
    /// got the selector after FreeSelector goes whole.
    #[test]
    fn a_deleted_wing_bitmaps_selectors_go_by_its_size() {
        const SIZE: u32 = 640 * 480;
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        win16_process(&mut cpu, &[1]);
        let cpu = &mut cpu;
        for limit in [0, SIZE - 1, 0xF_FFFF] {
            let sel = super::super::dpmi::alloc_selectors(cpu, 5);
            let next = super::super::dpmi::alloc_selectors(cpu, 1);
            assert!(super::super::dpmi::set_limit(cpu, sel, limit));
            cpu.bus.win32.win16.wing_bitmaps = vec![(0x40, u32::from(sel) << 16)];
            bitmap_freed(cpu, 0x40, SIZE);
            let left = |i: u16| cpu.bus.win32.win16.ldt.is_allocated(sel + 8 * i);
            assert_eq!([0, 1, 2, 3, 4].map(left), [false; 5]);
            assert!(cpu.bus.win32.win16.ldt.is_allocated(next));
            super::super::dpmi::free_selector(cpu, next);
        }

        let block = super::super::global::create_block(cpu, 0, 0x2_0000, 64, 0, false, true);
        let sel = super::super::global::handle_to_sel(block.unwrap());
        cpu.bus.win32.win16.wing_bitmaps = vec![(0x40, u32::from(sel) << 16)];
        bitmap_freed(cpu, 0x40, 64);
        assert!(super::super::global::get(cpu, sel).is_none());
        assert!(!cpu.bus.win32.win16.ldt.is_allocated(sel));

        // The system's selector of a real-mode segment stays.
        let real = super::super::dpmi::alloc_selectors(cpu, 1);
        cpu.bus.win32.win16.real_selectors.push((0x1234, real));
        cpu.bus.win32.win16.wing_bitmaps = vec![(0x40, u32::from(real) << 16)];
        bitmap_freed(cpu, 0x40, 64);
        assert!(cpu.bus.win32.win16.ldt.is_allocated(real));
    }

    /// What Windows 98 SE's WIN87EM did (fixtures/probe-win16-win87em).
    const WINDOWS_98: &str =
        include_str!("../../fixtures/probe-win16-win87em/results-win98se.txt");

    /// The word after ` name=` in a part of a line of the log.
    fn word(part: &str, name: &str) -> u16 {
        let at = part.find(&format!(" {name}=")).expect(name) + name.len() + 2;
        let text = part[at..].split_whitespace().next().unwrap();
        u16::from_str_radix(text, 16).unwrap()
    }

    /// The values on the coprocessor's stack in a part of a line, from
    /// the top: None for an empty register.
    fn stack(part: &str) -> Vec<Option<u128>> {
        let at = part.find(" st=").unwrap() + 4;
        let text = part[at..].split(' ').next().unwrap();
        let values = text.split(',').filter(|v| !v.is_empty());
        values.map(|v| u128::from_str_radix(v, 16).ok()).collect()
    }

    /// __fpMath's functions give what Windows 98 SE's do for each call of
    /// the probe, from the coprocessor's state that the log has before
    /// it. Visual Basic 3's `Int` (6, AX=0400h) once left 15.78 as it
    /// was, and Space Empires II stopped at the colour 16.
    #[test]
    fn fp_math_does_what_windows_98_s_win87em_does() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        crate::win32::user32::message::tests::win16_process(&mut cpu, &[1]);
        let mut calls = 0;
        for line in WINDOWS_98.lines().filter(|l| l.starts_with("call ")) {
            let (before, after) = line.split_once(" -> ").unwrap();
            let after = &format!(" {after}");
            let function: u16 = before.split(' ').nth(1).unwrap().parse().unwrap();
            fninit(&mut cpu);
            cpu.fpu_control = word(before, "cw");
            set_status_word(&mut cpu, word(before, "sw"));
            for (i, value) in stack(before).into_iter().enumerate() {
                if let Some(value) = value {
                    let at = (cpu.fpu_top + i) & 7;
                    let mut loaded = F80::new();
                    loaded.st = value;
                    cpu.fpu_set_reg(at, loaded);
                    cpu.fpu_tags[at] = crate::cpu::FPU_TAG_VALID;
                }
            }
            cpu.set_ax(word(before, "ax"));
            cpu.set_bx(function);
            cpu.set_cx(0xCCCC);
            cpu.set_dx(word(before, "dx"));
            if let Some(answer) = fp_math(&mut cpu, &[]) {
                cpu.set_ax(answer as u16);
                cpu.set_dx((answer >> 16) as u16);
            }
            let mut ours = vec![
                ("cf", cpu.get_cpu_flag(CpuFlags::CF) as u16),
                ("cw", cpu.fpu_control),
                ("sw", status_word(&cpu)),
                ("tw", tag_word(&cpu)),
            ];
            // Function 0's DX, function 3's AX and CX after most hold
            // values that the probe doesn't identify.
            // Function 0's BX is 4 the first time.
            if function != 3 {
                ours.push(("ax", cpu.ax()));
            }
            if function != 0 {
                ours.push(("dx", cpu.dx()));
                ours.push(("bx", cpu.bx()));
            }
            if matches!(function, 6 | 7 | 10) {
                ours.push(("cx", cpu.cx()));
            }
            for (name, ours) in ours {
                let theirs = word(after, name);
                assert_eq!(theirs, ours, "{name} ({ours:X} here) of {line}");
            }
            for (i, theirs) in stack(after).into_iter().enumerate() {
                let at = (cpu.fpu_top + i) & 7;
                if let Some(theirs) = theirs {
                    let here = cpu.fpu_reg(at).st;
                    assert_eq!(theirs, here, "ST({i}) ({here:020X} here) of {line}");
                }
            }
            calls += 1;
        }
        assert_eq!(calls, 298);
    }
}
