//! KERNEL: memory (the global and local heaps, selectors), modules and
//! their resources, tasks, files through DOS, and the profile and
//! string functions, which go on to KERNEL32's.

use super::builtin::{Api16, Def, cdecl, register, rust, value, variable, win32};
use super::ole2::{clipboard, link_moniker, lock_bytes, memory_stream, moniker, rot};
use super::thunk::{self, EBP, EDI, ESI, ESP};
use super::{
    Frame, MSDOS_MODULE_SENTINEL, dos, dpmi, global, ldt, local, module, resource, shapes, task,
};
use crate::cpu::{ATTR_DB, Cpu, Seg};
use crate::disk::LASTDRIVE;
use crate::dpmi::Context;
use crate::win32::advapi32;
use crate::win32::shims::Shim;
use crate::win32::shims::win31::gdi_heap;
use rust_dos_ne as ne;

pub static MODULE: Def = Def {
    name: "KERNEL",
    file: "KRNL386.EXE",
    apis: APIS,
    library: false,
};

/// The functions. Append only: a function's place is its id's.
static APIS: &[Api16] = &[
    // The system's own stubs.
    register("CallReturn16", 0, call_return16),
    register("Thunk16", 0, thunk16),
    register("DefaultVector", 0, dos::default_vector),
    // Exported.
    rust("FatalExit", 1, "w", fatal_exit),
    rust("ExitKernel", 2, "", fatal_exit),
    rust("GetVersion", 3, "", get_version),
    rust("LocalInit", 4, "www", local_init),
    rust("LocalAlloc", 5, "ww", local_alloc),
    rust("LocalReAlloc", 6, "www", local_realloc),
    rust("LocalFree", 7, "w", local_free),
    rust("LocalLock", 8, "w", local_lock),
    rust("LocalUnlock", 9, "w", local_unlock),
    rust("LocalSize", 10, "w", local_size),
    rust("LocalHandle", 11, "w", local_handle),
    rust("LocalFlags", 12, "w", local_flags),
    rust("LocalCompact", 13, "w", local_compact),
    rust("LocalNotify", 14, "l", zero),
    rust("GlobalAlloc", 15, "wl", global_alloc),
    rust("GlobalReAlloc", 16, "wlw", global_realloc),
    rust("GlobalFree", 17, "w", global_free),
    rust("GlobalLock", 18, "w", global_lock),
    rust("GlobalUnlock", 19, "w", global_unlock),
    rust("GlobalSize", 20, "w", global_size),
    rust("GlobalHandle", 21, "w", global_handle),
    rust("GlobalFlags", 22, "w", global_flags),
    rust("LockSegment", 23, "w", lock_segment),
    rust("UnlockSegment", 24, "w", unlock_segment),
    rust("GlobalCompact", 25, "l", global_compact),
    rust("GlobalFreeAll", 26, "w", global_free_all),
    rust("Yield", 29, "", yield16),
    rust("WaitEvent", 30, "w", wait_event),
    rust("PostEvent", 31, "w", post_event),
    rust("SetPriority", 32, "ws", zero),
    rust("LockCurrentTask", 33, "w", zero),
    rust("GetCurrentTask", 36, "", get_current_task),
    rust("GetCurrentPDB", 37, "", get_current_pdb),
    rust("LoadModule", 45, "pp", load_module),
    rust("FreeModule", 46, "w", free_library),
    rust("GetModuleHandle", 47, "S", get_module_handle),
    rust("GetModuleUsage", 48, "w", get_module_usage),
    rust("GetModuleFileName", 49, "wps", get_module_file_name),
    rust("GetProcAddress", 50, "wr", get_proc_address),
    rust("MakeProcInstance", 51, "Sw", make_proc_instance),
    rust("FreeProcInstance", 52, "S", zero),
    rust("GetInstanceData", 54, "www", get_instance_data),
    register("Catch", 55, catch),
    register("Throw", 56, throw),
    win32(
        "GetProfileInt",
        57,
        "pps",
        "KERNEL32.DLL",
        "GetProfileIntA",
        b'w',
    ),
    win32(
        "GetProfileString",
        58,
        "pppps",
        "KERNEL32.DLL",
        "GetProfileStringA",
        b'w',
    ),
    win32(
        "WriteProfileString",
        59,
        "ppp",
        "KERNEL32.DLL",
        "WriteProfileStringA",
        b'b',
    ),
    rust("FindResource", 60, "wrr", find_resource),
    rust("LoadResource", 61, "ww", load_resource),
    rust("LockResource", 62, "w", lock_resource),
    rust("FreeResource", 63, "w", free_resource),
    rust("AccessResource", 64, "ww", access_resource),
    rust("SizeofResource", 65, "ww", sizeof_resource),
    rust("AllocResource", 66, "wwl", alloc_resource),
    rust("SetResourceHandler", 67, "wrS", zero),
    rust("InitAtomTable", 68, "w", one),
    rust("FindAtom", 69, "S", find_atom),
    rust("AddAtom", 70, "S", add_atom),
    rust("DeleteAtom", 71, "w", delete_atom),
    rust("GetAtomName", 72, "wpw", get_atom_name),
    rust("GetAtomHandle", 73, "w", get_atom_handle),
    rust("OpenFile", 74, "ppw", open_file),
    rust("_lclose", 81, "w", lclose),
    rust("_lread", 82, "wpw", lread),
    rust("_lcreat", 83, "pw", lcreat),
    rust("_llseek", 84, "wlw", llseek),
    rust("_lopen", 85, "pw", lopen),
    rust("_lwrite", 86, "wpw", lwrite),
    rust("lstrcmp", 87, "pp", lstrcmp),
    rust("lstrcpy", 88, "SS", lstrcpy),
    rust("lstrcat", 89, "SS", lstrcat),
    rust("lstrlen", 90, "p", lstrlen),
    register("InitTask", 91, task::init_task),
    rust("GetTempDrive", 92, "w", get_temp_drive),
    rust("GetCodeHandle", 93, "S", get_code_handle),
    rust("DefineHandleTable", 94, "w", one),
    rust("LoadLibrary", 95, "p", load_library),
    rust("FreeLibrary", 96, "w", free_library),
    rust("GetTempFileName", 97, "wpwp", get_temp_file_name),
    rust("GetLastDiskChange", 98, "", zero),
    register("DOS3Call", 102, dos::dos3call),
    rust("GetCodeInfo", 104, "Sp", get_code_info),
    rust("GetExeVersion", 105, "", get_exe_version),
    rust("SetSwapAreaSize", 106, "w", set_swap_area_size),
    rust("SetErrorMode", 107, "w", set_error_mode),
    rust("GlobalWire", 111, "w", global_wire),
    rust("GlobalUnWire", 112, "w", global_unwire),
    value("__AHSHIFT", 113, |_| ldt::AHSHIFT),
    value("__AHINCR", 114, |_| ldt::AHINCR),
    rust("OutputDebugString", 115, "p", output_debug_string),
    rust("OldYield", 117, "", old_yield),
    rust("GetTaskQueueDS", 118, "", zero),
    rust("GetTaskQueueES", 119, "", zero),
    rust("UndefDynLink", 120, "", zero),
    rust("LocalShrink", 121, "ww", local_shrink),
    rust("IsTaskLocked", 122, "", zero),
    rust("KbdRst", 123, "", zero),
    rust("EnableKernel", 124, "", zero),
    rust("DisableKernel", 125, "", zero),
    win32(
        "GetPrivateProfileInt",
        127,
        "ppsp",
        "KERNEL32.DLL",
        "GetPrivateProfileIntA",
        b'w',
    ),
    win32(
        "GetPrivateProfileString",
        128,
        "ppppsp",
        "KERNEL32.DLL",
        "GetPrivateProfileStringA",
        b'w',
    ),
    win32(
        "WritePrivateProfileString",
        129,
        "pppp",
        "KERNEL32.DLL",
        "WritePrivateProfileStringA",
        b'b',
    ),
    rust("FileCDR", 130, "S", zero),
    rust("GetDOSEnvironment", 131, "", get_dos_environment),
    rust("GetWinFlags", 132, "", get_win_flags),
    rust("GetExePtr", 133, "w", get_exe_ptr),
    win32(
        "GetWindowsDirectory",
        134,
        "pw",
        "KERNEL32.DLL",
        "GetWindowsDirectoryA",
        b'w',
    ),
    win32(
        "GetSystemDirectory",
        135,
        "pw",
        "KERNEL32.DLL",
        "GetSystemDirectoryA",
        b'w',
    ),
    rust("GetDriveType", 136, "w", get_drive_type),
    rust("FatalAppExit", 137, "wp", fatal_app_exit),
    rust("GetHeapSpaces", 138, "w", get_heap_spaces),
    rust("SetSigHandler", 140, "SSSww", zero),
    rust("GetProfileSectionNames", 142, "pw", zero),
    rust("GetNumTasks", 152, "", get_num_tasks),
    rust("GlobalNotify", 154, "S", zero),
    rust("GetTaskDS", 155, "", get_task_ds),
    rust("LimitEMSPages", 156, "l", zero),
    rust("GetCurPID", 157, "l", zero),
    rust("IsWinOldApTask", 158, "w", zero),
    rust("GlobalHandleNoRIP", 159, "w", global_handle),
    rust("LocalCountFree", 161, "", local_count_free),
    rust("LocalHeapSize", 162, "", local_heap_size),
    rust("GlobalLRUOldest", 163, "w", same),
    rust("GlobalLRUNewest", 164, "w", same),
    rust("A20Proc", 165, "w", zero),
    rust("WinExec", 166, "pw", win_exec),
    rust("GetExpWinVer", 167, "w", get_exp_win_ver),
    rust("DirectResAlloc", 168, "www", direct_res_alloc),
    rust("GetFreeSpace", 169, "w", get_free_space),
    rust("AllocCStoDSAlias", 170, "w", alloc_cs_to_ds_alias),
    rust("AllocDStoCSAlias", 171, "w", alloc_ds_to_cs_alias),
    rust("AllocAlias", 172, "w", alloc_cs_to_ds_alias),
    value("__ROMBIOS", 173, |cpu| task::real_selector(cpu, 0xF000)),
    value("__A000H", 174, |cpu| task::real_selector(cpu, 0xA000)),
    rust("AllocSelector", 175, "w", alloc_selector),
    rust("FreeSelector", 176, "w", free_selector),
    rust("PrestoChangoSelector", 177, "ww", presto_chango_selector),
    value("__WINFLAGS", 178, |_| WIN_FLAGS as u16),
    value("__D000H", 179, |cpu| task::real_selector(cpu, 0xD000)),
    rust("LongPtrAdd", 180, "ll", zero),
    value("__B000H", 181, |cpu| task::real_selector(cpu, 0xB000)),
    value("__B800H", 182, |cpu| task::real_selector(cpu, 0xB800)),
    value("__0000H", 183, |cpu| task::real_selector(cpu, 0x0000)),
    rust("GlobalDOSAlloc", 184, "l", global_dos_alloc),
    rust("GlobalDOSFree", 185, "w", global_dos_free),
    rust("GetSelectorBase", 186, "w", get_selector_base),
    rust("SetSelectorBase", 187, "wl", set_selector_base),
    rust("GetSelectorLimit", 188, "w", get_selector_limit),
    rust("SetSelectorLimit", 189, "wl", set_selector_limit),
    value("__E000H", 190, |cpu| task::real_selector(cpu, 0xE000)),
    rust("GlobalPageLock", 191, "w", global_page_lock),
    rust("GlobalPageUnlock", 192, "w", global_page_unlock),
    value("__0040H", 193, |cpu| task::real_selector(cpu, 0x0040)),
    value("__F000H", 194, |cpu| task::real_selector(cpu, 0xF000)),
    value("__C000H", 195, |cpu| task::real_selector(cpu, 0xC000)),
    rust("SelectorAccessRights", 196, "www", selector_access_rights),
    rust("GlobalFix", 197, "w", global_fix),
    rust("GlobalUnfix", 198, "w", global_unfix),
    rust("SetHandleCount", 199, "w", set_handle_count),
    rust("ValidateFreeSpaces", 200, "", zero),
    rust("DebugBreak", 203, "", zero),
    rust("SwapRecording", 204, "w", zero),
    rust("CVWBreak", 205, "", zero),
    rust("AllocSelectorArray", 206, "w", alloc_selector_array),
    rust("IsDBCSLeadByte", 207, "w", is_dbcs_lead_byte),
    rust("IsTask", 320, "w", is_task),
    rust("IsROMModule", 323, "w", zero),
    rust("LogError", 324, "wS", zero),
    rust("LogParamError", 325, "wSS", zero),
    rust("IsROMFile", 326, "w", zero),
    rust("IsBadReadPtr", 334, "Sw", is_bad_ptr),
    rust("IsBadWritePtr", 335, "Sw", is_bad_ptr),
    rust("IsBadCodePtr", 336, "S", is_bad_code_ptr),
    rust("IsBadStringPtr", 337, "Sw", is_bad_string_ptr),
    rust("IsSharedSelector", 345, "w", zero),
    rust("IsBadHugeReadPtr", 346, "Sl", is_bad_ptr),
    rust("IsBadHugeWritePtr", 347, "Sl", is_bad_ptr),
    rust("hmemcpy", 348, "ppl", hmemcpy),
    rust("_hread", 349, "wpl", lread),
    rust("_hwrite", 350, "wpl", lwrite),
    rust("lstrcpyn", 353, "SSw", lstrcpyn),
    rust("GetAppCompatFlags", 354, "w", zero),
    rust("GetWinDebugInfo", 355, "pw", zero),
    rust("SetWinDebugInfo", 356, "p", zero),
    rust("FarSetOwner", 403, "ww", far_set_owner),
    rust("RegOpenKey", 217, "lpp", reg_open_key),
    rust("RegCreateKey", 218, "lpp", reg_create_key),
    rust("RegDeleteKey", 219, "lp", reg_delete_key),
    rust("RegCloseKey", 220, "l", reg_close_key),
    rust("RegSetValue", 221, "lplpl", reg_set_value),
    rust("RegDeleteValue", 222, "lp", reg_delete_value),
    rust("RegEnumValue", 223, "llpppppp", reg_enum_value),
    rust("RegQueryValue", 224, "lppp", reg_query_value),
    rust("RegQueryValueEx", 225, "lppppp", reg_query_value_ex),
    rust("RegSetValueEx", 226, "lpllpl", reg_set_value_ex),
    rust("RegFlushKey", 227, "l", reg_flush_key),
    rust("RegEnumKey", 216, "llpl", reg_enum_key),
    rust("GetSetKernelDOSProc", 311, "S", zero),
    rust("GetModuleName", 27, "wpw", get_module_name),
    rust("GetCurrentDirectory", 411, "lp", get_current_directory),
    rust("SetCurrentDirectory", 412, "p", set_current_directory),
    // Flat thunks (flat.rs).
    register("C16ThkSL01", 631, super::flat::c16_thk_sl01),
    rust("ThunkConnect16", 651, "SSwlSSw", super::flat::thunk_connect16),
    // The functions a self-loading module's loader gets in its table
    // (module.rs), and the one it patches its code segments with.
    rust("MyAlloc", 668, "www", my_alloc),
    rust("EntryAddrProc", 667, "ww", entry_addr_proc),
    rust("PatchCodeHandle", 110, "w", patch_code_handle),
    // Saved states keep the stubs in this order: new functions go after
    // the others (src/win32/stub_tables.rs).
    cdecl("_DebugOutput", 328, "wS", debug_output),
    rust("DirectedYield", 150, "w", directed_yield),
    // The generic thunks: 16-bit code loads a Win32 DLL into its process
    // and calls its functions.
    win32(
        "LoadLibraryEx32W",
        513,
        "pll",
        "KERNEL32.DLL",
        "LoadLibraryExA",
        b'l',
    ),
    win32(
        "FreeLibrary32W",
        514,
        "l",
        "KERNEL32.DLL",
        "FreeLibrary",
        b'b',
    ),
    win32(
        "GetProcAddress32W",
        515,
        "lr",
        "KERNEL32.DLL",
        "GetProcAddress",
        b'l',
    ),
    rust("GetVDMPointer32W", 516, "lw", get_vdm_pointer32w),
    register("CallProc32W", 517, call_proc32w),
    cdecl("_CallProcEx32W", 518, "lll", call_proc_ex32w),
    rust("SwitchStackTo", 108, "www", switch_stack_to),
    rust("SwitchStackBack", 109, "", switch_stack_back),
    // The system's own, after the exported ones, as the table only grows
    // at its end.
    register("VddPmApi", 0, super::vdd::call),
    register("MsDosExtensions", 0, dos::ms_dos_extensions),
    register("BootTask", 0, boot_task),
    variable("THHOOK", 332, &[0; super::thhook::SIZE]),
    // The table of a self-loading module's loader has it, no ordinal.
    rust("LoaderSetOwner", 0, "ww", loader_set_owner),
    // Use KERNEL's reserved slots in states with an older OLE2 image.
    cdecl("ClipboardObjectQueryInterface", 0, "lll", clipboard::query_interface),
    cdecl("ClipboardEnumQueryInterface", 0, "lll", clipboard::enum_query_interface),
    cdecl("ClipboardAddRef", 0, "l", clipboard::add_ref),
    cdecl("ClipboardRelease", 0, "l", clipboard::release),
    cdecl("ClipboardGetData", 0, "lll", clipboard::get_data),
    cdecl("ClipboardGetDataHere", 0, "lll", clipboard::get_data_here),
    cdecl("ClipboardQueryGetData", 0, "ll", clipboard::query_get_data),
    cdecl("ClipboardGetCanonicalFormat", 0, "lll", clipboard::canonical_format),
    cdecl("ClipboardSetData", 0, "lllw", clipboard::set_data),
    cdecl("ClipboardEnumFormats", 0, "lll", clipboard::enum_formats),
    cdecl("ClipboardDAdvise", 0, "lllll", clipboard::advise),
    cdecl("ClipboardDUnadvise", 0, "ll", clipboard::advise_not_supported),
    cdecl("ClipboardEnumDAdvise", 0, "ll", clipboard::enum_advise),
    cdecl("ClipboardEnumNext", 0, "llll", clipboard::enum_next),
    cdecl("ClipboardEnumSkip", 0, "ll", clipboard::enum_skip),
    cdecl("ClipboardEnumReset", 0, "l", clipboard::enum_reset),
    cdecl("ClipboardEnumClone", 0, "ll", clipboard::enum_clone),
    cdecl("FileMonikerQueryInterface", 0, "lll", moniker::query_interface),
    cdecl("FileMonikerGetClassID", 0, "ll", moniker::get_class_id),
    cdecl("FileMonikerIsDirty", 0, "l", moniker::is_dirty),
    cdecl("FileMonikerGetSizeMax", 0, "ll", moniker::get_size_max),
    cdecl("FileMonikerIsEqual", 0, "ll", moniker::is_equal),
    cdecl("FileMonikerHash", 0, "ll", moniker::hash),
    cdecl("FileMonikerGetDisplayName", 0, "llll", moniker::get_display_name),
    cdecl("FileMonikerIsSystemMoniker", 0, "ll", moniker::is_system_moniker),
    cdecl("FileMonikerUnsupported", 0, "l", moniker::unsupported),
    cdecl("RunningObjectsQueryInterface", 0, "lll", rot::query_interface),
    cdecl("RunningObjectsRegister", 0, "lllll", rot::register),
    cdecl("RunningObjectsRevoke", 0, "ll", rot::revoke),
    cdecl("RunningObjectsIsRunning", 0, "ll", rot::is_running),
    cdecl("RunningObjectsGetObject", 0, "lll", rot::get_object),
    cdecl("LockBytesQueryInterface", 0, "lll", lock_bytes::query_interface),
    cdecl("LockBytesRelease", 0, "l", lock_bytes::release),
    cdecl("LockBytesReadAt", 0, "llllll", lock_bytes::read_at),
    cdecl("LockBytesWriteAt", 0, "llllll", lock_bytes::write_at),
    cdecl("LockBytesFlush", 0, "l", lock_bytes::no_action),
    cdecl("LockBytesSetSize", 0, "lll", lock_bytes::set_size),
    cdecl("LockBytesLockRegion", 0, "llllll", lock_bytes::no_action),
    cdecl("LockBytesUnlockRegion", 0, "llllll", lock_bytes::no_action),
    cdecl("LockBytesStat", 0, "lll", lock_bytes::stat),
    cdecl("MemoryStreamQueryInterface", 0, "lll", memory_stream::query_interface),
    cdecl("MemoryStreamRelease", 0, "l", memory_stream::release),
    cdecl("MemoryStreamRead", 0, "llll", memory_stream::read),
    cdecl("MemoryStreamWrite", 0, "llll", memory_stream::write),
    cdecl("MemoryStreamSeek", 0, "lllll", memory_stream::seek),
    cdecl("MemoryStreamSetSize", 0, "lll", memory_stream::set_size),
    cdecl("MemoryStreamCopyTo", 0, "llllll", memory_stream::copy_to),
    cdecl("MemoryStreamCommit", 0, "ll", memory_stream::no_action),
    cdecl("MemoryStreamRevert", 0, "l", memory_stream::no_action),
    cdecl("MemoryStreamLockRegion", 0, "llllll", memory_stream::lock_region),
    cdecl("MemoryStreamUnlockRegion", 0, "llllll", memory_stream::lock_region),
    cdecl("MemoryStreamStat", 0, "lll", memory_stream::stat),
    cdecl("MemoryStreamClone", 0, "ll", memory_stream::clone_stream),
    cdecl("FileMonikerSave", 0, "lll", moniker::save),
    cdecl("LinkMonikerQueryInterface", 0, "lll", link_moniker::query_moniker),
    cdecl("LinkMonikerGetClassID", 0, "ll", link_moniker::class_id),
    cdecl("LinkMonikerSave", 0, "lll", link_moniker::save),
    cdecl("LinkMonikerGetSizeMax", 0, "ll", link_moniker::size_max),
    cdecl("LinkMonikerGetDisplayName", 0, "llll", link_moniker::display_name),
    cdecl("LinkMonikerIsSystemMoniker", 0, "ll", link_moniker::system_kind),
    cdecl("BindContextQueryInterface", 0, "lll", link_moniker::query_bind_ctx),
    cdecl("BindContextGetRunningObjectTable", 0, "ll", link_moniker::get_running_table),
];

/// GetWinFlags': protected mode, 386 enhanced mode, a 486 with a
/// coprocessor, and paging (WF_PAGING), which Windows 95 and 98 always
/// have in enhanced mode. A setup that installs Win32s, such as
/// Monopoly CD-ROM's, stops without it ("Win32s requires Virtual
/// Memory").
const WIN_FLAGS: u32 = 0x0001 | 0x0008 | 0x0020 | 0x0400 | 0x0800;

fn zero(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(0)
}

fn one(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(1)
}

fn same(_: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(args[0])
}

// The registry. Windows 95's KERNEL and SHELL have the same functions,
// on the one registry the Win32 functions use; a 16-bit program's
// HKEY_CLASSES_ROOT is 1 (and 0 is taken for it), the other predefined
// keys those of Win32. The rest is ADVAPI32's (advapi32.rs), as Wine's
// KRNL386 calls it.

/// The Win32 key of the 16-bit `hkey`.
fn hkey32(hkey: u32) -> u32 {
    match hkey {
        0 | 1 => crate::win32::registry::HKEY_CLASSES_ROOT,
        _ => hkey,
    }
}

/// `f`, ADVAPI32's function, with the key of `args[0]` made Win32's.
fn reg(cpu: &mut Cpu, args: &[u32], f: fn(&mut Cpu, &[u32]) -> Option<u32>) -> Option<u32> {
    let mut args = args.to_vec();
    args[0] = hkey32(args[0]);
    f(cpu, &args)
}

pub(super) fn reg_open_key(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    reg(cpu, args, advapi32::reg_open_key)
}

pub(super) fn reg_create_key(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    reg(cpu, args, advapi32::reg_create_key)
}

pub(super) fn reg_delete_key(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    reg(cpu, args, advapi32::reg_delete_key)
}

pub(super) fn reg_close_key(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    reg(cpu, args, advapi32::reg_close_key)
}

/// RegSetValue(hkey, lpszSubKey, fdwType, lpszValue, cb): the value is
/// a string, whatever cb says.
pub(super) fn reg_set_value(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    reg(cpu, args, advapi32::reg_set_value)
}

pub(super) fn reg_delete_value(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    reg(cpu, args, advapi32::reg_delete_value)
}

pub(super) fn reg_enum_value(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    reg(cpu, args, advapi32::reg_enum_value)
}

/// RegQueryValue(hkey, lpszSubKey, lpszValue, lpcb): only the low word
/// of the size at lpcb counts, as programs made for Windows 3.1 set
/// only that.
pub(super) fn reg_query_value(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let size = args[3];
    if size != 0 {
        let room = super::read_32(cpu, size) & 0xFFFF;
        super::write_32(cpu, size, room);
    }
    reg(cpu, args, advapi32::reg_query_value)
}

pub(super) fn reg_query_value_ex(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    reg(cpu, args, advapi32::reg_query_value_ex)
}

pub(super) fn reg_set_value_ex(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    reg(cpu, args, advapi32::reg_set_value_ex)
}

pub(super) fn reg_flush_key(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    reg(cpu, args, advapi32::reg_flush_key)
}

pub(super) fn reg_enum_key(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    reg(cpu, args, advapi32::reg_enum_key)
}

fn call_return16(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    thunk::call_return16(cpu);
    None
}

fn thunk16(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    thunk::thunk16_trap(cpu);
    None
}

/// The running task's handle (its TDB's selector), or 0.
fn current_handle(cpu: &Cpu) -> u16 {
    super::current_task(cpu).map_or(0, |t| cpu.bus.win32.win16.tasks[t].handle)
}

fn fatal_exit(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let code = args.first().copied().unwrap_or(0) as u16;
    cpu.bus.log_string(&format!("[W16] FatalExit({:X})", code));
    task::exit(cpu, code, &Context::of(cpu));
    None
}

/// GetVersion: Windows 95's Windows version for 16-bit programs (3.95)
/// in the low word, and in the high word the DOS version that INT 21h
/// AH=30h gives. A task with the shim `Win31Version` gets Windows 3.1's,
/// 3.10 (win32/shims/win31.rs).
fn get_version(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    let dos = cpu.bus.dos_version;
    let windows = if has_win31_version(cpu) {
        0x0A03
    } else {
        0x5F03
    };
    Some((dos.major as u32) << 24 | (dos.minor as u32) << 16 | windows)
}

/// Whether the running task has the shim `Win31Version`, which gives it
/// Windows 3.1's version: from GetVersion, and from INT 2Fh AX=1600h
/// (dos.rs).
pub(super) fn has_win31_version(cpu: &Cpu) -> bool {
    super::has_task_shim(cpu, Shim::Win31Version)
}

// The local heap: DS's.

fn local_init(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(local::init(cpu, args[0] as u16, args[1] as u16, args[2] as u16) as u32)
}

fn local_alloc(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let ds = cpu.ds();
    Some(local::alloc(cpu, ds, args[0] as u16, args[1] as u16) as u32)
}

fn local_realloc(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let ds = cpu.ds();
    Some(local::realloc(cpu, ds, args[0] as u16, args[1] as u16, args[2] as u16) as u32)
}

fn local_free(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let ds = cpu.ds();
    Some(local::free(cpu, ds, args[0] as u16) as u32)
}

/// LocalLock: a near pointer, DX the segment's selector.
fn local_lock(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let ds = cpu.ds();
    let offset = local::lock(cpu, ds, args[0] as u16);
    Some(if offset == 0 {
        0
    } else {
        (ds as u32) << 16 | offset as u32
    })
}

fn local_unlock(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let ds = cpu.ds();
    Some(local::unlock(cpu, ds, args[0] as u16) as u32)
}

fn local_size(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let ds = cpu.ds();
    Some(local::size(cpu, ds, args[0] as u16) as u32)
}

fn local_handle(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let ds = cpu.ds();
    Some(local::handle(cpu, ds, args[0] as u16) as u32)
}

fn local_flags(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let ds = cpu.ds();
    Some(local::flags(cpu, ds, args[0] as u16) as u32)
}

fn local_compact(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    let ds = cpu.ds();
    Some(local::compact(cpu, ds) as u32)
}

fn local_shrink(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let sel = if args[0] == 0 {
        cpu.ds()
    } else {
        args[0] as u16
    };
    Some(local::heap_size(cpu, sel) as u32)
}

fn local_count_free(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    let ds = cpu.ds();
    Some(local::count_free(cpu, ds) as u32)
}

fn local_heap_size(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    let ds = cpu.ds();
    Some(local::heap_size(cpu, ds) as u32)
}

// The global heap.

/// GlobalAlloc(flags, size): a block the running task owns, which goes
/// when the task ends. A GMEM_DDESHARE block is the calling code's
/// module's instead, as in Windows 3.1, and stays until that module is
/// freed: a DLL keeps its shared blocks whichever task it ran for, as
/// the Borland runtime's heap in a DLL does with the blocks it chains
/// together (Memphis Math's MEMPHDB.DLL walked into a block freed with
/// the task that had asked for it).
fn global_alloc(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let flags = args[0] as u16;
    let caller = if flags & global::GMEM_DDESHARE != 0 {
        caller_module(cpu)
    } else {
        None
    };
    let owner = caller.unwrap_or_else(|| current_handle(cpu));
    Some(global::alloc(cpu, flags, args[1], owner, false) as u32)
}

/// The module whose code called the function running now: the one its
/// far return address is in.
fn caller_module(cpu: &mut Cpu) -> Option<u16> {
    let base = cpu.seg_cache(Seg::SS).base;
    let ret = cpu.bus.guest_read_32(base.wrapping_add(cpu.sp() as u32));
    let index = super::module_index(cpu, (ret >> 16) as u16)?;
    Some(cpu.bus.win32.win16.modules[index].handle)
}

fn global_realloc(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let h = shapes::block(cpu, args[0] as u16);
    let new = global::realloc(cpu, h, args[1], args[2] as u16);
    Some(shapes::moved(cpu, h, new) as u32)
}

fn global_free(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let h = args[0] as u16;
    Some(if h == 0 || shapes::free(cpu, h) || global::free(cpu, h) {
        0
    } else {
        h as u32
    })
}

/// GlobalLock: the block's first byte. Only a discardable block counts
/// GlobalLock and GlobalUnlock, where GlobalWire and GlobalFix count for
/// every block that isn't discarded (fixtures/probe-win16-globalunwire).
/// A selector that is no block's, a copy AllocSelector made or a WinG
/// bitmap's, gives itself (fixtures/probe-win16-task-psp).
fn global_lock(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let h = shapes::block(cpu, args[0] as u16);
    gdi_heap::reached(cpu, h);
    if cpu.bus.win32.win16.ldt.is_allocated(h)
        && super::selector_base(cpu, h).is_some()
        && !global::in_block(cpu, h)
    {
        return Some(u32::from(h) << 16);
    }
    let sel = resource::lock_global(cpu, h);
    Some((sel as u32) << 16)
}

/// GlobalWire: as GlobalLock's result, but a discarded block gives its
/// handle for the selector (fixtures/probe-win16-globalunwire).
fn global_wire(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let h = shapes::block(cpu, args[0] as u16);
    gdi_heap::reached(cpu, h);
    let sel = match discarded(cpu, h) {
        Some(handle) => handle,
        None => global::lock(cpu, h),
    };
    Some((sel as u32) << 16)
}

/// The handle of the block `h` if it is discarded.
fn discarded(cpu: &Cpu, h: u16) -> Option<u16> {
    global::get(cpu, h)
        .filter(|a| a.base == 0)
        .map(|a| a.handle)
}

/// GlobalUnlock: the locks left of a discardable block, and 0 for the rest.
fn global_unlock(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let h = shapes::block(cpu, args[0] as u16);
    Some(match counts_locks(cpu, h) {
        true => global::unlock(cpu, h) as u32,
        false => 0,
    })
}

/// Whether GlobalLock, LockSegment and their opposites count for the block
/// `h`: it is discardable (fixtures/probe-win16-globalunwire).
fn counts_locks(cpu: &Cpu, h: u16) -> bool {
    global::flags(cpu, h) & global::GMEM_DISCARDABLE != 0
}

/// GlobalUnWire: 0 while the block is still locked, and FFFFh once it
/// isn't. EcoQuest 2 calls it until it gives that. 0 for no block, and the
/// handle of a discarded one (fixtures/probe-win16-globalunwire).
fn global_unwire(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let h = shapes::block(cpu, args[0] as u16);
    if let Some(handle) = discarded(cpu, h) {
        return Some(handle as u32);
    }
    let free = global::get(cpu, h).is_some() && global::unlock(cpu, h) == 0;
    Some(if free { 0xFFFF } else { 0 })
}

fn global_size(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let h = shapes::block(cpu, args[0] as u16);
    Some(global::size(cpu, h))
}

/// GlobalHandle: the handle in AX, the selector in DX.
fn global_handle(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let h = shapes::block(cpu, args[0] as u16);
    gdi_heap::reached(cpu, h);
    let h = global::handle_of(cpu, h);
    Some(if h == 0 {
        0
    } else {
        (global::handle_to_sel(h) as u32) << 16 | shapes::handle(cpu, h) as u32
    })
}

fn global_flags(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let h = shapes::block(cpu, args[0] as u16);
    Some(global::flags(cpu, h) as u32)
}

/// LockSegment(selector): the block's handle, or 0 for no block
/// (fixtures/probe-win16-globalunwire). -1 is DS's.
fn lock_segment(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let sel = if args[0] as u16 == 0xFFFF {
        cpu.ds()
    } else {
        args[0] as u16
    };
    gdi_heap::reached(cpu, sel);
    let h = global::handle_of(cpu, sel);
    if counts_locks(cpu, h) {
        global::fix(cpu, h);
    }
    Some(shapes::handle(cpu, h) as u32)
}

fn unlock_segment(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let sel = if args[0] as u16 == 0xFFFF {
        cpu.ds()
    } else {
        args[0] as u16
    };
    let h = global::handle_of(cpu, sel);
    if counts_locks(cpu, h) {
        global::unlock(cpu, h);
    }
    Some(shapes::handle(cpu, h) as u32)
}

/// What the memory manager says of the machine's memory, in pages, as
/// TOOLHELP's MemManInfo and DPMI's function 0500h give it on Windows
/// 98 SE (fixtures/probe-win16-memmaninfo): the fields of both, in
/// their order, the largest free block's bytes first. The two differ in
/// the ninth, the swap file's pages: MemManInfo gives as many as the RAM
/// has (`swap_file_pages`), DPMI all it may grow to (`page_file_pages`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MemoryInfo {
    pub largest_free: u32,
    pub max_pages_available: u32,
    pub max_pages_lockable: u32,
    pub total_linear_pages: u32,
    pub total_unlocked_pages: u32,
    pub free_pages: u32,
    pub total_pages: u32,
    pub free_linear_pages: u32,
    pub swap_file_pages: u32,
    pub page_file_pages: u32,
}

impl MemoryInfo {
    /// Its fields as MEMMANINFO has them.
    pub fn fields(&self) -> [u32; 9] {
        [
            self.largest_free,
            self.max_pages_available,
            self.max_pages_lockable,
            self.total_linear_pages,
            self.total_unlocked_pages,
            self.free_pages,
            self.total_pages,
            self.free_linear_pages,
            self.swap_file_pages,
        ]
    }

    /// Its fields as the structure of DPMI's function 0500h has them.
    pub fn dpmi_fields(&self) -> [u32; 9] {
        let mut fields = self.fields();
        fields[8] = self.page_file_pages;
        fields
    }
}

/// The memory as Windows 98 SE reports it to a Win16 program
/// (fixtures/probe-win16-memmaninfo), from the built-in Windows' pool of
/// physical pages and its page file. There, with 64 MB and with 128, the
/// total is the machine's pages, the swap file is as large, and what can
/// be allocated (MaxPagesAvailable and FreeLinearSpace, and in bytes
/// LargestFreeBlock) is both together, though the swap file can grow far
/// past that and GlobalMemoryStatus says so. Here it is that too, or
/// what a program can commit (`Pool::commit_room`) once that is less.
/// The linear space is the memory's pages and all those the swap file may
/// grow to (about 461260 there with 16 to 128 MB), which DPMI 0500h gives
/// as the swap file's. The lockable and unlocked pages are about as many
/// as the free ones. The probe's README lists each figure that differs.
pub fn memory_info(cpu: &Cpu) -> MemoryInfo {
    let page = crate::win32::memory::PAGE;
    let total = cpu.bus.ram().len() as u32 / page;
    // A process's memory comes from the pool, which the built-in
    // Windows takes before it loads a process (`create_process_from`),
    // so a Win16 program never runs without one. A machine made for a
    // unit test may have none, and then only the RAM is known.
    let Some(pool) = cpu.bus.win32.pool() else {
        return MemoryInfo {
            total_pages: total,
            ..MemoryInfo::default()
        };
    };
    let free = pool.available() / page;
    let file = pool.page_file.size;
    let swap = file.min(total);
    let room = pool.commit_room().min(total + swap);
    MemoryInfo {
        largest_free: room.saturating_mul(page),
        max_pages_available: room,
        max_pages_lockable: free,
        total_linear_pages: file.saturating_add(total),
        total_unlocked_pages: free.saturating_add(pool.page_file.pageable_len() as u32),
        free_pages: free,
        total_pages: total,
        free_linear_pages: room,
        swap_file_pages: swap,
        page_file_pages: file,
    }
}

/// GetFreeSpace's bytes: what can be allocated, but no more than the
/// machine's memory, as Windows 98 SE answers with the size of its
/// memory while as much again is free in its swap file.
pub fn free_space(cpu: &Cpu) -> u32 {
    let info = memory_info(cpu);
    info.max_pages_available
        .min(info.total_pages)
        .saturating_mul(crate::win32::memory::PAGE)
}

/// GlobalCompact(minimum): what GetFreeSpace gives, no more than
/// GlobalAlloc's limit of 16 MB less 64 KB, as Windows 98 SE answers with
/// 16 MB of RAM and with more (fixtures/probe-win16-memmaninfo).
fn global_compact(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(free_space(cpu).min(global::MAX_ALLOC))
}

fn get_free_space(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(free_space(cpu))
}

/// GlobalFreeAll(owner): the blocks with that owner go, the running task's
/// PDB's with 0 (fixtures/probe-win16-task-psp).
fn global_free_all(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let owner = if args[0] == 0 {
        super::current_task(cpu).map_or(0, |t| cpu.bus.win32.win16.tasks[t].psp)
    } else {
        args[0] as u16
    };
    global::free_all(cpu, owner);
    Some(0)
}

/// GlobalFix and GlobalUnfix have no result, but leave the block's handle in
/// AX (fixtures/probe-win16-globalunwire).
fn global_fix(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let h = shapes::block(cpu, args[0] as u16);
    gdi_heap::reached(cpu, h);
    global::fix(cpu, h);
    let h = global::handle_of(cpu, h);
    Some(shapes::handle(cpu, h) as u32)
}

fn global_unfix(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let h = shapes::block(cpu, args[0] as u16);
    global::unlock(cpu, h);
    let h = global::handle_of(cpu, h);
    Some(shapes::handle(cpu, h) as u32)
}

/// GlobalPageLock(selector): the block's page locks, this one included.
fn global_page_lock(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let h = shapes::block(cpu, args[0] as u16);
    Some(global::page_lock(cpu, h) as u32)
}

fn global_page_unlock(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let h = shapes::block(cpu, args[0] as u16);
    Some(global::page_unlock(cpu, h) as u32)
}

/// GlobalDosAlloc(bytes): a fixed global block of conventional memory,
/// its paragraph in the high word and its selector in the low one. The
/// block is whole 32-byte units, as GlobalAlloc's are: Windows 98 SE gives
/// 13 bytes a selector with the limit 1Fh and GlobalSize 20h
/// (fixtures/probe-win16-globaldosalloc), and Battle Isle: The Andosia
/// War's thunk DLL writes a request's fields up to offset 19h of such a
/// block. A request for more than FFFE0h bytes fails: no block of
/// conventional memory is that large.
fn global_dos_alloc(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Ok(paras) = u16::try_from(args[0].max(1).div_ceil(32) * 2) else {
        return Some(0);
    };
    let psp = cpu.bus.win32.psp;
    let Ok(seg) = crate::mcb::alloc(&mut cpu.bus, psp, paras) else {
        return Some(0);
    };
    let owner = current_handle(cpu);
    let base = (seg as u32) << 4;
    let size = paras as u32 * 16;
    match global::create_block(cpu, global::GMEM_FIXED, base, size, owner, false, true) {
        Some(sel) => Some((seg as u32) << 16 | sel as u32),
        None => {
            let _ = crate::mcb::free(&mut cpu.bus, seg);
            Some(0)
        }
    }
}

/// GlobalDosFree(selector): 0, or the selector when it isn't a block
/// GlobalDosAlloc gave.
fn global_dos_free(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let sel = args[0] as u16;
    let dos =
        global::get(cpu, sel).filter(|a| a.fixed_memory && a.base < 0x10_0000 && a.base & 0xF == 0);
    let Some(a) = dos else {
        return Some(sel as u32);
    };
    let _ = crate::mcb::free(&mut cpu.bus, (a.base >> 4) as u16);
    global::free(cpu, sel);
    Some(0)
}

/// GetHeapSpaces(module): the free bytes of the local heap in the
/// module's automatic data segment (the low word) and the heap's size.
/// The system's modules have no heaps here, so they say 64 KB, all
/// free, for the programs that work out USER's and GDI's free percent.
/// A module without an automatic data segment of its own has DS's.
fn get_heap_spaces(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let handle = args[0] as u16;
    if handle == MSDOS_MODULE_SENTINEL {
        return Some(0);
    }
    let module = super::module_index(cpu, handle).map(|i| &cpu.bus.win32.win16.modules[i]);
    if module.is_some_and(|m| m.builtin.is_some()) {
        return Some(0xFFFF_FFFF);
    }
    let ds = match module.map_or(0, |m| m.dgroup) {
        0 => cpu.ds(),
        dgroup => global::handle_to_sel(dgroup),
    };
    let size = local::heap_size(cpu, ds) as u32;
    let free = local::count_free(cpu, ds) as u32;
    Some(size << 16 | free)
}

// Selectors.

fn alloc_selector(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(dpmi::alloc_run(cpu, args[0] as u16) as u32)
}

fn alloc_selector_array(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(dpmi::alloc_selectors(cpu, args[0] as u16) as u32)
}

fn free_selector(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let sel = args[0] as u16;
    Some(if dpmi::free_run(cpu, sel) {
        0
    } else {
        sel as u32
    })
}

fn alloc_cs_to_ds_alias(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(dpmi::alias(cpu, args[0] as u16, false) as u32)
}

fn alloc_ds_to_cs_alias(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(dpmi::alias(cpu, args[0] as u16, true) as u32)
}

fn presto_chango_selector(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(dpmi::presto_chango(cpu, args[0] as u16, args[1] as u16) as u32)
}

fn get_selector_base(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(dpmi::base(cpu, args[0] as u16))
}

fn set_selector_base(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let sel = args[0] as u16;
    Some(if dpmi::set_base(cpu, sel, args[1]) {
        sel as u32
    } else {
        0
    })
}

fn get_selector_limit(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(dpmi::limit(cpu, args[0] as u16))
}

fn set_selector_limit(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    dpmi::set_limit(cpu, args[0] as u16, args[1]);
    Some(0)
}

/// SelectorAccessRights(sel, set, rights): the descriptor's type, with
/// its S bit, and its G, D and AVL flags, or with `set` new ones. The
/// present bit and the privilege level aren't in what it gives and stay as
/// they are, so AllocSelector(0)'s selector isn't there afterwards either.
/// Nor is the accessed bit, which a present descriptor has afterwards
/// whatever `rights` say (fixtures/probe-win16-allocselector).
fn selector_access_rights(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    /// The type and the S bit, and G, D and AVL, as `args` and `attr` have
    /// them.
    const RIGHTS: u32 = 0xD01E;
    const ACCESSED: u32 = 1;
    const PRESENT: u64 = 1 << 47;

    let sel = args[0] as u16;
    if sel & 4 == 0 {
        return Some(0);
    }
    let system = super::win16(cpu).system;
    let desc = ldt::read(cpu, system, sel);
    if args[1] == 0 {
        return Some(u32::from(crate::cpu::Descriptor(desc).attr()) & RIGHTS);
    }
    // The same bits in the descriptor's high half: the flags are 8 bits up
    // from the access byte's place there.
    let place = |rights: u32| u64::from((rights & (RIGHTS | ACCESSED)) << 8) << 32;
    if desc != 0 || cpu.bus.win32.win16.ldt.is_allocated(sel) {
        let accessed = if desc & PRESENT != 0 { ACCESSED } else { 0 };
        let desc = desc & !place(RIGHTS | ACCESSED) | place(args[2] & RIGHTS | accessed);
        ldt::write(cpu, system, sel, desc);
    }
    Some(0)
}

/// Whether `len` bytes at the 16:16 pointer `ptr` aren't all there.
pub(super) fn bad_range(cpu: &Cpu, ptr: u32, len: u32) -> bool {
    let Some((_, limit, _)) = super::selector_base(cpu, (ptr >> 16) as u16) else {
        return true;
    };
    let offset = ptr & 0xFFFF;
    len != 0 && offset as u64 + len as u64 - 1 > limit as u64
}

fn is_bad_ptr(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(bad_range(cpu, args[0], args[1]) as u32)
}

fn is_bad_code_ptr(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let bad = match super::selector_base(cpu, (args[0] >> 16) as u16) {
        Some((_, limit, attr)) => attr & 0x08 == 0 || args[0] & 0xFFFF > limit,
        None => true,
    };
    Some(bad as u32)
}

fn is_bad_string_ptr(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if bad_range(cpu, args[0], 1) {
        return Some(1);
    }
    let at = super::linear(cpu, args[0]);
    let max = (args[1] as u16).max(1) as usize;
    let len = super::string_bytes(cpu, at, max).len() as u32;
    Some(bad_range(cpu, args[0], len.min(max as u32)) as u32)
}

fn hmemcpy(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (to, from, len) = (args[0], args[1], args[2]);
    if let Some(bytes) = super::peek(cpu, from, len as usize) {
        super::poke(cpu, to, &bytes);
    }
    Some(0)
}

// Tasks.

/// Yield: USER's UserYield handles the messages other tasks sent to
/// this one, gives up the turn, and handles those sent meanwhile when
/// the turn comes back (Wine's Yield16 calls UserYield16 for a task with
/// a queue). Windows 95 does the same: a message sent before the Yield,
/// or while the task waits in it, is handled before Yield returns
/// (#1913's measurements in 86Box). A task that polls with Yield would
/// otherwise hold up a task that sends to its windows for good.
///
/// With messages waiting, the task gives up its turn twice: the reply in
/// UserYield16 hands it to the sender, and then the yield itself. That is
/// deliberate: in #1913's QPEND run on Windows 95, B's message waiting at
/// A's Yield is handled, B runs to its end, and C, which A posted to
/// before the Yield, runs to its end too before A's Yield returns.
fn yield16(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    let ctx = Context::of(cpu);
    if crate::win32::user32::message::has_sent(cpu) {
        let target = super::message::user32(cpu, "UserYield16");
        thunk::enter32(cpu, ctx, target, &[], thunk::POST_YIELD, vec![0]);
    } else {
        yield_turn(cpu, ctx);
    }
    None
}

/// The yield of Yield, and of a PeekMessage that finds no message
/// (user.rs), with nothing sent to the task: `yield_and_receive`, and
/// `ctx` goes on. When no other task ran and nothing was sent, the call
/// changed nothing but the start of the turn, and an idle proof follows
/// it, so a lone Yield or PeekMessage loop is skipped as idle.
pub(super) fn yield_turn(cpu: &mut Cpu, ctx: Context) {
    if !yield_and_receive(cpu, ctx) {
        crate::idle::pure_call(cpu, None);
        crate::idle::reads_arguments(cpu);
        crate::idle::turn_started(cpu);
    }
}

/// The task gives up its turn, and when the turn comes back it handles
/// the messages sent to it meanwhile (UserYield16) before `ctx` goes on.
/// False when the same task goes on at once with nothing sent to it: it
/// goes on at `ctx` straight away, without the call of UserYield16.
fn yield_and_receive(cpu: &mut Cpu, ctx: Context) -> bool {
    let me = running_thread(cpu);
    let target = super::message::user32(cpu, "UserYield16");
    thunk::enter32(cpu, ctx, target, &[], thunk::POST_YIELD, vec![1]);
    task::give_up_turn(cpu);
    if running_thread(cpu) != me || crate::win32::user32::message::has_sent(cpu) {
        return true;
    }
    thunk::drop32(cpu);
    crate::win32::system::load_context(cpu, &ctx);
    false
}

/// The thread that runs, if any.
fn running_thread(cpu: &mut Cpu) -> Option<u32> {
    crate::win32::process(cpu).current_thread().map(|t| t.id)
}

/// OldYield: the task gives its turn up, and nothing else.
fn old_yield(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    let ctx = Context::of(cpu);
    task::yield_now(cpu, ctx);
    None
}

/// WaitForInputIdle returned to WinExec, LoadModule or EXEC
/// (`wait_for_idle`): the process's handles close and the caller gets the
/// instance, EXEC's (a fourth word in `data`) in AX with the carry flag
/// clear.
pub(super) fn post_win_exec(
    cpu: &mut Cpu,
    _: u32,
    data: &[u32],
    ctx: &mut Context,
) -> Option<u32> {
    let [process, thread, instance, ref by_dos @ ..] = data[..] else {
        return Some(33);
    };
    crate::win32::object::close(cpu, process);
    crate::win32::object::close(cpu, thread);
    if by_dos.is_empty() {
        return Some(instance);
    }
    thunk::set_ax(ctx, instance as u16);
    ctx.eflags &= !crate::cpu::CpuFlags::CF.bits();
    crate::win32::system::load_context(cpu, ctx);
    None
}

/// The caller of WinExec, LoadModule or EXEC, whose context is `ctx`, goes
/// on once the Win32 or DOS program it started waits for input
/// (`exec_result`). `started` has its process's and thread's handles and
/// the instance, and a fourth word for EXEC.
pub(super) fn wait_for_idle(cpu: &mut Cpu, ctx: Context, started: Vec<u32>) {
    let wait = crate::win32::user32::address_of(cpu, "WaitForInputIdle");
    let args = [started[0], EXEC_IDLE_MS];
    thunk::enter32(cpu, ctx, wait, &args, thunk::POST_WIN_EXEC, started);
}

/// UserYield16 returned to Yield or to PeekMessage's yield: before the
/// yield (`data` 0), the task gives up its turn; after it, the task goes
/// on, its registers as they were.
pub(super) fn post_yield(cpu: &mut Cpu, _: u32, data: &[u32], ctx: &mut Context) -> Option<u32> {
    if data.first() == Some(&0) {
        yield_and_receive(cpu, *ctx);
    } else {
        crate::win32::system::load_context(cpu, ctx);
    }
    None
}

/// DirectedYield(task): the running task gives up its turn, and `task`
/// has the next one if it can run, before the other tasks that are
/// ready, as with a message sent to it (task::hand_turn). A handle that
/// is no task's, or the running task's own, makes it Yield.
fn directed_yield(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    direct_turn(cpu, args[0] as u16);
    let ctx = Context::of(cpu);
    task::yield_now(cpu, ctx);
    None
}

/// The running task hands the next turn to the task whose handle is
/// `handle`, if that task hasn't ended (task::hand_turn).
fn direct_turn(cpu: &mut Cpu, handle: u16) {
    let win16 = &cpu.bus.win32.win16;
    let to = super::live_task(win16, handle).map(|t| win16.tasks[t].tid);
    let from = crate::win32::user32::current_tid(cpu);
    if let Some(to) = to {
        task::hand_turn(&mut cpu.bus.win32, from, to);
    }
}

/// WaitEvent(task): an event the task has (PostEvent's, or the one
/// LoadModule gives a new task) is taken, and the task goes on: 0, as
/// it didn't wait. Without one, the running task gives up its turn, as
/// there are no other events but messages, which GetMessage waits for,
/// and gets 1 when its turn comes again. Another task's handle with no
/// event gives 1 at once: a task waits for its own events only (Wine's
/// WaitEvent16, which keeps the count where Windows 3.1's TDB has it).
fn wait_event(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let handle = args[0] as u16;
    if task::take_event(cpu, handle) {
        return Some(0);
    }
    if !task::is_running_task(cpu, handle) {
        return Some(1);
    }
    let mut ctx = Context::of(cpu);
    thunk::set_ax(&mut ctx, 1);
    task::yield_now(cpu, ctx);
    None
}

/// PostEvent(task): an event for the task (0 for the running one), which
/// its next WaitEvent takes without waiting.
fn post_event(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    task::post_event(cpu, args[0] as u16);
    Some(0)
}

/// GetCurrentTask: the task in AX, the first task in DX.
fn get_current_task(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    // Only a read of the task list and of which task runs: a proof goes
    // through it. No service a proof follows starts or ends a task. A
    // service that lets another thread run, as a Yield or a PeekMessage
    // that finds nothing can, doesn't call `pure_call` when one does
    // (`yield_turn`), which ends the proof. A timer event or an
    // interrupt, where another thread can take over, ends it too. A
    // message loop of The Magic School Bus Explores the Solar System
    // calls this in every pass while the Moon's notebook is narrated
    // (#2436).
    crate::idle::pure_call(cpu, None);
    crate::idle::reads_arguments(cpu);
    let first = cpu
        .bus
        .win32
        .win16
        .tasks
        .iter()
        .find(|t| t.exit_code.is_none())
        .map_or(0, |t| t.handle);
    Some((first as u32) << 16 | current_handle(cpu) as u32)
}

fn get_current_pdb(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(dos::current_pdb(cpu).unwrap_or(0) as u32)
}

fn get_num_tasks(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(
        cpu.bus
            .win32
            .win16
            .tasks
            .iter()
            .filter(|t| t.exit_code.is_none())
            .count() as u32,
    )
}

/// IsDBCSLeadByte(byte): whether `byte` is a lead byte of the system's
/// ANSI code page.
fn is_dbcs_lead_byte(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(crate::win32::nls::ansi(cpu).is_lead(args[0] as u8) as u32)
}

fn is_task(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let h = args[0] as u16;
    Some(super::live_task(&cpu.bus.win32.win16, h).is_some() as u32)
}

fn get_task_ds(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    let instance = super::current_task(cpu).map_or(0, |t| cpu.bus.win32.win16.tasks[t].instance);
    Some(global::handle_to_sel(instance) as u32)
}

fn get_dos_environment(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    let Some(t) = super::current_task(cpu) else {
        return Some(0);
    };
    let psp = cpu.bus.win32.win16.tasks[t].psp;
    let pdb = super::lin(cpu, psp, 0);
    Some((super::read_16(cpu, pdb + 0x2C) as u32) << 16)
}

fn get_win_flags(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(WIN_FLAGS)
}

fn set_error_mode(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(t) = super::current_task(cpu) else {
        return Some(0);
    };
    let task = &mut cpu.bus.win32.win16.tasks[t];
    let old = task.error_mode;
    task.error_mode = args[0] as u16;
    Some(old as u32)
}

/// SetHandleCount(count): the task's handle table grows to room for
/// `count` handles, at most 255, as DOS's memory allows. Returns the
/// handles it has room for afterwards (dos.rs).
fn set_handle_count(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(dos::set_handle_count(cpu, args[0] as u16) as u32)
}

fn set_swap_area_size(_: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(args[0] & 0xFFFF | 0x1000 << 16)
}

/// OutputDebugString(text): the text in the log. MMSYSTEM's
/// OutputDebugStr is the same function.
pub(super) fn output_debug_string(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let text = super::string(cpu, args[0]);
    cpu.bus
        .log_string(&format!("[W16] Debug: {}", text.trim_end()));
    Some(0)
}

/// _DebugOutput(flags, format, ...), cdecl: a message for the debugger,
/// formatted as wsprintf does with the arguments after `format`. The
/// retail KERNEL of Windows 3.1 and 95 writes nothing and returns, so
/// the program goes on whatever the severity; only the debug KERNEL
/// prints it, and breaks for DBF_FATAL. Here the message goes to the
/// log, with the severity in the flags' top two bits (DBF_TRACE,
/// DBF_WARNING, DBF_ERROR, DBF_FATAL) and the flags themselves.
fn debug_output(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    // The variable arguments follow the return address, the flags and
    // the format's far pointer.
    let base = cpu.seg_cache(Seg::SS).base;
    let list = base.wrapping_add(cpu.sp() as u32 + 10);
    let flags = args[0] as u16;
    let text = super::user::format_bytes(cpu, args[1], list);
    let text = String::from_utf8_lossy(&text);
    let level = match flags >> 14 {
        0 => "trace",
        1 => "warning",
        2 => "error",
        _ => "fatal",
    };
    cpu.bus.log_string(&format!(
        "[W16] _DebugOutput ({}, flags {:04X}): {}",
        level,
        flags,
        text.trim_end()
    ));
    Some(0)
}

fn fatal_app_exit(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let text = super::string(cpu, args[1]);
    cpu.bus.log_string(&format!("[W16] FatalAppExit: {}", text));
    task::exit(cpu, 0xFF, &Context::of(cpu));
    None
}

/// Catch(buffer), a register function: the caller's place, where Throw
/// goes back to, in the buffer's nine words; 0 returned.
fn catch(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    // It changes only the buffer, in RAM, and the registers, from the
    // registers and its stack: an idle proof goes through it. MFC's
    // message loop calls it in every pass (Metal Marines).
    crate::idle::pure_call(cpu, None);
    crate::idle::reads_registers(cpu);
    crate::idle::reads_arguments(cpu);
    let mut ctx = Context::of(cpu);
    let (ip, cs, buffer) = far_call_frame(cpu, &ctx);
    let frame = super::selector_base(cpu, ctx.seg[Seg::SS as usize]).map_or(0, |(b, _, _)| b);
    crate::idle::reads_also(cpu, frame.wrapping_add(ctx.gpr[ESP] & 0xFFFF), 8);
    let sp = (ctx.gpr[ESP] as u16).wrapping_add(8);
    let at = super::linear(cpu, buffer);
    let words = [
        ip,
        cs,
        sp,
        ctx.gpr[EBP] as u16,
        ctx.gpr[ESI] as u16,
        ctx.gpr[EDI] as u16,
        ctx.seg[Seg::DS as usize],
        0,
        ctx.seg[Seg::SS as usize],
    ];
    let bytes: Vec<u8> = words.iter().flat_map(|w| w.to_le_bytes()).collect();
    super::poke(cpu, at, &bytes);
    ctx.eip = ip as u32;
    ctx.seg[Seg::CS as usize] = cs;
    thunk::set_sp(&mut ctx, sp);
    thunk::set_ax(&mut ctx, 0);
    crate::win32::system::load_context(cpu, &ctx);
    None
}

/// The far return address of a register function's caller, and the long
/// argument above it.
fn far_call_frame(cpu: &Cpu, ctx: &Context) -> (u16, u16, u32) {
    let base = super::selector_base(cpu, ctx.seg[Seg::SS as usize]).map_or(0, |(b, _, _)| b);
    let sp = ctx.gpr[ESP] as u16;
    let at = |i: u16| base.wrapping_add(sp.wrapping_add(i) as u32);
    (
        super::read_16(cpu, at(0)),
        super::read_16(cpu, at(2)),
        super::read_32(cpu, at(4)),
    )
}

/// Throw(buffer, value): back to the Catch that filled the buffer, which
/// returns `value`. The switches to 32-bit code made since are dropped.
fn throw(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    let mut ctx = Context::of(cpu);
    let base = super::selector_base(cpu, ctx.seg[Seg::SS as usize]).map_or(0, |(b, _, _)| b);
    let sp = ctx.gpr[ESP] as u16;
    let value = super::read_16(cpu, base.wrapping_add(sp.wrapping_add(4) as u32));
    let buffer = super::read_32(cpu, base.wrapping_add(sp.wrapping_add(6) as u32));
    let at = super::linear(cpu, buffer);
    let words: Vec<u16> = (0..9).map(|i| super::read_16(cpu, at + 2 * i)).collect();
    let target = words[2];
    if let Some(t) = super::current_task(cpu) {
        let frames = &mut cpu.bus.win32.win16.tasks[t].frames;
        let inner = frames.iter().position(|f| match f {
            Frame::To32 { ctx, .. } => (ctx.gpr[ESP] as u16) < target,
            // A call of 16-bit code for 16-bit code, as a WEP's.
            Frame::To16 { ctx, then, .. } => {
                let resume_sp = ctx.gpr[ESP] as u16;
                // CallWindowProc saves the caller's post-call SP. A
                // Catch immediately before its arguments has that SP.
                ctx.seg[Seg::CS as usize] != crate::win32::system::CODE3
                    && ctx.seg[Seg::SS as usize] == words[8]
                    && (resume_sp < target
                        || (*then == thunk::THEN_CALL_WINDOW_PROC && resume_sp == target))
            }
        });
        if let Some(i) = inner {
            frames.truncate(i);
        }
    }
    ctx.eip = words[0] as u32;
    ctx.seg[Seg::CS as usize] = words[1];
    thunk::set_sp(&mut ctx, target);
    ctx.gpr[EBP] = words[3] as u32;
    ctx.gpr[ESI] = words[4] as u32;
    ctx.gpr[EDI] = words[5] as u32;
    ctx.seg[Seg::DS as usize] = words[6];
    ctx.seg[Seg::SS as usize] = words[8];
    thunk::set_ax(&mut ctx, value);
    crate::win32::system::load_context(cpu, &ctx);
    None
}

/// The linear address of the `len` bytes at `offset` of the segment
/// `sel`, for SwitchStackTo and SwitchStackBack. None unless they are
/// inside it, and it's an ordinary stack segment: present, at level 3,
/// writable data that doesn't expand down, and 16-bit. That check is our
/// own rule, and Windows may do something else.
fn stack_range(cpu: &Cpu, sel: u16, offset: u32, len: u32) -> Option<u32> {
    let (base, limit, attr) = super::selector_base(cpu, sel)?;
    let ordinary = attr & 0xFE == 0xF2 && attr & ATTR_DB == 0;
    let size = (limit as u64 + 1).min(0x1_0000);
    (ordinary && offset as u64 + len as u64 <= size).then(|| base.wrapping_add(offset))
}

/// The memory that SwitchStackTo reads and writes, by linear address.
struct StackSwitch {
    /// The old stack's return address and arguments, 10 bytes. The last
    /// word, the segment argument's, gets BP.
    frame: u32,
    /// The new segment's first 16 bytes.
    head: u32,
    /// Where the copied bytes come from and go to. A word of 0 follows
    /// them.
    copy: Option<(u32, u32)>,
}

/// SwitchStackTo(segment, pointer, top): the stack goes on in `segment`,
/// below `pointer`. The caller's SP, without the arguments, is `s` here.
///
/// On one copy of Windows 98 (tests/win16/data/switch-stack), BP goes to
/// s - 2. The segment gets s - 2 at offset 2, the old SS at 4, `top` at
/// 0Ah, and `pointer` at 0Ch and 0Eh. The old stack from s to BP - 2 goes
/// to the same distances below `pointer`, with a 0 in place of the word at
/// BP - 2. BP is `pointer` then, and SP is BP - s below it. The registers
/// and the memory below SP that Windows also changes stay as they are.
///
/// The rest are our own rules, and Windows may do something else:
/// - With BP at or below `s`, or a copy that would reach the segment's
///   first 16 bytes, nothing is copied, and SP is `pointer`. The log says
///   when it's because of the first 16 bytes.
/// - When a range isn't there (`stack_range`), nothing is written, BP
///   stays, and SS:SP is segment:pointer.
fn switch_stack_to(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (segment, pointer, top) = (args[0] as u16, args[1] as u16, args[2] as u16);
    let mut ctx = Context::of(cpu);
    let old = ctx.seg[Seg::SS as usize];
    let sp = ctx.gpr[ESP] & 0xFFFF;
    let bp = ctx.gpr[EBP] as u16;
    // Up to 1_0009h. Above 1_0000h, the arguments aren't all in the
    // segment, and `stack_switch` gives None.
    let s = sp + 10;
    // Through SS as it is loaded, as the arguments were read.
    let stack = cpu.seg_cache(Seg::SS).base;
    let ip = cpu.bus.guest_read_16(stack.wrapping_add(sp));
    let cs_at = stack.wrapping_add((sp + 2) & 0xFFFF);
    let cs = cpu.bus.guest_read_16(cs_at);
    if cpu.bus.guest_faulted() {
        return None;
    }
    ctx.eip = ip as u32;
    ctx.seg[Seg::CS as usize] = cs;
    ctx.seg[Seg::SS as usize] = segment;

    // BP - s, and the size of the copy with its 0 word.
    let length = (bp as u32).checked_sub(s).filter(|&length| length != 0);
    let copied = length
        .map(|length| (length, length.max(2)))
        .filter(|&(_, size)| size + 0x10 <= pointer as u32);
    let Some(to) = stack_switch(cpu, (old, sp), (segment, pointer), copied) else {
        cpu.bus.log_string(&format!(
            "[W16] SwitchStackTo({:04X}, {:04X}, {:04X}) from {:04X}:{:04X}, BP {:04X}: \
             a range it needs isn't there, so it changes only SS:SP",
            segment, pointer, top, old, s, bp
        ));
        thunk::set_sp(&mut ctx, pointer);
        crate::win32::system::load_context(cpu, &ctx);
        return None;
    };

    // Everything is read before anything is written, as the two stacks can
    // overlap. All the pages have to be there first, so that a page fault
    // finds nothing written when the call runs again.
    let mut bytes = Vec::new();
    if let (Some((_, size)), Some((from, _))) = (copied, to.copy) {
        bytes.resize(size as usize - 2, 0);
        cpu.bus.guest_read_bytes(from, &mut bytes);
        bytes.extend([0, 0]);
    }
    let there = cpu.bus.guest_probe(to.frame, 10, true)
        && cpu.bus.guest_probe(to.head, 0x10, true)
        && to
            .copy
            .is_none_or(|(_, at)| cpu.bus.guest_probe(at, bytes.len(), true));
    if !there {
        return None;
    }

    let saved = (s - 2) as u16;
    if let Some((_, at)) = to.copy {
        cpu.bus.guest_write_bytes(at, &bytes);
    }
    for (at, word) in [
        (0x02, saved),
        (0x04, old),
        (0x0A, top),
        (0x0C, pointer),
        (0x0E, pointer),
    ] {
        cpu.bus.guest_write_16(to.head.wrapping_add(at), word);
    }
    // A probe can send out a page that an earlier one brought in. BP goes
    // over the segment argument, so it's written last: until then, a call
    // that runs again finds its arguments, unless the stacks overlap.
    if cpu.bus.guest_faulted() {
        return None;
    }
    cpu.bus.guest_write_16(to.frame.wrapping_add(8), bp);
    if cpu.bus.guest_faulted() {
        return None;
    }
    if length.is_some() && copied.is_none() {
        cpu.bus.log_string(&format!(
            "[W16] SwitchStackTo({:04X}, {:04X}, {:04X}) from {:04X}:{:04X}, BP {:04X}: \
             the copy doesn't fit below the pointer, so nothing is copied",
            segment, pointer, top, old, s, bp
        ));
    }

    let length = copied.map_or(0, |(length, _)| length as u16);
    thunk::set_sp(&mut ctx, pointer - length);
    ctx.gpr[EBP] = ctx.gpr[EBP] & 0xFFFF_0000 | pointer as u32;
    crate::win32::system::load_context(cpu, &ctx);
    None
}

/// SwitchStackTo's memory, from the old SS:SP with the return address
/// there, the new segment and pointer, and BP - s with the size of the
/// copy. None if any of it isn't there.
fn stack_switch(
    cpu: &Cpu,
    (old, sp): (u16, u32),
    (segment, pointer): (u16, u16),
    copied: Option<(u32, u32)>,
) -> Option<StackSwitch> {
    let copy = match copied {
        Some((_, size)) => Some((
            stack_range(cpu, old, sp + 10, size - 2)?,
            stack_range(cpu, segment, pointer as u32 - size, size)?,
        )),
        None => None,
    };
    Some(StackSwitch {
        frame: stack_range(cpu, old, sp, 10)?,
        head: stack_range(cpu, segment, 0, 0x10)?,
        copy,
    })
}

/// SwitchStackBack(): back to the stack SwitchStackTo left, with its BP.
/// AX and DX stay, and the words at offsets 2 and 4 of the segment that is
/// left become 0, as on one copy of Windows 98
/// (tests/win16/data/switch-stack).
///
/// That the old stack comes from those two words, and BP from that stack,
/// is an inference: it fits the probe, which doesn't prove it. Our own rule
/// is that without a stack there (`stack_range`), it only returns. A valid
/// selector that something else left at offset 4 is taken for a switch's.
fn switch_stack_back(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    let mut ctx = Context::of(cpu);
    let ss = ctx.seg[Seg::SS as usize];
    let sp = ctx.gpr[ESP] & 0xFFFF;
    let frame = stack_range(cpu, ss, sp, 4);
    let head = stack_range(cpu, ss, 0, 6);
    let (Some(frame), Some(head)) = (frame, head) else {
        cpu.bus.log_string(&format!(
            "[W16] SwitchStackBack at {:04X}:{:04X}: not on a stack it knows, so it only returns",
            ss, sp
        ));
        return None;
    };
    let place = head.wrapping_add(2);
    let saved = cpu.bus.guest_read_16(place);
    let old = cpu.bus.guest_read_16(place.wrapping_add(2));
    if cpu.bus.guest_faulted() {
        return None;
    }
    let Some(bp_at) = stack_range(cpu, old, saved as u32, 2) else {
        cpu.bus.log_string(&format!(
            "[W16] SwitchStackBack at {:04X}:{:04X}: no stack at {:04X}:{:04X}, so it only returns",
            ss, sp, old, saved
        ));
        return None;
    };
    let bp = cpu.bus.guest_read_16(bp_at);
    let ip = cpu.bus.guest_read_16(frame);
    let cs = cpu.bus.guest_read_16(frame.wrapping_add(2));
    if !cpu.bus.guest_probe(place, 4, true) {
        return None;
    }
    cpu.bus.guest_write_32(place, 0);
    if cpu.bus.guest_faulted() {
        return None;
    }
    ctx.eip = ip as u32;
    ctx.seg[Seg::CS as usize] = cs;
    ctx.seg[Seg::SS as usize] = old;
    thunk::set_sp(&mut ctx, saved.wrapping_add(2));
    ctx.gpr[EBP] = ctx.gpr[EBP] & 0xFFFF_0000 | bp as u32;
    crate::win32::system::load_context(cpu, &ctx);
    None
}

// Modules.

/// FarSetOwner(block, owner): the block's owner is the word `owner`, a
/// PDB, a task's database or a module. It goes with a PDB's task or a
/// module, and stays when a task ends whose database it was given to
/// (fixtures/probe-win16-task-psp). It leaves the registers as they are,
/// and ZF and CF clear (fixtures/probe-win16-loader-registers).
fn far_set_owner(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    global::give(cpu, args[0] as u16, args[1] as u16);
    set_zf(cpu, false);
    None
}

/// The FarSetOwner that the loader of a self-loading module finds in its
/// table: AX the block's handle and DX its selector, 0 for an empty
/// block, whose flags CX gets (`global::empty_flags`). ZF and CF are
/// clear.
fn loader_set_owner(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    far_set_owner(cpu, args);
    let handle = global::handle_of(cpu, args[0] as u16);
    if let Some(flags) = global::empty_flags(cpu, handle) {
        cpu.set_cx(flags);
    }
    Some((selector_with_memory(cpu, handle) as u32) << 16 | handle as u32)
}

/// The selector of the block `handle`, or 0 for an empty block or none.
pub(super) fn selector_with_memory(cpu: &Cpu, handle: u16) -> u16 {
    match global::get(cpu, handle) {
        Some(a) if a.base != 0 => global::handle_to_sel(handle),
        _ => 0,
    }
}

/// MyAlloc(segment flags, size, shift), which a self-loading module's
/// loader allocates its segments with: a block of `size << shift` bytes,
/// moveable and discardable as the segment's flags say, a code segment
/// unless the flags say data. AX the selector, or 0 for an empty block,
/// and DX and CX the handle, all 0 without a block. For an empty block CX
/// has its flags (`global::empty_flags`). ZF and CF are clear. A block can
/// be larger than 64 KB (fixtures/probe-win16-loader-registers).
fn my_alloc(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (flags, size, shift) = (args[0] as u16, args[1], args[2]);
    let bytes = size << shift.min(16);
    let moveable = flags & ne::SEG_MOVEABLE != 0;
    let mut mem = global::GMEM_ZEROINIT;
    if flags & ne::SEG_DISCARDABLE != 0 {
        mem |= global::GMEM_DISCARDABLE;
    }
    if moveable {
        mem |= global::GMEM_MOVEABLE;
    }
    let code = !matches!(flags & 7, 1 | 7);
    let handle = if size != 0 || moveable {
        global::alloc(cpu, mem, bytes, current_handle(cpu), code)
    } else {
        0
    };
    let selector = selector_with_memory(cpu, handle);
    let cx = global::empty_flags(cpu, handle).unwrap_or(handle);
    cpu.set_cx(cx);
    set_zf(cpu, false);
    Some((handle as u32) << 16 | selector as u32)
}

/// EntryAddrProc(module, ordinal): the 16:16 address of the module's
/// entry point, which a self-loading module's loader relocates with
/// (`module::loader_entry_point`). CX is AX OR DX, so 0 only without an
/// address, and ZF is set then and clear otherwise, as after an OR
/// (fixtures/probe-win16-loader-registers): the loader of Blinker's
/// compressed programs tests CX, and gives up on 0.
fn entry_addr_proc(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let a = module::loader_entry_point(cpu, args[0] as u16, args[1] as u16);
    cpu.set_cx(a as u16 | (a >> 16) as u16);
    set_zf(cpu, a == 0);
    Some(a)
}

/// ZF as `zero` says, and CF clear.
pub(super) fn set_zf(cpu: &mut Cpu, zero: bool) {
    cpu.set_cpu_flag(crate::cpu::CpuFlags::ZF, zero);
    cpu.set_cpu_flag(crate::cpu::CpuFlags::CF, false);
}

/// Where the task of a program that loads its own segments starts: its
/// loader runs, then the program (`task::boot_program`).
fn boot_task(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    task::boot_program(cpu);
    None
}

fn patch_code_handle(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(module::patch_code_handle(cpu, args[0] as u16))
}

/// LoadLibrary: the library and those it imports from loaded, their
/// entry points run; its instance, or an error below 32.
fn load_library(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let name = super::string(cpu, args[0]);
    let mut inits = Vec::new();
    let index = match module::load_library(cpu, &name, &mut inits) {
        Ok(index) => index,
        Err(e) => {
            cpu.bus
                .log_string(&format!("[W16] LoadLibrary({}): {}", name, e.message));
            return Some(e.code);
        }
    };
    let mut data = vec![cpu.bus.win32.win16.modules[index].handle as u32];
    data.extend(
        inits
            .iter()
            .map(|&i| cpu.bus.win32.win16.modules[i].handle as u32),
    );
    let mut resume = Context::of(cpu);
    then_libs(cpu, 0, &data, &mut resume)
}

/// The libraries `data[1..]` are to have their entry points run, then
/// the context goes on with the instance of the module `data[0]` in AX.
/// The instance is known only then: a self-loading library's loader
/// allocates its data segment. None when an entry point runs first (and
/// this then again after it).
pub fn then_libs(cpu: &mut Cpu, _: u32, data: &[u32], ctx: &mut Context) -> Option<u32> {
    if data.len() <= 1 {
        let module = data.first().copied().unwrap_or(0);
        let instance = super::module_index(cpu, module as u16)
            .map_or(module, |i| module::instance_of(cpu, i) as u32);
        return Some(instance);
    }
    let mut rest = vec![data[0]];
    rest.extend_from_slice(&data[2..]);
    task::call_lib_init(cpu, data[1] as u16, *ctx, thunk::THEN_LIBS, rest);
    None
}

fn free_library(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    super::freed::free_library(cpu, args[0] as u16)
}

/// GetModuleHandle(name): a module name's module, else the module loaded
/// from a file of that name, or with a selector of 0 the module of the
/// instance it is.
fn get_module_handle(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    // Only a read of the module table, which no service an idle proof
    // follows changes: a proof goes through it. A program that waits for
    // a task it started to end asks it and GetModuleUsage in every pass
    // of its PeekMessage loop (Memphis Math's INSTALL.EXE, #1775).
    crate::idle::pure_call(cpu, None);
    crate::idle::reads_arguments(cpu);
    if args[0] >> 16 == 0 {
        let index = super::module_index(cpu, args[0] as u16);
        return Some(index.map_or(0, |i| cpu.bus.win32.win16.modules[i].handle) as u32);
    }
    let at = super::linear(cpu, args[0]);
    let bytes = super::string_bytes(cpu, at, 0x1_0000);
    // A selector that isn't there gives no address, and nothing is read.
    if at != 0 {
        crate::idle::reads_also(cpu, at, bytes.len() as u32 + 1);
    }
    let name = crate::dosstr::from_bytes(&bytes);
    let file = module::file_name_of(&name);
    // The resident name must match the entire query. The filename
    // comparison uses the basename of the loaded file.
    let modules = &cpu.bus.win32.win16.modules;
    let found = modules
        .iter()
        .find(|m| m.name.eq_ignore_ascii_case(&name))
        .or_else(|| modules.iter().find(|m| module::loaded_from(m, file)));
    if let Some(module) = found {
        return Some(module.handle as u32);
    }
    // Windows 98 SE gives the sentinel 1 for the bare name MSDOS.
    if name.eq_ignore_ascii_case("MSDOS") {
        return Some(u32::from(MSDOS_MODULE_SENTINEL));
    }
    // On Windows 98 SE, a failed lookup for TIMER yields the caller's
    // code selector.
    if name.eq_ignore_ascii_case("TIMER") {
        let offset = u32::from(cpu.sp().wrapping_add(2));
        let at = cpu.seg_cache(Seg::SS).base.wrapping_add(offset);
        crate::idle::reads_also(cpu, at, 2);
        return Some(cpu.bus.guest_read_16(at) as u32);
    }
    Some(0)
}

/// GetModuleUsage(module): how many times the module is loaded.
fn get_module_usage(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    // A read of the module table, as GetModuleHandle's.
    crate::idle::pure_call(cpu, None);
    crate::idle::reads_arguments(cpu);
    let handle = args[0] as u16;
    if task::exec32(cpu, handle).is_some() {
        // A running Win32 program's module, which its process holds.
        return Some(1);
    }
    let index = super::module_index(cpu, handle);
    Some(index.map_or(0, |i| cpu.bus.win32.win16.modules[i].refs) as u32)
}

/// Copy `text` and its NUL to `at`, at most `size` bytes: the bytes
/// copied but the NUL.
fn copy_string(cpu: &mut Cpu, at: u32, size: u32, text: &[u8]) -> u32 {
    if size == 0 || at == 0 {
        return 0;
    }
    let n = text.len().min(size as usize - 1);
    let mut bytes = text[..n].to_vec();
    bytes.push(0);
    super::poke(cpu, at, &bytes);
    n as u32
}

fn get_module_file_name(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let handle = if args[0] == 0 {
        super::current_task(cpu).map_or(0, |t| cpu.bus.win32.win16.tasks[t].module)
    } else {
        args[0] as u16
    };
    let size = args[2] & 0xFFFF;
    if handle == MSDOS_MODULE_SENTINEL {
        // Windows clears the output for the MSDOS sentinel.
        return Some(copy_string(cpu, args[1], size, b""));
    }
    let path = if let Some(alias) = task::exec32(cpu, handle) {
        crate::dosstr::to_bytes(&alias.path)
    } else {
        let Some(index) = super::module_index(cpu, handle) else {
            return Some(0);
        };
        crate::dosstr::to_bytes(&cpu.bus.win32.win16.modules[index].path)
    };
    Some(copy_string(cpu, args[1], size, &path))
}

fn get_module_name(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let handle = args[0] as u16;
    if handle == MSDOS_MODULE_SENTINEL {
        return Some(copy_string(cpu, args[1], args[2], b""));
    }
    let Some(index) = super::module_index(cpu, handle) else {
        return Some(0);
    };
    let name = cpu.bus.win32.win16.modules[index].name.clone().into_bytes();
    copy_string(cpu, args[1], args[2], &name);
    Some(1)
}

/// The ordinal that a name such as "#6" gives: # and only decimal
/// digits, modulo 65536. Windows 98 was measured to do this
/// (tests/win16/data/get-proc-address). Windows 3.1 wasn't, but Carmen
/// Sandiego USA's version for it uses such names.
fn ordinal_in_name(name: &str) -> Option<u16> {
    let digits = name.strip_prefix('#')?;
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    Some(digits.bytes().fold(0u16, |n, b| {
        n.wrapping_mul(10).wrapping_add(u16::from(b - b'0'))
    }))
}

/// GetProcAddress(module, name or ordinal): the entry point's 16:16
/// address, or 0. A name can give the ordinal too (`ordinal_in_name`).
/// CX and ZF are as after EntryAddrProc, and CF is set after a constant
/// (fixtures/probe-win16-loader-registers).
fn get_proc_address(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let module = if args[0] == 0 {
        super::current_task(cpu).map_or(0, |t| cpu.bus.win32.win16.tasks[t].module)
    } else {
        args[0] as u16
    };
    let ordinal = if args[1] < 0x1_0000 {
        Some(args[1] as u16)
    } else {
        let name = super::string(cpu, args[1]);
        ordinal_in_name(&name).or_else(|| module::ordinal_of(cpu, module, &name))
    };
    let a = ordinal.map_or(0, |o| module::entry_point(cpu, module, o));
    cpu.set_cx(a as u16 | (a >> 16) as u16);
    set_zf(cpu, a == 0);
    let constant = a >> 16 == module::CONSTANT_SEL as u32;
    cpu.set_cpu_flag(crate::cpu::CpuFlags::CF, constant);
    Some(a)
}

/// GetExePtr(handle): the module of an instance, a task or a module.
fn get_exe_ptr(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let h = args[0] as u16;
    let win16 = &cpu.bus.win32.win16;
    if let Some(t) = super::live_task(win16, h) {
        return Some(win16.tasks[t].module as u32);
    }
    if let Some(alias) = task::exec32(cpu, h) {
        return Some(alias.handle as u32);
    }
    let index = super::module_index(cpu, h);
    Some(index.map_or(0, |i| cpu.bus.win32.win16.modules[i].handle) as u32)
}

fn get_exp_win_ver(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let handle = args[0] as u16;
    if handle == MSDOS_MODULE_SENTINEL {
        return Some(0);
    }
    let index = super::module_index(cpu, handle);
    Some(index.map_or(0x030A, |i| cpu.bus.win32.win16.modules[i].expected_version) as u32)
}

fn get_exe_version(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    let module = super::current_task(cpu).map_or(0, |t| cpu.bus.win32.win16.tasks[t].module);
    get_exp_win_ver(cpu, &[module as u32])
}

/// GetCodeHandle(function): the handle of the segment it is in.
fn get_code_handle(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(global::handle_of(cpu, (args[0] >> 16) as u16) as u32)
}

/// GetCodeInfo(function, info): the segment's entry of the segment
/// table, in sectors as the file has them.
fn get_code_info(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let sel = (args[0] >> 16) as u16;
    let found = cpu.bus.win32.win16.modules.iter().find_map(|m| {
        let n = m.segments.iter().position(|s| s.selector == sel)?;
        Some((m.segments[n].clone(), m.segments[n].size))
    });
    let Some((segment, size)) = found else {
        return Some(0);
    };
    let mut info = [0u8; 12];
    info[2..4].copy_from_slice(&(size as u16).to_le_bytes());
    info[4..6].copy_from_slice(&segment.flags.to_le_bytes());
    info[6..8].copy_from_slice(&(size as u16).to_le_bytes());
    info[8..10].copy_from_slice(&segment.handle.to_le_bytes());
    super::poke(cpu, args[1], &info);
    Some(1)
}

/// GetInstanceData(instance, offset, count): the bytes of another
/// instance's data segment, to the same offset of DS.
fn get_instance_data(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (instance, offset, count) = (args[0] as u16, args[1] as u16, args[2] as u16);
    let from = super::lin(cpu, global::handle_to_sel(instance), offset);
    let ds = cpu.ds();
    let to = super::lin(cpu, ds, offset);
    if from == 0 || to == 0 {
        return Some(0);
    }
    if let Some(bytes) = super::peek(cpu, from, count as usize) {
        super::poke(cpu, to, &bytes);
    }
    Some(count as u32)
}

/// MakeProcInstance(function, instance): a thunk that loads AX with the
/// instance's data segment, for an exported function whose prologue
/// takes DS from AX, and jumps to it. With no instance the thunk loads
/// the caller's DS, as Wine's MakeProcInstance does: a program's
/// exported function has the prologue "nop; nop", and called without a
/// thunk it would run on whatever AX its caller left.
fn make_proc_instance(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (function, instance) = (args[0], args[1] as u16);
    if function == 0 {
        return Some(0);
    }
    // A library's functions load their own data segment.
    let library = super::module_index(cpu, (function >> 16) as u16)
        .is_some_and(|i| cpu.bus.win32.win16.modules[i].flags & rust_dos_ne::LIBMODULE != 0);
    let sel = match instance {
        0 => Context::of(cpu).seg[Seg::DS as usize],
        instance => global::handle_to_sel(instance),
    };
    if sel == 0 || library {
        return Some(function);
    }
    Some(thunk::instance_thunk(cpu, function, sel))
}

/// WinExec(command line, show): the program as a new task; its instance,
/// or an error below 32.
fn win_exec(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let line = super::string(cpu, args[0]);
    let line = line.trim();
    let (path, arguments) = match line.find([' ', '\t']) {
        Some(n) => (&line[..n], line[n..].trim_start()),
        None => (line, ""),
    };
    let ctx = Context::of(cpu);
    let show = args[1] as u16;
    let started = task::exec(cpu, path, arguments, show, ctx, task::EXEC_BY_WIN_EXEC, None);
    exec_result(cpu, ctx, started)
}

/// How long WinExec waits for a Win32 program it started to be idle, in
/// milliseconds: 9 to 12 seconds on Windows 98 SE (case u12 of
/// fixtures/probe-dos-starts-windows).
const EXEC_IDLE_MS: u32 = 10_000;

/// What WinExec and LoadModule give: the instance, or the error below
/// 32. A task they started runs first, and the caller gets the instance
/// when the new task yields (`task::after_exec`). For a Win32 program they
/// return once the program waits for input or has ended, or after 10
/// seconds, and for a console program at once, as on Windows 98 SE, where
/// AX=4B00h does the same (cases u5, u6 and u11 for the wait for input, u7n
/// to u9n for the end, u7c to u9c, and u12, of
/// fixtures/probe-dos-starts-windows). Here the caller waits in
/// WaitForInputIdle itself, and the other tasks run meanwhile, as a task
/// that waits leaves the Win16 lock free (`task::may_run`). The caller then
/// finds the program's
/// first window, as a setup that waits for an installer to close needs
/// (`post_win_exec`). A DOS program takes the same path: it runs to its
/// end in its DOS machine first (win32/dosvm.rs), and the wait for it
/// fails at once, as it has no idle event.
pub(super) fn exec_result(
    cpu: &mut Cpu,
    mut ctx: Context,
    started: Result<task::Started, u16>,
) -> Option<u32> {
    match started {
        Ok(task::Started {
            instance,
            process: Some((process, thread)),
            ..
        }) => {
            wait_for_idle(cpu, ctx, vec![process, thread, instance as u32]);
            None
        }
        Ok(started) => {
            task::close_process(cpu, &started);
            thunk::set_ax(&mut ctx, started.instance);
            if task::after_exec(cpu, ctx, &started) {
                None
            } else {
                Some(started.instance as u32)
            }
        }
        // The program's loader runs first, in this task, and the caller
        // goes on after it (`task::then_exec_booted`).
        Err(task::EXEC_BOOTING) => None,
        Err(code) => Some(code as u32),
    }
}

/// LoadModule(name, parameters): WinExec's, with the command tail and
/// the show command from the parameter block. A DOS program gives 22
/// (`task::exec`).
fn load_module(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let path = super::string(cpu, args[0]);
    let block = args[1];
    if block == 0 {
        // A library.
        return load_library(cpu, &[args[0]]);
    }
    let tail = super::linear(cpu, super::read_32(cpu, block + 2));
    let len = super::peek(cpu, tail, 1).map_or(0, |b| b[0]) as usize;
    let arguments = crate::dosstr::from_bytes(&super::peek(cpu, tail + 1, len).unwrap_or_default());
    let show_at = super::linear(cpu, super::read_32(cpu, block + 6));
    let show = if show_at != 0 {
        super::read_16(cpu, show_at + 2)
    } else {
        1
    };
    let ctx = Context::of(cpu);
    let selector = super::read_16(cpu, block);
    let own = task::given_environment(cpu, selector);
    let arguments = arguments.trim();
    let started = task::exec(cpu, &path, arguments, show, ctx, task::EXEC_BY_KERNEL, own);
    exec_result(cpu, ctx, started)
}

// Resources.

fn find_resource(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let name = resource::res_id(cpu, args[1]);
    let kind = resource::res_id(cpu, args[2]);
    let found = resource::find(cpu, args[0] as u16, &name, &kind);
    resource::take_find_time(cpu, args[0] as u16, &name, &kind);
    if found == 0 {
        cpu.bus.log_string(&format!(
            "[W16] FindResource: no resource {:?} of type {:?} in {:04X}",
            name, kind, args[0]
        ));
    }
    Some(found as u32)
}

fn load_resource(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(resource::load(cpu, args[0] as u16, args[1] as u16) as u32)
}

fn lock_resource(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let h = shapes::block(cpu, args[0] as u16);
    Some((resource::lock(cpu, h) as u32) << 16)
}

fn free_resource(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let h = args[0] as u16;
    if shapes::free_resource(cpu, h) {
        return Some(0);
    }
    Some(resource::free(cpu, h) as u32)
}

fn sizeof_resource(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    resource::take_size_time(cpu);
    Some(resource::size(cpu, args[0] as u16, args[1] as u16))
}

/// AccessResource(module, hrsrc): the module's file opened for reading,
/// at the resource's data, or -1.
fn access_resource(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (module, hrsrc) = (args[0] as u16, args[1] as u16);
    let (Some(offset), Some(index)) = (
        resource::offset(cpu, module, hrsrc),
        super::module_index(cpu, module),
    ) else {
        return Some(HFILE_ERROR);
    };
    let path = crate::dosstr::to_bytes(&cpu.bus.win32.win16.modules[index].path);
    let Ok((file, _)) = dos::call21(cpu, [0x3D00, 0, 0, 0], Some(&path)) else {
        return Some(HFILE_ERROR);
    };
    llseek(cpu, &[file as u32, offset, 0]);
    Some(file as u32)
}

fn alloc_resource(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let size = args[2].max(resource::size(cpu, args[0] as u16, args[1] as u16));
    let owner = super::module_index(cpu, args[0] as u16)
        .map_or(0, |i| cpu.bus.win32.win16.modules[i].handle);
    Some(global::alloc(cpu, global::GMEM_MOVEABLE, size, owner, false) as u32)
}

fn direct_res_alloc(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let owner = super::module_index(cpu, args[0] as u16)
        .map_or(0, |i| cpu.bus.win32.win16.modules[i].handle);
    Some(global::alloc(cpu, global::GMEM_MOVEABLE, args[2] * 16, owner, false) as u32)
}

// The atom tables: the tasks' local ones and the global one are one
// table here, whose atoms are C000h on, an integer atom its number.

/// The atom of `name` (a 16:16 pointer, or an integer atom when its
/// selector is 0), added to the table with `add` or used once more; 0
/// when it isn't there or can't be.
fn atom(cpu: &mut Cpu, name: u32, add: bool) -> u16 {
    // MAKEINTATOM: an integer atom, below C000h.
    if name >> 16 == 0 {
        return if name < 0xC000 { name as u16 } else { 0 };
    }
    let text = super::string(cpu, super::linear(cpu, name));
    atom_of(cpu, text, add)
}

/// The atom of the string `text` ("#n" for an integer atom), added to
/// the table with `add` or used once more; 0 when it isn't there or
/// can't be.
pub fn atom_of(cpu: &mut Cpu, text: String, add: bool) -> u16 {
    if let Some(n) = text.strip_prefix('#').and_then(|n| n.parse::<u16>().ok()) {
        return if n < 0xC000 { n } else { 0 };
    }
    if text.is_empty() || text.len() > 255 {
        return 0;
    }
    let atoms = &mut cpu.bus.win32.win16.atoms;
    if let Some(i) = atoms
        .iter()
        .position(|(a, n)| *n > 0 && a.eq_ignore_ascii_case(&text))
    {
        if add {
            atoms[i].1 = atoms[i].1.saturating_add(1);
        }
        return 0xC000 + i as u16;
    }
    if !add {
        return 0;
    }
    let i = match atoms.iter().position(|(_, n)| *n == 0) {
        Some(i) => {
            atoms[i] = (text, 1);
            i
        }
        None if atoms.len() < 0x3FFF => {
            atoms.push((text, 1));
            atoms.len() - 1
        }
        None => return 0,
    };
    0xC000 + i as u16
}

pub fn find_atom(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(atom(cpu, args[0], false) as u32)
}

pub fn add_atom(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(atom(cpu, args[0], true) as u32)
}

/// DeleteAtom: a string atom's count of uses less one, the atom gone at
/// 0. 0 when it went (or is an integer atom), the atom when it didn't.
pub fn delete_atom(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let a = args[0] as u16;
    if a < 0xC000 {
        return Some(0);
    }
    match cpu.bus.win32.win16.atoms.get_mut((a - 0xC000) as usize) {
        Some((name, n)) if *n > 0 => {
            *n -= 1;
            if *n == 0 {
                name.clear();
            }
            Some(0)
        }
        _ => Some(a as u32),
    }
}

/// The string of the atom `a` ("#n" for an integer atom), if it is one.
pub fn atom_name(cpu: &Cpu, a: u16) -> Option<String> {
    if a == 0 {
        None
    } else if a < 0xC000 {
        Some(format!("#{}", a))
    } else {
        match cpu.bus.win32.win16.atoms.get((a - 0xC000) as usize) {
            Some((n, uses)) if *uses > 0 => Some(n.clone()),
            _ => None,
        }
    }
}

pub fn get_atom_name(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(name) = atom_name(cpu, args[0] as u16) else {
        return Some(0);
    };
    let name = crate::dosstr::to_bytes(&name);
    Some(copy_string(cpu, args[1], args[2] & 0xFFFF, &name))
}

fn get_atom_handle(_: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(args[0])
}

// Files: DOS's handles, as INT 21h's.

const HFILE_ERROR: u32 = 0xFFFF;

fn name_of(cpu: &Cpu, at: u32) -> Vec<u8> {
    super::string_bytes(cpu, at, 0x100)
}

fn lopen(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let name = name_of(cpu, args[0]);
    let mode = args[1] as u16 & 0xFF;
    Some(
        match dos::call21(cpu, [0x3D00 | mode, 0, 0, 0], Some(&name)) {
            Ok((ax, _)) => ax as u32,
            Err(_) => HFILE_ERROR,
        },
    )
}

fn lcreat(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let name = name_of(cpu, args[0]);
    Some(
        match dos::call21(cpu, [0x3C00, 0, args[1] as u16, 0], Some(&name)) {
            Ok((ax, _)) => ax as u32,
            Err(_) => HFILE_ERROR,
        },
    )
}

pub(super) fn lclose(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(
        match dos::call21(cpu, [0x3E00, args[0] as u16, 0, 0], None) {
            Ok(_) => 0,
            Err(_) => HFILE_ERROR,
        },
    )
}

/// _lread and _hread: the bytes read, or -1.
pub(super) fn lread(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let len = if args.len() > 2 { args[2] } else { 0 };
    Some(dos::transfer(cpu, args[0] as u16, args[1], len, false).unwrap_or(0xFFFF_FFFF))
}

fn lwrite(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(dos::transfer(cpu, args[0] as u16, args[1], args[2], true).unwrap_or(0xFFFF_FFFF))
}

pub(super) fn llseek(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let offset = args[1];
    let regs = [
        0x4200 | args[2] as u16 & 0xFF,
        args[0] as u16,
        (offset >> 16) as u16,
        offset as u16,
    ];
    Some(match dos::call21(cpu, regs, None) {
        Ok((ax, dx)) => (dx as u32) << 16 | ax as u32,
        Err(_) => 0xFFFF_FFFF,
    })
}

/// OpenFile's styles.
const OF_PARSE: u16 = 0x0100;
const OF_DELETE: u16 = 0x0200;
const OF_CREATE: u16 = 0x1000;
const OF_EXIST: u16 = 0x4000;
const OF_REOPEN: u16 = 0x8000;

/// OpenFile(name, OFSTRUCT, style): the file opened (created, deleted,
/// looked for) as `style` says, found in the current directory and
/// Windows' when the name has none; the OFSTRUCT gets its full name.
pub(super) fn open_file(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (ofs, style) = (args[1], args[2] as u16);
    let name = if style & OF_REOPEN != 0 {
        name_of(cpu, ofs + 8)
    } else {
        name_of(cpu, args[0])
    };
    let has_dir = name.iter().any(|&b| b == b'\\' || b == b'/' || b == b':');
    let mut candidates = vec![name.clone()];
    if !has_dir && style & OF_CREATE == 0 {
        for dir in [
            crate::win32::loader::WINDOWS_DIR,
            crate::win32::loader::SYSTEM_DIR,
        ] {
            let mut path = crate::dosstr::to_bytes(dir);
            path.push(b'\\');
            path.extend_from_slice(&name);
            candidates.push(path);
        }
        let dir = module::task_dir(cpu);
        if !dir.is_empty() {
            let mut path = crate::dosstr::to_bytes(&dir);
            path.push(b'\\');
            path.extend_from_slice(&name);
            candidates.insert(1, path);
        }
    }
    let write_ofs = |cpu: &mut Cpu, path: &[u8], error: u16| {
        let mut bytes = vec![0u8; 136];
        bytes[0] = 136;
        bytes[1] = 1;
        bytes[2..4].copy_from_slice(&error.to_le_bytes());
        let n = path.len().min(127);
        bytes[8..8 + n].copy_from_slice(&path[..n]);
        super::poke(cpu, ofs, &bytes);
    };
    if style & OF_PARSE != 0 {
        let full = dos::full_name(cpu, &name).unwrap_or(name);
        write_ofs(cpu, &full, 0);
        return Some(0);
    }
    if style & OF_CREATE != 0 {
        let full = dos::full_name(cpu, &name).unwrap_or_else(|| name.clone());
        return Some(match dos::call21(cpu, [0x3C00, 0, 0, 0], Some(&name)) {
            Ok((h, _)) => {
                write_ofs(cpu, &full, 0);
                h as u32
            }
            Err(e) => {
                write_ofs(cpu, &full, e);
                HFILE_ERROR
            }
        });
    }
    let mut error = 2;
    for path in candidates {
        let full = dos::full_name(cpu, &path).unwrap_or_else(|| path.clone());
        if style & OF_DELETE != 0 {
            match dos::call21(cpu, [0x4100, 0, 0, 0], Some(&path)) {
                Ok(_) => {
                    write_ofs(cpu, &full, 0);
                    return Some(1);
                }
                Err(e) => error = e,
            }
            continue;
        }
        match dos::call21(cpu, [0x3D00 | style & 0x7F, 0, 0, 0], Some(&path)) {
            Ok((h, _)) => {
                write_ofs(cpu, &full, 0);
                if style & OF_EXIST != 0 {
                    // The handle it had, closed already, as Windows 3.1
                    // returns it.
                    let _ = dos::call21(cpu, [0x3E00, h, 0, 0], None);
                    return Some(h as u32);
                }
                return Some(h as u32);
            }
            Err(e) => error = e,
        }
    }
    write_ofs(cpu, &name, error);
    Some(HFILE_ERROR)
}

fn get_temp_drive(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(b'C' as u32 | (b':' as u32) << 8)
}

/// GetTempFileName(drive, prefix, unique, buffer): a name in the root of
/// the drive, made unique (and the file made) when `unique` is 0.
fn get_temp_file_name(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let drive = args[0] as u8;
    let letter = if drive & 0x80 != 0 && (drive & 0x7F).is_ascii_alphabetic() {
        (drive & 0x7F).to_ascii_uppercase()
    } else {
        b'C'
    };
    let prefix: Vec<u8> = name_of(cpu, args[1]).into_iter().take(3).collect();
    let prefix = crate::dosstr::from_bytes(&prefix);
    let mut unique = args[2] as u16;
    let make = unique == 0;
    if make {
        unique = (cpu.bus.clock.now_micros() as u16) | 1;
    }
    for _ in 0..0x100 {
        let path = format!("{}:\\~{}{:04X}.TMP", letter as char, prefix, unique);
        let bytes = crate::dosstr::to_bytes(&path);
        if !make {
            copy_string(cpu, args[3], 144, &bytes);
            return Some(unique as u32);
        }
        if let Ok((h, _)) = dos::call21(cpu, [0x5B00, 0, 0, 0], Some(&bytes)) {
            let _ = dos::call21(cpu, [0x3E00, h, 0, 0], None);
            copy_string(cpu, args[3], 144, &bytes);
            return Some(unique as u32);
        }
        unique = unique.wrapping_add(1).max(1);
    }
    Some(0)
}

/// GetDriveType(drive): removable, fixed, or remote, 0 for a drive DOS
/// hasn't, as Windows 3.1's KERNEL asks DOS: remote if IOCTL 4409h says
/// the drive is redirected, else removable or fixed as 4408h says. So a
/// CD-ROM drive, which MSCDEX makes a redirector drive, is remote:
/// Windows 3.1 has no DRIVE_CDROM, and Windows 95 and 98 give 16-bit
/// programs the same. Programs that look for their disc ask MSCDEX
/// (INT 2Fh AX=150Bh) which of the remote drives is a CD-ROM.
/// rust-dos's own drives held in memory are 0, as Windows 98 has no such
/// drives (`windows_drive_kind`), the same as the 32-bit GetDriveTypeA.
fn get_drive_type(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    const DRIVE_REMOVABLE: u32 = 2;
    const DRIVE_FIXED: u32 = 3;
    const DRIVE_REMOTE: u32 = 4;
    /// IOCTL 4409h's bit for a redirected drive.
    const REMOTE: u16 = 0x1000;
    let drive = args[0] as u16;
    if drive >= LASTDRIVE as u16 || cpu.bus.disk.windows_drive_kind(drive as u8).is_none() {
        return Some(0);
    }
    let number = drive + 1;
    match dos::call21(cpu, [0x4409, number, 0, 0], None) {
        Err(_) => return Some(0),
        Ok((_, dx)) if dx & REMOTE != 0 => return Some(DRIVE_REMOTE),
        Ok(_) => {}
    }
    Some(match dos::call21(cpu, [0x4408, number, 0, 0], None) {
        Ok((0, _)) => DRIVE_REMOVABLE,
        _ => DRIVE_FIXED,
    })
}

// Strings.

fn lstrlen(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(super::string_bytes(cpu, args[0], 0x1_0000).len() as u32)
}

pub fn lstrcmp(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let a = super::string(cpu, args[0]);
    let b = super::string(cpu, args[1]);
    Some(match a.cmp(&b) {
        std::cmp::Ordering::Less => 0xFFFF,
        std::cmp::Ordering::Equal => 0,
        std::cmp::Ordering::Greater => 1,
    })
}

/// GetCurrentDirectory(length, buffer), ordinal 411: the current drive's
/// directory as "C:\DIR", or "C:\" at the root, with no trailing
/// backslash. Like Win32's, it returns the length without the NUL when
/// the buffer holds the path. When it doesn't, it writes nothing and
/// returns the length needed, NUL included.
fn get_current_directory(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    // The length is 16 bits: Wine's GetCurrentDirectory16 takes a UINT16
    // and ignores the high word.
    let size = args[0] & 0xFFFF;
    let drive = cpu.bus.disk.get_current_drive();
    // The path Win32's GetCurrentDirectoryA gives, in DOS's bytes.
    let path =
        crate::dosstr::to_bytes(&crate::win32::kernel32::path::current_directory(cpu, drive));
    let needed = path.len() as u32 + 1;
    if size < needed {
        return Some(needed);
    }
    copy_string(cpu, args[1], size, &path);
    Some(path.len() as u32)
}

/// SetCurrentDirectory(path), ordinal 412: makes `path`'s directory the
/// current one of its drive and that drive the current drive, as Win32's
/// SetCurrentDirectory does (Wine's KERNEL.412 calls it). Returns TRUE, or
/// FALSE when there is no path or the directory isn't there.
fn set_current_directory(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let name = name_of(cpu, args[0]);
    if name.is_empty() {
        return Some(0);
    }
    let name = crate::dosstr::from_bytes(&name);
    Some(u32::from(
        crate::win32::kernel32::path::change_directory(cpu, &name).is_ok(),
    ))
}

fn lstrcpy(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let to = super::linear(cpu, args[0]);
    let from = super::linear(cpu, args[1]);
    let mut text = super::string_bytes(cpu, from, 0x1_0000);
    text.push(0);
    super::poke(cpu, to, &text);
    Some(args[0])
}

fn lstrcpyn(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let to = super::linear(cpu, args[0]);
    let from = super::linear(cpu, args[1]);
    let n = args[2] as u16 as usize;
    if n == 0 {
        return Some(args[0]);
    }
    let mut text = super::string_bytes(cpu, from, n - 1);
    text.truncate(n - 1);
    text.push(0);
    super::poke(cpu, to, &text);
    Some(args[0])
}

fn lstrcat(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let to = super::linear(cpu, args[0]);
    let from = super::linear(cpu, args[1]);
    let len = super::string_bytes(cpu, to, 0x1_0000).len() as u32;
    let mut text = super::string_bytes(cpu, from, 0x1_0000);
    text.push(0);
    super::poke(cpu, to + len, &text);
    Some(args[0])
}

/// GetVDMPointer32W(address, protected): the flat address of a 16:16
/// address (`protected` not 0) or of a real mode segment:offset one.
fn get_vdm_pointer32w(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let address = args[0];
    Some(if args[1] as u16 != 0 {
        super::linear(cpu, address)
    } else {
        ((address >> 16) << 4) + (address & 0xFFFF)
    })
}

/// The parameters a generic thunk passes on, from the 16-bit stack at
/// `at`, where the caller pushed `count` of them: as `order` says which
/// one each is (Pascal's last first, C's first first), the 16:16
/// addresses whose bits are set in `mask` made flat (bit n for the nth
/// one on the stack). As many as there are on the stack's segment at
/// most, so that a wrong count doesn't read past it.
fn generic_parameters(cpu: &mut Cpu, at: u16, count: u32, mask: u32, pascal: bool) -> Vec<u32> {
    let ss = cpu.seg_cache(Seg::SS);
    let base = ss.base;
    let room = (ss.limit.min(0xFFFF) + 1).saturating_sub(at as u32);
    let count = count.min(room / 4) as usize;
    crate::idle::reads_also(cpu, base.wrapping_add(at as u32), 4 * count as u32);
    let mut params = vec![0; count];
    for i in 0..count {
        let value = cpu
            .bus
            .guest_read_32(base.wrapping_add(at as u32 + 4 * i as u32));
        let value = if i < 32 && mask & 1 << i != 0 {
            super::linear(cpu, value)
        } else {
            value
        };
        params[if pascal { count - 1 - i } else { i }] = value;
    }
    params
}

/// _CallProcEx32W's flag in the count: the 32-bit function is C's.
const CPEX_DEST_CDECL: u32 = 0x8000_0000;

/// CallProc32W(p1, ..., pn, proc, mask, n), Pascal's with as many
/// parameters as the caller says: call the 32-bit `proc` with p1 to pn,
/// those that `mask` names made flat (bit 0 for pn, the last), as
/// Windows 95's KERNEL does for the generic thunks. It takes them all
/// off the stack, so the 32-bit function returns straight to the caller,
/// with what it returned in DX:AX.
fn call_proc32w(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    let mut ctx = Context::of(cpu);
    let base = cpu.seg_cache(Seg::SS).base;
    let sp = cpu.sp();
    let word = |cpu: &mut Cpu, at: u16| cpu.bus.guest_read_32(base.wrapping_add(at as u32));
    let back = word(cpu, sp);
    let count = word(cpu, sp.wrapping_add(4));
    let mask = word(cpu, sp.wrapping_add(8));
    let proc = word(cpu, sp.wrapping_add(12));
    // Its arguments are read here, not by builtin::call.
    crate::idle::reads_also(cpu, base.wrapping_add(sp as u32 + 4), 12);
    let params = generic_parameters(cpu, sp.wrapping_add(16), count, mask, true);
    let popped = 16 + 4 * params.len() as u32;
    ctx.gpr[ESP] = ctx.gpr[ESP] & 0xFFFF_0000 | (sp as u32 + popped) & 0xFFFF;
    ctx.seg[Seg::CS as usize] = (back >> 16) as u16;
    ctx.eip = back & 0xFFFF;
    thunk::enter32(cpu, ctx, proc, &params, thunk::POST_PLAIN, Vec::new());
    None
}

/// _CallProcEx32W(n, mask, proc, p1, ..., pn), C's: CallProc32W's call
/// with the parameters in the order C pushes them, bit 0 of `mask` for
/// p1, and left on the stack for the caller to take off. The count's
/// top bit, CPEX_DEST_CDECL in wownt16.h, says the 32-bit function is
/// C's rather than stdcall: either way the 16-bit stack is restored
/// after it, so only the count below it matters here.
fn call_proc_ex32w(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[count, mask, proc] = args else {
        unreachable!()
    };
    let count = count & !CPEX_DEST_CDECL;
    let at = cpu.sp().wrapping_add(16);
    let params = generic_parameters(cpu, at, count, mask, false);
    thunk::call32(cpu, proc, &params, thunk::POST_PLAIN, Vec::new());
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::win32::user32::message::tests::win16_process;

    /// GlobalFreeAll(0) and of the caller's PDB free the blocks the task
    /// allocated and those given to its PDB, and leave what it runs on: its
    /// database, its environment and its stack.
    #[test]
    fn global_free_all_leaves_what_the_task_runs_on() {
        const PDB: u16 = 0x100F;
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        win16_process(&mut cpu, &[1]);
        let cpu = &mut cpu;
        // The environment's selector is read from the PDB in memory.
        crate::win32::memory::init_test_pool(&mut cpu.bus);
        let memory = crate::win32::memory::Memory::new(&mut cpu.bus).unwrap();
        cpu.bus.win32.processes[0].memory = memory;
        let block = |cpu: &mut Cpu, at: u32, owner| {
            let base = 0x2_0000 + at * 0x1000;
            global::create_block(cpu, 0, base, 0x1000, owner, false, true).unwrap()
        };
        let database = block(cpu, 0, 0);
        global::give(cpu, database, database);
        let environment = block(cpu, 1, database);
        let stack = block(cpu, 2, database);
        let at = 0x2_0000 + dos::PDB_OFFSET + 0x2C;
        super::super::write_16(cpu, at, environment);
        assert_eq!(super::super::read_16(cpu, at), environment);
        let task = &mut cpu.bus.win32.win16.tasks[0];
        (task.handle, task.psp, task.stack16) = (database, PDB, (stack, 0));
        for owner in [0, PDB] {
            let plain = block(cpu, 3, database);
            let to_pdb = block(cpu, 4, database);
            global::give(cpu, to_pdb, PDB);
            assert_eq!(global_free_all(cpu, &[owner.into()]), Some(0));
            let there = |h| global::get(cpu, h).is_some();
            assert_eq!([plain, to_pdb].map(there), [false; 2]);
            assert_eq!([database, environment, stack].map(there), [true; 3]);
        }
    }

    /// GlobalLock gives back a selector that is no block's, and GlobalFree
    /// refuses it, as on Windows 98 SE (fixtures/probe-win16-task-psp).
    #[test]
    fn a_selector_that_is_no_blocks_locks_and_isnt_freed() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        win16_process(&mut cpu, &[1]);
        let cpu = &mut cpu;
        let sel = u32::from(dpmi::alloc_selectors(cpu, 1));
        assert_eq!(global_lock(cpu, &[sel]), Some(sel << 16));
        assert_eq!(global_free(cpu, &[sel]), Some(sel));
        assert!(dpmi::free_selector(cpu, sel as u16));
        assert_eq!(global_lock(cpu, &[sel]), Some(0));
        // A block's second selector is the block's, which GlobalLock finds
        // by its first one only.
        let block = global::create_block(cpu, 0, 0x2_0000, 0x1_8000, 0, false, true).unwrap();
        let first = u32::from(global::handle_to_sel(block));
        assert_eq!(global_lock(cpu, &[first]), Some(first << 16));
        assert_eq!(global_lock(cpu, &[first + 8]), Some(0));
    }

    /// AllocSelector copies a segment of more than 64 KB as a run of
    /// selectors, one for each 64 KB, and FreeSelector frees as many as the
    /// limit of the one it gets says, as Windows 98 SE does
    /// (fixtures/probe-win16-allocselector). Dark Seed II reads its
    /// pictures through the fifth.
    #[test]
    fn alloc_selector_gives_a_run_for_a_large_segment() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        win16_process(&mut cpu, &[1]);
        let cpu = &mut cpu;
        let base = 0x2_0000;
        let source = dpmi::alloc_selectors(cpu, 1);
        assert!(dpmi::set_base(cpu, source, base));
        let shown = |cpu: &Cpu, sel: u32| dpmi::limit(cpu, sel as u16);
        for (limit, count) in [(0xFFFF, 1), (0x1_0000, 2), (0x4_36F0, 5)] {
            assert!(dpmi::set_limit(cpu, source, limit));
            let run = alloc_selector(cpu, &[source as u32]).unwrap();
            for i in 0..count {
                let sel = run + 8 * i;
                assert_eq!(dpmi::base(cpu, sel as u16), base + (i << 16));
                assert_eq!(shown(cpu, sel), limit - (i << 16));
            }
            let next = alloc_selector(cpu, &[source as u32]).unwrap();
            assert!(next >= run + 8 * count || next + 8 * count <= run);
            free_selector(cpu, &[next]);
            assert_eq!(free_selector(cpu, &[run]), Some(0));
            for i in 0..count {
                assert_eq!(super::super::selector_base(cpu, (run + 8 * i) as u16), None);
            }
        }
        // With another limit the first takes only what that covers.
        let run = alloc_selector(cpu, &[source as u32]).unwrap();
        dpmi::set_limit(cpu, run as u16, 0x1_FFFF);
        free_selector(cpu, &[run]);
        assert_eq!(super::super::selector_base(cpu, run as u16 + 8), None);
        assert_eq!(shown(cpu, run + 16), 0x2_36F0);
        // Selectors that follow it go with it, whoever has them.
        let array = alloc_selector_array(cpu, &[3]).unwrap();
        dpmi::set_limit(cpu, array as u16, 0x1_0000);
        free_selector(cpu, &[array]);
        assert_eq!(super::super::selector_base(cpu, array as u16 + 8), None);
        assert!(super::super::selector_base(cpu, array as u16 + 16).is_some());
        // But not one the system keeps for a real-mode segment.
        let pair = alloc_selector_array(cpu, &[2]).unwrap();
        let real = pair as u16 + 8;
        cpu.bus.win32.win16.real_selectors.push((0x1234, real));
        dpmi::set_limit(cpu, pair as u16, 0x1_FFFF);
        free_selector(cpu, &[pair]);
        assert!(super::super::selector_base(cpu, real).is_some());
        // A flat one of 4 GB, whose run would pass the table's end, goes
        // alone.
        let pair = alloc_selector_array(cpu, &[2]).unwrap();
        dpmi::set_limit(cpu, pair as u16, u32::MAX);
        assert_eq!(free_selector(cpu, &[pair]), Some(0));
        assert_eq!(super::super::selector_base(cpu, pair as u16), None);
        assert!(super::super::selector_base(cpu, pair as u16 + 8).is_some());
        // One marked as not present has its limit still, and is copied as a
        // run.
        let absent = crate::dpmi::descriptor(base, 0x1_FFFF, 0x73, 0);
        let one = alloc_selector_array(cpu, &[1]).unwrap();
        let system = super::super::win16(cpu).system;
        ldt::write(cpu, system, one as u16, absent);
        assert_eq!(shown(cpu, one), 0x1_FFFF);
        let run = alloc_selector(cpu, &[one]).unwrap();
        assert_eq!(shown(cpu, run), 0x1_FFFF);
        assert_eq!(shown(cpu, run + 8), 0xFFFF);
        dpmi::free_run(cpu, run as u16);
        dpmi::free_selector(cpu, one as u16);
        // One that is no segment has no limit, and goes alone.
        let pair = alloc_selector_array(cpu, &[2]).unwrap();
        let absent = crate::dpmi::descriptor(base, 0x1_FFFF, 0, 0);
        ldt::write(cpu, system, pair as u16, absent);
        assert_eq!(free_selector(cpu, &[pair]), Some(0));
        assert!(super::super::selector_base(cpu, pair as u16 + 8).is_some());
        // Nothing to copy: a selector that isn't there until it is made one.
        let empty = alloc_selector(cpu, &[0]).unwrap();
        assert_ne!(empty, 0);
        assert_eq!(super::super::selector_base(cpu, empty as u16), None);
        set_selector_base(cpu, &[empty, 0x1_2345]);
        assert_eq!(super::super::selector_base(cpu, empty as u16), None);
        assert_eq!(get_selector_base(cpu, &[empty]), Some(0x1_2345));
        // DPMI's function 0006h gives the same base.
        let mut ctx = Context::default();
        ctx.gpr[thunk::EAX] = 0x0006;
        ctx.gpr[thunk::EBX] = empty;
        ctx.eflags = 1;
        assert!(dpmi::int31(cpu, &mut ctx));
        assert_eq!(ctx.eflags & 1, 0);
        assert_eq!(ctx.gpr[thunk::ECX] << 16 | ctx.gpr[thunk::EDX], 0x1_2345);
        // SelectorAccessRights doesn't make it one, and it keeps its base.
        set_selector_limit(cpu, &[empty, 0x678]);
        selector_access_rights(cpu, &[empty, 1, 0xF2]);
        assert_eq!(super::super::selector_base(cpu, empty as u16), None);
        assert_eq!(get_selector_base(cpu, &[empty]), Some(0x1_2345));
        assert_eq!(selector_access_rights(cpu, &[empty, 0, 0]), Some(0x12));
        // What it sets and gives in a data segment, and the limit after it.
        for (set, got, byte, limit) in [
            (0xF0, 0x10, 0xF1, 0xFFF),
            (0x70, 0x10, 0xF1, 0xFFF),
            (0x92, 0x12, 0xF3, 0xFFF),
            (0x93, 0x12, 0xF3, 0xFFF),
            (0x40F2, 0x4012, 0xF3, 0xFFF),
            (0x80F2, 0x8012, 0xF3, 0xFF_FFFF),
            (0x30F2, 0x1012, 0xF3, 0xFFF),
            (0xFA, 0x1A, 0xFB, 0xFFF),
            (0, 0, 0xE1, 0xFFF),
        ] {
            let one = alloc_selector_array(cpu, &[1]).unwrap();
            set_selector_limit(cpu, &[one, 0xFFF]);
            assert_eq!(selector_access_rights(cpu, &[one, 1, set]), Some(0));
            assert_eq!(selector_access_rights(cpu, &[one, 0, 0]), Some(got));
            assert_eq!(dpmi::limit(cpu, one as u16), limit, "{set:X}");
            let attr = super::super::selector_base(cpu, one as u16).unwrap().2;
            assert_eq!(attr & 0xFF, byte, "{set:X}");
            selector_access_rights(cpu, &[one, 1, 0xF2]);
            free_selector(cpu, &[one]);
        }
        // PrestoChangoSelector makes the empty one a segment.
        let alias = presto_chango_selector(cpu, &[source as u32, empty]);
        assert_eq!(alias, Some(empty));
        assert_eq!(shown(cpu, empty), 0x4_36F0);
    }

    /// GlobalUnWire gives FFFFh once the block isn't locked, which
    /// EcoQuest 2 waits for, and GlobalUnfix undoes GlobalFix. GlobalLock
    /// and GlobalUnlock, as LockSegment and UnlockSegment, count only for a
    /// discardable block. A page lock is in the count too, until
    /// GlobalPageUnlock takes it back. As on Windows 98 SE
    /// (fixtures/probe-win16-globalunwire).
    #[test]
    fn a_blocks_locks_count_as_on_windows() {
        let mut cpu = crate::win16::flat::tests::alias_machine();
        let cpu = &mut cpu;
        for discardable in [0, global::GMEM_DISCARDABLE] {
            let flags = global::GMEM_MOVEABLE | discardable;
            let block = global::create_block(cpu, flags, 0x1_0000, 1024, 0, false, false);
            let h = block.unwrap() as u32;
            let count = |cpu: &mut Cpu| global_flags(cpu, &[h]).unwrap() & 0xFF;
            global_wire(cpu, &[h]);
            global_fix(cpu, &[h]);
            global_lock(cpu, &[h]);
            let locks = (discardable != 0) as u32;
            assert_eq!(count(cpu), 2 + locks);
            assert_eq!(lock_segment(cpu, &[h | 1]), Some(h));
            assert_eq!(count(cpu), 2 + 2 * locks);
            unlock_segment(cpu, &[h]);
            assert_eq!(global_unlock(cpu, &[h]), Some(2 * locks));
            assert_eq!(count(cpu), 2);
            global_unfix(cpu, &[h]);
            assert_eq!(count(cpu), 1);
            global_wire(cpu, &[h]);
            assert_eq!(global_unwire(cpu, &[h]), Some(0));
            assert_eq!(global_unwire(cpu, &[h]), Some(0xFFFF));
            assert_eq!(global_unwire(cpu, &[h]), Some(0xFFFF));
            global_wire(cpu, &[h]);
            assert_eq!(global_page_lock(cpu, &[h]), Some(1));
            assert_eq!(count(cpu), 2);
            assert_eq!(global_page_unlock(cpu, &[h]), Some(0));
            assert_eq!(count(cpu), 1);
            assert_eq!(global_unwire(cpu, &[h]), Some(0xFFFF));
            // The locks left.
            for left in [1, 2, 3] {
                global_lock(cpu, &[h]);
                assert_eq!(count(cpu), left * locks);
            }
            for left in [2, 1, 0, 0] {
                assert_eq!(global_unlock(cpu, &[h]), Some(left * locks));
            }
            // A page lock that GlobalUnWire took from the count.
            global_page_lock(cpu, &[h]);
            assert_eq!(global_unwire(cpu, &[h]), Some(0xFFFF));
            assert_eq!(global_page_unlock(cpu, &[h]), Some(0));
            assert_eq!(count(cpu), 0xFF);
            // 255 is none left, and stays, but for a new lock and a page
            // unlock.
            assert_eq!(global_unfix(cpu, &[h]), Some(h));
            assert_eq!(global_fix(cpu, &[h]), Some(h));
            lock_segment(cpu, &[h | 1]);
            assert_eq!(global_unwire(cpu, &[h]), Some(0xFFFF));
            assert_eq!(global_unlock(cpu, &[h]), Some(0));
            assert_eq!(count(cpu), 0xFF);
            global_wire(cpu, &[h]);
            assert_eq!(count(cpu), 0);
            // 255 page locks are the most: one more gives 0 and adds
            // nothing.
            for locks in 1..=255 {
                assert_eq!(global_page_lock(cpu, &[h]), Some(locks));
            }
            assert_eq!(global_page_lock(cpu, &[h]), Some(0));
            assert_eq!(count(cpu), 255);
            for left in (0..255).rev() {
                assert_eq!(global_page_unlock(cpu, &[h]), Some(left));
            }
            assert_eq!(count(cpu), 0);
            // GlobalDiscard goes by the lock count, not the page locks.
            let discard = |cpu: &mut Cpu| global::realloc(cpu, h as u16, 0, global::GMEM_MOVEABLE);
            global_page_lock(cpu, &[h]);
            assert_eq!(discard(cpu), 0);
            assert_eq!(global_unwire(cpu, &[h]), Some(0xFFFF));
            assert_eq!(discard(cpu) as u32, h * locks);
            if discardable != 0 {
                assert_eq!(global_page_unlock(cpu, &[h]), Some(0));
                assert_eq!(count(cpu), 0);
                // None is left for when GlobalReAlloc makes it anew.
                let block = global::arena_mut(&mut cpu.bus.win32.win16, h as u16);
                assert_eq!(block.unwrap().page_lock, 0);
            }
        }
        for h in [0, 0x7FF7] {
            assert_eq!(global_page_lock(cpu, &[h]), Some(0));
            assert_eq!(global_page_unlock(cpu, &[h]), Some(0));
        }
        let flags = global::GMEM_MOVEABLE | global::GMEM_DISCARDABLE;
        let h = global::alloc(cpu, flags, 0, 0, false) as u32;
        assert_eq!(global_wire(cpu, &[h]), Some(h << 16));
        assert_eq!(global_unwire(cpu, &[h]), Some(h));
        assert_eq!(global_page_lock(cpu, &[h]), Some(0));
    }

    /// MemManInfo and DPMI 0500h write the fields in MEMMANINFO's order
    /// after its dwSize: dwLargestFreeBlock, dwMaxPagesAvailable,
    /// dwMaxPagesLockable, dwTotalLinearSpace, dwTotalUnlockedPages,
    /// dwFreePages, dwTotalPages, dwFreeLinearSpace, dwSwapFilePages. In
    /// the last one's place DPMI has all the swap file may grow to.
    #[test]
    fn memory_info_fields_are_in_memmaninfos_order() {
        let info = MemoryInfo {
            largest_free: 1,
            max_pages_available: 2,
            max_pages_lockable: 3,
            total_linear_pages: 4,
            total_unlocked_pages: 5,
            free_pages: 6,
            total_pages: 7,
            free_linear_pages: 8,
            swap_file_pages: 9,
            page_file_pages: 10,
        };
        assert_eq!(info.fields(), [1, 2, 3, 4, 5, 6, 7, 8, 9]);
        assert_eq!(info.dpmi_fields(), [1, 2, 3, 4, 5, 6, 7, 8, 10]);
    }

    /// With a pool, the figures hang together as on Windows 98 SE: the
    /// total is the RAM's pages, the free ones are no more than that,
    /// the swap file is as large as the RAM, what can be allocated is both
    /// together, GetFreeSpace is no more than the RAM, and GlobalCompact
    /// no more than GlobalAlloc's limit. The linear space and DPMI's swap
    /// file have the page file's full size, 1 GB whatever the RAM is.
    #[test]
    fn memory_info_comes_from_the_pool_and_page_file() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        let page = crate::win32::memory::PAGE;
        let ram = cpu.bus.ram().len() as u32;
        assert_eq!(memory_info(&cpu).total_pages, ram / page);
        assert_eq!(memory_info(&cpu).free_pages, 0);
        crate::win32::memory::init_test_pool(&mut cpu.bus);
        let info = memory_info(&cpu);
        assert_eq!(info.total_pages, ram / page);
        assert!(info.free_pages > 0 && info.free_pages <= info.total_pages);
        assert_eq!(info.swap_file_pages, ram / page);
        assert_eq!(info.max_pages_available, ram / page * 2);
        assert_eq!(info.largest_free, info.max_pages_available * page);
        let file = (1 << 30) / page;
        assert_eq!(info.total_linear_pages, file + info.total_pages);
        assert_eq!(info.dpmi_fields()[8], file);
        assert_eq!(free_space(&cpu), info.total_pages * page);
        assert_eq!(global_compact(&mut cpu, &[0]), Some(global::MAX_ALLOC));

        // With less RAM than GlobalAlloc's limit, GlobalCompact gives what
        // GetFreeSpace does.
        let mut small = Cpu::with_memory(std::path::PathBuf::from("."), 8);
        crate::win32::memory::init_test_pool(&mut small.bus);
        assert_eq!(free_space(&small), 8 << 20);
        assert_eq!(global_compact(&mut small, &[0]), Some(8 << 20));
    }

    /// DirectedYield hands its turn to the task it names, before another
    /// task that is ready, and its caller waits for its turn too: Memphis
    /// Math's login yields so to the story it closes. A task that ended,
    /// or a handle that is no task's, gets no turn, and the call is a
    /// plain Yield.
    #[test]
    fn directed_yield_hands_the_named_task_the_next_turn() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        win16_process(&mut cpu, &[1, 2, 3]);
        for (t, handle) in cpu.bus.win32.win16.tasks.iter_mut().zip([0x10, 0x20, 0x30]) {
            t.handle = handle;
        }
        // Thread 1 runs and holds the lock until it yields, which lets go
        // of it (task::yield_now).
        let turn = |cpu: &mut Cpu, handle| {
            task::entered(&mut cpu.bus.win32, 1);
            direct_turn(cpu, handle);
            cpu.bus.win32.win16.lock = 0;
        };
        // The threads' places in the process: 0 runs task 1, 1 task 2 and
        // 2 task 3.
        let may_run = |cpu: &Cpu, t| task::may_run(&cpu.bus.win32, 0, t);
        turn(&mut cpu, 0x30);
        assert!(may_run(&cpu, 2));
        assert!(!may_run(&cpu, 1) && !may_run(&cpu, 0));
        // Task 3 ran; a handle that is no task's hands no turn.
        task::entered(&mut cpu.bus.win32, 3);
        turn(&mut cpu, 0x1234);
        assert_eq!(cpu.bus.win32.win16.directed, 0);
        cpu.bus.win32.win16.tasks[1].exit_code = Some(0);
        turn(&mut cpu, 0x20);
        assert_eq!(cpu.bus.win32.win16.directed, 0);
    }
}
