//! KERNEL32.DLL: the process, its console and the table of functions;
//! the other parts in the modules below.

pub(super) mod atom;
pub(super) mod change;
pub(crate) mod comm;
pub(in crate::win32) mod comm_config;
pub(super) mod console;
mod device;
mod disk;
pub(crate) use disk::{drives, free_space};
mod env;
pub(crate) mod fibers;
mod file;
pub(crate) use file::{loaded_module, retry_at};
mod global;
mod locale;
pub(crate) mod lz;
mod mapping;
mod memory;
mod message;
pub(super) mod module;
pub(crate) mod path;
pub(super) mod pipe;
mod process;
pub use process::ProgramInLine;
mod profile;
pub(in crate::win32) use profile::{profile_entries, profile_int, profile_number, profile_values};
pub(crate) use profile::{profile_text_value, profile_value, update_profile};
mod sort;
pub(super) mod sync;
pub(crate) use sync::{past_trap, run_apcs};
mod system_messages;
mod text;
mod threads;
pub(crate) mod time;
mod toolhelp;
mod utf;
mod win98;
pub use win98::is_directory;
pub(crate) use win98::long_name;
pub(crate) mod virtual_memory;
mod vxd;
pub(super) use vxd::call_returned as vxd_call_returned;

pub(super) use locale::enum_returned;
pub(crate) use locale::{NumberStyle, date_text, locale_text, number_text, time_text};
pub(super) use message::system_text;
pub(crate) use path::{change_directory, current_directory, find_entries, full_path, matches};
pub(crate) use process::{spawn, startup_for_dos_child, startup_show, startup_showing};
pub(super) use process::{
    DETACHED_PROCESS, STARTUPINFO_SIZE, gives_std_handles, startup_handle, win_exec_step,
};
pub(super) use file::{
    CREATE_ALWAYS, CREATE_NEW, FILE_SHARE_READ, FILE_SHARE_WRITE, GENERIC_READ, GENERIC_WRITE,
    OPEN_ALWAYS, OPEN_EXISTING, TRUNCATE_EXISTING, get_file_time, io_locked, new_file, open_file,
    open_of, resize_locked,
};

use super::stubs::{Api, Conv, Dll};
use crate::cpu::Cpu;
use crate::win16::flat;

/// Windows 95's KERNEL32 is at BFF70000h, which programs and their copy
/// protection check to tell Windows 9x from NT.
pub static DLL: Dll = Dll {
    name: "KERNEL32.DLL",
    base: 0xBFF7_0000,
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

/// A stdcall function that is x86 code (`Conv::Code`), whose `handler`
/// runs only in a state saved when it was a trap.
const fn code(
    name: &'static str,
    ordinal: u16,
    args: u8,
    code: &'static [u8],
    handler: super::stubs::Handler,
) -> Api {
    Api {
        name,
        ordinal,
        args,
        conv: Conv::Code(code),
        handler,
    }
}

/// One of the functions Windows 95 and 98 export as their shared stub
/// for what they don't implement: `xor eax,eax; mov cl,stub; jmp`. The
/// stub's tail sets ERROR_CALL_NOT_IMPLEMENTED, takes the low four bits
/// of `stub` as the number of arguments to pop, and returns by the high
/// four: -1 for Fh, 1 (ERROR_INVALID_FUNCTION, for the tape functions)
/// for 1, and 0 (FALSE or NULL) for 0. Eh (120) and Dh (50) are in the
/// tail too, and no function of either system has them.
const fn shared(name: &'static str, ordinal: u16, stub: u8) -> Api {
    let handler: super::stubs::Handler = match stub >> 4 {
        0 => not_implemented,
        1 => not_implemented_one,
        0xF => not_implemented_handle,
        _ => panic!("no shared stub returns that"),
    };
    stdcall(name, ordinal, stub & 0xF, handler)
}

/// The functions. Append only (see `stubs`).
static APIS: &[Api] = &[
    // Where the program's entry point returns to: it ends with the
    // value it returned.
    stdcall("ProcessReturn", 0, 0, process_return),
    stdcall("ExitProcess", 248, 1, exit_process),
    stdcall("GetStdHandle", 443, 1, get_std_handle),
    stdcall("WriteFile", 822, 5, file::write_file),
    stdcall("WriteConsoleA", 813, 5, file::write_console),
    stdcall("GetCommandLineA", 329, 0, get_command_line),
    stdcall("GetVersion", 476, 0, get_version),
    stdcall("GetModuleHandleA", 397, 1, get_module_handle),
    code("GetLastError", 385, 0, GET_LAST_ERROR, get_last_error),
    code("SetLastError", 724, 1, SET_LAST_ERROR, set_last_error),
    stdcall("GetTickCount", 470, 0, get_tick_count),
    stdcall("GetEnvironmentVariableA", 365, 3, get_environment_variable),
    stdcall("SetEnvironmentVariableA", 711, 2, set_environment_variable),
    stdcall("TlsAlloc", 770, 0, memory::tls_alloc),
    stdcall("TlsFree", 772, 1, memory::tls_free),
    code(
        "TlsGetValue",
        774,
        1,
        memory::TLS_GET_VALUE,
        memory::tls_get_value,
    ),
    code(
        "TlsSetValue",
        775,
        2,
        memory::TLS_SET_VALUE,
        memory::tls_set_value,
    ),
    stdcall("GetProcessHeap", 422, 0, memory::get_process_heap),
    stdcall("HeapAlloc", 509, 3, memory::heap_alloc),
    stdcall("HeapFree", 513, 3, memory::heap_free),
    stdcall("HeapReAlloc", 515, 4, memory::heap_realloc),
    stdcall("HeapSize", 517, 3, memory::heap_size),
    code(
        "InterlockedIncrement",
        528,
        1,
        memory::INTERLOCKED_INCREMENT,
        memory::interlocked_increment,
    ),
    code(
        "InterlockedDecrement",
        525,
        1,
        memory::INTERLOCKED_DECREMENT,
        memory::interlocked_decrement,
    ),
    code(
        "InterlockedExchange",
        526,
        2,
        memory::INTERLOCKED_EXCHANGE,
        memory::interlocked_exchange,
    ),
    stdcall("GetProcAddress", 419, 2, module::get_proc_address),
    stdcall("GetVersionExA", 477, 1, module::get_version_ex),
    stdcall("GetLogicalDrives", 391, 0, disk::get_logical_drives),
    stdcall("GetDriveTypeA", 360, 1, disk::get_drive_type),
    stdcall("GetDriveTypeW", 361, 1, not_implemented),
    stdcall("GetDiskFreeSpaceA", 356, 5, disk::get_disk_free_space),
    stdcall("GetDiskFreeSpaceW", 359, 5, not_implemented),
    stdcall("GetSystemTime", 454, 1, time::get_system_time),
    stdcall("GetLocalTime", 386, 1, time::get_system_time),
    stdcall(
        "SystemTimeToFileTime",
        763,
        2,
        time::system_time_to_file_time,
    ),
    stdcall(
        "FileTimeToSystemTime",
        274,
        2,
        time::file_time_to_system_time,
    ),
    stdcall("FileTimeToLocalFileTime", 273, 2, time::copy_file_time),
    stdcall("LocalFileTimeToFileTime", 563, 2, time::copy_file_time),
    stdcall(
        "DosDateTimeToFileTime",
        221,
        3,
        time::dos_date_time_to_file_time,
    ),
    stdcall(
        "FileTimeToDosDateTime",
        272,
        3,
        time::file_time_to_dos_date_time,
    ),
    stdcall(
        "GetTimeZoneInformation",
        473,
        1,
        time::get_time_zone_information,
    ),
    stdcall("WideCharToMultiByte", 811, 8, text::wide_char_to_multi_byte),
    stdcall("MultiByteToWideChar", 594, 6, text::multi_byte_to_wide_char),
    // Where calls into the program return to (call.rs), the idle loop,
    // and where threads start and their functions return to.
    stdcall("CallReturn", 0, 0, call_return),
    Api {
        name: "Idle",
        ordinal: 0,
        args: 0,
        conv: Conv::Loop,
        handler: idle,
    },
    stdcall("ThreadStart", 0, 0, thread_start),
    stdcall("ThreadReturn", 0, 0, threads::thread_return),
    stdcall("CreateThread", 205, 6, threads::create_thread),
    stdcall("ExitThread", 249, 1, threads::exit_thread),
    stdcall("GetCurrentThread", 348, 0, threads::get_current_thread),
    stdcall("GetCurrentThreadId", 349, 0, threads::get_current_thread_id),
    stdcall("GetCurrentProcess", 346, 0, threads::get_current_process),
    stdcall("GetCurrentProcessId", 347, 0, threads::get_current_process_id),
    stdcall("GetExitCodeThread", 369, 2, threads::get_exit_code_thread),
    stdcall("GetExitCodeProcess", 368, 2, threads::get_exit_code_process),
    stdcall("TerminateThread", 766, 2, threads::terminate_thread),
    stdcall("TerminateProcess", 765, 2, threads::terminate_process),
    stdcall("SuspendThread", 760, 1, threads::suspend_thread),
    stdcall("ResumeThread", 654, 1, threads::resume_thread),
    stdcall("GetThreadPriority", 466, 1, threads::get_thread_priority),
    stdcall("SetThreadPriority", 747, 2, threads::set_thread_priority),
    stdcall("GetThreadContext", 464, 2, threads::get_thread_context),
    stdcall("SetThreadContext", 743, 2, threads::set_thread_context),
    stdcall("CloseHandle", 160, 1, threads::close_handle),
    stdcall("DuplicateHandle", 222, 7, threads::duplicate_handle),
    stdcall("CreateEventA", 182, 4, sync::create_event),
    stdcall("OpenEventA", 596, 3, sync::open_event),
    stdcall("SetEvent", 714, 1, sync::set_event),
    stdcall("ResetEvent", 651, 1, sync::reset_event),
    stdcall("PulseEvent", 559, 1, sync::pulse_event),
    stdcall("CreateMutexA", 193, 3, sync::create_mutex),
    stdcall("OpenMutexA", 601, 3, sync::open_mutex),
    stdcall("ReleaseMutex", 645, 1, sync::release_mutex),
    stdcall("CreateSemaphoreA", 201, 4, sync::create_semaphore),
    stdcall("OpenSemaphoreA", 605, 3, sync::open_semaphore),
    stdcall("ReleaseSemaphore", 646, 3, sync::release_semaphore),
    stdcall("WaitForSingleObject", 807, 2, sync::wait_for_single_object),
    stdcall("WaitForSingleObjectEx", 808, 3, sync::wait_for_single_object),
    stdcall(
        "WaitForMultipleObjects",
        805,
        4,
        sync::wait_for_multiple_objects,
    ),
    stdcall(
        "WaitForMultipleObjectsEx",
        806,
        5,
        sync::wait_for_multiple_objects,
    ),
    stdcall("Sleep", 758, 1, sync::sleep),
    stdcall("SleepEx", 759, 2, sync::sleep),
    // Critical sections are x86 code (sync.rs), which traps only to make
    // or free a section's object and to wait or wake a waiter. The
    // handlers are for states saved before, whose stubs trap.
    code(
        "InitializeCriticalSection",
        522,
        1,
        sync::INITIALIZE_CRITICAL_SECTION,
        sync::initialize_critical_section,
    ),
    code(
        "DeleteCriticalSection",
        214,
        1,
        sync::DELETE_CRITICAL_SECTION,
        sync::delete_critical_section,
    ),
    code(
        "EnterCriticalSection",
        225,
        1,
        sync::ENTER_CRITICAL_SECTION,
        sync::enter_critical_section,
    ),
    code(
        "LeaveCriticalSection",
        552,
        1,
        sync::LEAVE_CRITICAL_SECTION,
        sync::leave_critical_section,
    ),
    // Windows 98 SE's is one of its stubs that fail with
    // ERROR_CALL_NOT_IMPLEMENTED and return FALSE; Windows 95 has none.
    stdcall("TryEnterCriticalSection", 779, 1, not_implemented),
    stdcall("RaiseException", 627, 4, super::seh::raise_exception),
    stdcall("RtlUnwind", 657, 4, super::seh::rtl_unwind),
    stdcall(
        "UnhandledExceptionFilter",
        784,
        1,
        super::seh::unhandled_exception_filter,
    ),
    stdcall(
        "SetUnhandledExceptionFilter",
        750,
        1,
        super::seh::set_unhandled_exception_filter,
    ),
    stdcall("CreateProcessA", 198, 10, process::create_process_a),
    stdcall("OpenProcess", 603, 3, process::open_process),
    stdcall("GetStartupInfoA", 441, 1, process::get_startup_info),
    stdcall("CreateRemoteThread", 200, 7, not_implemented),
    stdcall("GetThreadTimes", 469, 5, not_implemented),
    stdcall("GetProcessTimes", 426, 5, not_implemented),
    stdcall(
        "GetProcessAffinityMask",
        420,
        3,
        process::get_process_affinity_mask,
    ),
    stdcall(
        "SetThreadAffinityMask",
        742,
        2,
        process::set_thread_affinity_mask,
    ),
    stdcall("GetPriorityClass", 408, 1, process::get_priority_class),
    stdcall("SetPriorityClass", 731, 2, process::set_priority_class),
    stdcall("ReadProcessMemory", 641, 5, process::read_process_memory),
    stdcall("WriteProcessMemory", 831, 5, process::write_process_memory),
    stdcall(
        "FlushInstructionCache",
        297,
        3,
        process::flush_instruction_cache,
    ),
    stdcall("SetErrorMode", 713, 1, process::set_error_mode),
    stdcall("GetProcessVersion", 427, 1, process::get_process_version),
    stdcall("FatalAppExitA", 269, 2, process::fatal_app_exit),
    stdcall("FatalExit", 271, 1, process::fatal_exit),
    stdcall("CreateEventW", 183, 4, not_implemented),
    stdcall("CreateMutexW", 194, 3, not_implemented),
    stdcall("CreateSemaphoreW", 202, 4, not_implemented),
    stdcall("OpenEventW", 597, 3, not_implemented),
    stdcall("OpenMutexW", 602, 3, not_implemented),
    stdcall("OpenSemaphoreW", 606, 3, not_implemented),

    stdcall("VirtualAlloc", 793, 4, virtual_memory::virtual_alloc),
    stdcall("VirtualFree", 795, 3, virtual_memory::virtual_free),
    stdcall("VirtualProtect", 798, 4, virtual_memory::virtual_protect),
    stdcall("VirtualProtectEx", 799, 5, virtual_memory::virtual_protect_ex),
    stdcall("VirtualQuery", 800, 3, virtual_memory::virtual_query),
    stdcall("VirtualQueryEx", 801, 4, virtual_memory::virtual_query_ex),
    stdcall("VirtualLock", 797, 2, virtual_memory::virtual_lock),
    stdcall("VirtualUnlock", 802, 2, virtual_memory::virtual_lock),
    stdcall("HeapCreate", 511, 3, memory::heap_create),
    stdcall("HeapDestroy", 512, 1, memory::heap_destroy),
    stdcall("HeapValidate", 519, 3, memory::heap_validate),
    stdcall("HeapCompact", 510, 2, memory::heap_compact),
    stdcall("HeapLock", 514, 1, memory::heap_lock),
    stdcall("HeapUnlock", 518, 1, memory::heap_lock),
    stdcall("HeapWalk", 520, 2, not_implemented),
    stdcall("GetProcessHeaps", 423, 2, memory::get_process_heaps),
    stdcall("GlobalAlloc", 486, 2, global::global_alloc),
    stdcall("GlobalFree", 493, 1, global::global_free),
    stdcall("GlobalReAlloc", 499, 3, global::global_realloc),
    stdcall("GlobalSize", 500, 1, global::global_size),
    stdcall("GlobalLock", 497, 1, global::global_lock),
    stdcall("GlobalUnlock", 503, 1, global::global_unlock),
    stdcall("GlobalHandle", 496, 1, global::global_handle),
    stdcall("GlobalFlags", 492, 1, global::global_flags),
    stdcall("GlobalMemoryStatus", 498, 1, global::global_memory_status),
    stdcall("GlobalCompact", 487, 1, global::global_compact),
    stdcall("GlobalFix", 491, 1, global::global_fix),
    stdcall("GlobalUnfix", 502, 1, global::global_unfix),
    stdcall("GlobalWire", 504, 1, global::global_fix),
    stdcall("GlobalUnWire", 501, 1, global::global_unfix),
    stdcall("LocalAlloc", 560, 2, global::global_alloc),
    stdcall("LocalFree", 565, 1, global::global_free),
    stdcall("LocalReAlloc", 568, 3, global::global_realloc),
    stdcall("LocalSize", 570, 1, global::global_size),
    stdcall("LocalLock", 567, 1, global::global_lock),
    stdcall("LocalUnlock", 571, 1, global::global_unlock),
    stdcall("LocalHandle", 566, 1, global::global_handle),
    stdcall("LocalFlags", 564, 1, global::local_flags),
    stdcall("LocalCompact", 562, 1, global::global_compact),
    stdcall("LocalShrink", 569, 2, global::local_shrink),
    stdcall("IsBadReadPtr", 533, 2, virtual_memory::is_bad_read_ptr),
    stdcall("IsBadWritePtr", 536, 2, virtual_memory::is_bad_write_ptr),
    stdcall("IsBadCodePtr", 530, 1, virtual_memory::is_bad_code_ptr),
    stdcall("IsBadStringPtrA", 534, 2, virtual_memory::is_bad_string_ptr_a),
    stdcall("IsBadStringPtrW", 535, 2, virtual_memory::is_bad_string_ptr_w),
    stdcall("IsBadHugeReadPtr", 531, 2, virtual_memory::is_bad_read_ptr),
    stdcall("IsBadHugeWritePtr", 532, 2, virtual_memory::is_bad_write_ptr),
    stdcall("RtlMoveMemory", 656, 3, virtual_memory::rtl_move_memory),
    stdcall("RtlFillMemory", 655, 3, virtual_memory::rtl_fill_memory),
    stdcall("RtlZeroMemory", 658, 2, virtual_memory::rtl_zero_memory),
    stdcall("GetSystemInfo", 452, 1, virtual_memory::get_system_info),
    stdcall("CreateFileMappingA", 186, 6, mapping::create_file_mapping_a),
    stdcall("CreateFileMappingW", 187, 6, not_implemented),
    stdcall("OpenFileMappingA", 599, 3, mapping::open_file_mapping_a),
    stdcall("OpenFileMappingW", 600, 3, not_implemented),
    stdcall("MapViewOfFile", 585, 5, mapping::map_view_of_file),
    stdcall("MapViewOfFileEx", 586, 6, mapping::map_view_of_file_ex),
    stdcall("UnmapViewOfFile", 788, 1, mapping::unmap_view_of_file),
    stdcall("FlushViewOfFile", 298, 2, mapping::flush_view_of_file),

    // Files, directories, paths and the console.
    stdcall("CreateFileA", 185, 7, file::create_file),
    // Windows 9x's shared stub, which returns NULL.
    shared("CreateFileW", 188, 0x07),
    stdcall("ReadFile", 638, 5, file::read_file),
    stdcall("SetFilePointer", 719, 4, file::set_file_pointer),
    stdcall("GetFileSize", 375, 2, file::get_file_size),
    stdcall("GetFileType", 377, 1, file::get_file_type),
    stdcall("FlushFileBuffers", 296, 1, file::flush_file_buffers),
    stdcall("SetEndOfFile", 710, 1, file::set_end_of_file),
    stdcall("GetFileInformationByHandle", 374, 2, file::get_file_information_by_handle),
    stdcall("GetFileTime", 376, 4, file::get_file_time),
    stdcall("SetFileTime", 720, 4, file::set_file_time),
    stdcall("LockFile", 572, 5, file::lock_file),
    stdcall("UnlockFile", 786, 5, file::unlock_file),
    stdcall("LockFileEx", 573, 6, file::lock_file_ex),
    stdcall("UnlockFileEx", 787, 5, file::lock_file_ex),
    stdcall("GetOverlappedResult", 407, 4, file::get_overlapped_result),
    stdcall("ReadFileEx", 639, 5, file::file_ex),
    stdcall("WriteFileEx", 823, 5, file::file_ex),
    stdcall("_lopen", 844, 2, file::lopen),
    stdcall("_lcreat", 842, 2, file::lcreat),
    stdcall("_lclose", 841, 1, file::lclose),
    stdcall("_lread", 845, 3, file::lread),
    stdcall("_hread", 839, 3, file::lread),
    stdcall("_lwrite", 846, 3, file::lwrite),
    stdcall("_hwrite", 840, 3, file::lwrite),
    stdcall("_llseek", 843, 3, file::llseek),
    stdcall("OpenFile", 598, 3, file::open_file_16),
    stdcall("SetHandleCount", 722, 1, file::set_handle_count),
    stdcall("DeleteFileA", 216, 1, path::delete_file),
    stdcall("DeleteFileW", 217, 1, not_implemented),
    stdcall("MoveFileA", 589, 2, path::move_file),
    stdcall("MoveFileW", 592, 2, not_implemented),
    stdcall("CopyFileA", 173, 3, path::copy_file),
    stdcall("CopyFileW", 176, 3, not_implemented),
    stdcall("GetFileAttributesA", 370, 1, path::get_file_attributes),
    stdcall("GetFileAttributesW", 373, 1, not_implemented_handle),
    stdcall("SetFileAttributesA", 717, 2, path::set_file_attributes),
    stdcall("SetFileAttributesW", 718, 2, not_implemented),
    stdcall("FindFirstFileA", 284, 2, path::find_first_file),
    stdcall("FindFirstFileW", 287, 2, not_implemented_handle),
    stdcall("FindNextFileA", 289, 2, path::find_next_file),
    stdcall("FindNextFileW", 290, 2, not_implemented),
    stdcall("FindClose", 280, 1, path::find_close),
    stdcall("CreateDirectoryA", 178, 2, path::create_directory),
    stdcall("CreateDirectoryW", 181, 2, not_implemented),
    stdcall("RemoveDirectoryA", 647, 1, path::remove_directory),
    stdcall("RemoveDirectoryW", 648, 1, not_implemented),
    stdcall("GetCurrentDirectoryA", 344, 2, path::get_current_directory),
    stdcall("GetCurrentDirectoryW", 345, 2, not_implemented),
    stdcall("SetCurrentDirectoryA", 705, 1, path::set_current_directory),
    stdcall("SetCurrentDirectoryW", 706, 1, not_implemented),
    stdcall("GetFullPathNameA", 378, 4, path::get_full_path_name),
    stdcall("GetFullPathNameW", 379, 4, not_implemented),
    stdcall("GetShortPathNameA", 439, 3, path::get_short_path_name),
    stdcall("GetShortPathNameW", 440, 3, not_implemented),
    stdcall("GetTempPathA", 462, 2, path::get_temp_path),
    stdcall("GetTempPathW", 463, 2, not_implemented),
    stdcall("GetTempFileNameA", 460, 4, path::get_temp_file_name),
    stdcall("GetTempFileNameW", 461, 4, not_implemented),
    stdcall("SearchPathA", 681, 6, path::search_path),
    stdcall("SearchPathW", 682, 6, not_implemented),
    stdcall("GetWindowsDirectoryA", 481, 2, path::get_windows_directory),
    stdcall("GetWindowsDirectoryW", 482, 2, not_implemented),
    stdcall("GetSystemDirectoryA", 450, 2, path::get_system_directory),
    stdcall("GetSystemDirectoryW", 451, 2, not_implemented),
    stdcall("ReadConsoleA", 628, 5, console::read_console),
    stdcall("GetConsoleMode", 337, 2, console::get_console_mode),
    stdcall("SetConsoleMode", 697, 2, console::set_console_mode),
    stdcall("SetConsoleCtrlHandler", 694, 2, console::set_console_ctrl_handler),
    stdcall("GetConsoleScreenBufferInfo", 339, 2, console::get_console_screen_buffer_info),
    stdcall("SetConsoleCursorPosition", 696, 2, console::set_console_cursor_position),
    stdcall("FillConsoleOutputCharacterA", 276, 5, console::fill_console_output_character),
    stdcall("FillConsoleOutputAttribute", 275, 5, console::fill_console_output_attribute),
    stdcall("WriteConsoleOutputA", 816, 5, console::write_console_output),
    stdcall("SetConsoleTextAttribute", 700, 2, console::set_console_text_attribute),
    stdcall("AllocConsole", 123, 0, console::alloc_console),
    stdcall("FreeConsole", 303, 0, console::free_console),
    stdcall("GetConsoleCP", 335, 0, console::get_console_cp),
    stdcall("GetConsoleOutputCP", 338, 0, console::get_console_cp),
    stdcall("SetStdHandle", 736, 2, console::set_std_handle),
    stdcall("GetNumberOfConsoleInputEvents", 404, 2, console::get_number_of_console_input_events),
    stdcall("PeekConsoleInputA", 612, 4, console::peek_console_input),
    stdcall("ReadConsoleInputA", 629, 4, console::read_console_input),
    stdcall("FlushConsoleInputBuffer", 295, 1, console::flush_console_input_buffer),
    stdcall("SetConsoleTitleA", 701, 1, console::set_console_title),

    // Where the main thread starts when DLLs that came with the program
    // have entry points, which run before the program's.
    stdcall("ProcessStart", 0, 0, module::process_start),
    stdcall("LoadLibraryA", 553, 1, module::load_library),
    stdcall("LoadLibraryExA", 554, 3, module::load_library_ex),
    stdcall("FreeLibrary", 307, 1, module::free_library),
    stdcall(
        "FreeLibraryAndExitThread",
        308,
        2,
        module::free_library_and_exit_thread,
    ),
    stdcall("GetModuleFileNameA", 395, 3, module::get_module_file_name),
    stdcall("GetModuleFileNameW", 396, 3, not_implemented),
    stdcall(
        "DisableThreadLibraryCalls",
        219,
        1,
        module::disable_thread_library_calls,
    ),
    stdcall("FindResourceA", 291, 3, module::find_resource),
    stdcall("FindResourceExA", 292, 4, module::find_resource_ex),
    stdcall("LoadResource", 558, 2, module::load_resource),
    stdcall("LockResource", 574, 1, module::lock_resource),
    stdcall("SizeofResource", 757, 2, module::sizeof_resource),
    stdcall("FreeResource", 309, 1, module::free_resource),
    stdcall("EnumResourceTypesA", 238, 3, module::enum_resource_types),
    stdcall("EnumResourceNamesA", 236, 4, module::enum_resource_names),
    stdcall("LoadLibraryW", 556, 1, not_implemented),
    stdcall("LoadLibraryExW", 555, 3, not_implemented),
    stdcall("GetModuleHandleW", 398, 1, not_implemented),

    stdcall("lstrlenA", 864, 1, text::lstrlen_a),
    stdcall("lstrcpyA", 858, 2, text::lstrcpy_a),
    stdcall("lstrcpynA", 861, 3, text::lstrcpyn_a),
    stdcall("lstrcatA", 849, 2, text::lstrcat_a),
    stdcall("lstrcmpA", 852, 2, text::lstrcmp_a),
    stdcall("lstrcmpiA", 855, 2, text::lstrcmpi_a),
    stdcall("lstrlenW", 865, 1, text::lstrlen_w),
    stdcall("lstrcpyW", 859, 2, not_implemented),
    stdcall("lstrcpynW", 862, 3, not_implemented),
    stdcall("lstrcatW", 850, 2, not_implemented),
    stdcall("lstrcmpW", 853, 2, not_implemented),
    stdcall("lstrcmpiW", 856, 2, not_implemented),
    stdcall("GetACP", 312, 0, text::get_acp),
    stdcall("GetOEMCP", 406, 0, text::get_oem_cp),
    stdcall("GetCPInfo", 318, 2, text::get_cp_info),
    stdcall("IsValidCodePage", 544, 1, text::is_valid_code_page),
    stdcall("IsDBCSLeadByte", 537, 1, text::is_dbcs_lead_byte),
    stdcall("IsDBCSLeadByteEx", 538, 2, text::is_dbcs_lead_byte_ex),
    stdcall("GetStringTypeA", 444, 5, sort::get_string_type_a),
    stdcall("GetStringTypeExA", 445, 5, sort::get_string_type_a),
    stdcall("GetStringTypeW", 447, 4, not_implemented),
    stdcall("GetStringTypeExW", 446, 5, not_implemented),
    stdcall("CompareStringA", 166, 6, sort::compare_string_a),
    stdcall("CompareStringW", 167, 6, not_implemented),
    stdcall("LCMapStringA", 550, 6, sort::lc_map_string_a),
    stdcall("LCMapStringW", 551, 6, not_implemented),
    stdcall("GetLocaleInfoA", 387, 4, locale::get_locale_info_a),
    stdcall("GetLocaleInfoW", 388, 4, not_implemented),
    stdcall("SetLocaleInfoA", 726, 3, locale::set_locale_info_a),
    stdcall("GetUserDefaultLCID", 474, 0, locale::get_default_lcid),
    stdcall("GetSystemDefaultLCID", 448, 0, locale::get_default_lcid),
    stdcall("GetUserDefaultLangID", 475, 0, locale::get_default_lang_id),
    stdcall("GetSystemDefaultLangID", 449, 0, locale::get_default_lang_id),
    stdcall("GetThreadLocale", 465, 0, locale::get_default_lcid),
    stdcall("SetThreadLocale", 746, 1, locale::set_thread_locale),
    stdcall("IsValidLocale", 545, 2, locale::is_valid_locale),
    stdcall("ConvertDefaultLocale", 170, 1, locale::convert_default_locale),
    stdcall("EnumSystemLocalesA", 242, 2, locale::enum_system_locales_a),
    stdcall("EnumDateFormatsA", 230, 3, locale::enum_date_formats_a),
    stdcall("EnumTimeFormatsA", 244, 3, locale::enum_time_formats_a),
    stdcall("GetDateFormatA", 350, 6, locale::get_date_format_a),
    stdcall("GetDateFormatW", 351, 6, not_implemented),
    stdcall("GetTimeFormatA", 471, 6, locale::get_time_format_a),
    stdcall("GetTimeFormatW", 472, 6, not_implemented),
    stdcall("GetNumberFormatA", 402, 6, locale::get_number_format_a),
    stdcall("GetNumberFormatW", 403, 6, not_implemented),
    stdcall("GetCurrencyFormatA", 342, 6, locale::get_currency_format_a),
    stdcall("GetCurrencyFormatW", 343, 6, not_implemented),
    stdcall("FormatMessageA", 301, 7, message::format_message_a),
    stdcall("FormatMessageW", 302, 7, not_implemented),
    stdcall("GetEnvironmentStrings", 362, 0, env::get_environment_strings),
    stdcall("GetEnvironmentStringsA", 363, 0, env::get_environment_strings),
    stdcall("GetEnvironmentStringsW", 364, 0, not_implemented),
    stdcall("FreeEnvironmentStringsA", 304, 1, env::free_environment_strings_a),
    stdcall("FreeEnvironmentStringsW", 305, 1, not_implemented),
    stdcall("ExpandEnvironmentStringsA", 250, 3, env::expand_environment_strings_a),
    stdcall("ExpandEnvironmentStringsW", 251, 3, not_implemented),
    stdcall("GetEnvironmentVariableW", 366, 3, not_implemented),
    stdcall("SetEnvironmentVariableW", 712, 2, not_implemented),
    stdcall("GetComputerNameA", 333, 2, env::get_computer_name_a),
    stdcall("GetComputerNameW", 334, 2, not_implemented),
    stdcall("SetComputerNameA", 690, 1, env::set_computer_name_a),
    stdcall("GetPrivateProfileStringA", 415, 6, profile::get_private_profile_string_a),
    stdcall("GetPrivateProfileStringW", 416, 6, not_implemented),
    stdcall("WritePrivateProfileStringA", 827, 4, profile::write_private_profile_string_a),
    stdcall("WritePrivateProfileStringW", 828, 4, not_implemented),
    stdcall("GetPrivateProfileIntA", 409, 4, profile::get_private_profile_int_a),
    stdcall("GetProfileIntA", 430, 3, profile::get_profile_int_a),
    stdcall("GetProfileStringA", 434, 5, profile::get_profile_string_a),
    stdcall("WriteProfileStringA", 834, 3, profile::write_profile_string_a),
    stdcall("GetPrivateProfileSectionA", 411, 4, profile::get_private_profile_section_a),
    stdcall("GetProfileSectionA", 432, 3, profile::get_profile_section_a),
    stdcall("GetPrivateProfileSectionNamesA", 412, 3, profile::get_private_profile_section_names_a),
    stdcall("GetPrivateProfileSectionNamesW", 413, 3, not_implemented),
    stdcall("WritePrivateProfileSectionA", 825, 3, profile::write_private_profile_section_a),
    stdcall("WriteProfileSectionA", 832, 2, profile::write_profile_section_a),
    stdcall("OutputDebugStringA", 610, 1, env::output_debug_string_a),
    stdcall("OutputDebugStringW", 611, 1, not_implemented),
    stdcall("Beep", 130, 2, env::beep),
    stdcall("GetSystemTimeAsFileTime", 456, 1, time::get_system_time_as_file_time),
    stdcall("QueryPerformanceCounter", 624, 1, env::query_performance_counter),
    stdcall("QueryPerformanceFrequency", 625, 1, env::query_performance_frequency),
    stdcall("CompareFileTime", 165, 2, time::compare_file_time),
    stdcall("SetSystemTime", 738, 1, time::set_system_time),
    stdcall("SetLocalTime", 725, 1, time::set_system_time),
    stdcall("MulDiv", 593, 3, env::mul_div),
    stdcall("GetCommandLineW", 330, 0, get_command_line_w),
    stdcall("GetProcessWorkingSetSize", 428, 3, not_implemented),
    stdcall("GetVersionExW", 478, 1, not_implemented),
    stdcall("GlobalAddAtomW", 485, 1, not_implemented),
    stdcall("CreateProcessW", 199, 10, not_implemented),
    stdcall("WinExec", 812, 2, process::win_exec),
    stdcall("LoadModule", 557, 2, process::load_module),
    stdcall("GetDiskFreeSpaceExA", 357, 4, win98::get_disk_free_space_ex),
    stdcall("IsDebuggerPresent", 539, 0, win98::is_debugger_present),
    code(
        "InterlockedCompareExchange",
        524,
        3,
        memory::INTERLOCKED_COMPARE_EXCHANGE,
        win98::interlocked_compare_exchange,
    ),
    code(
        "InterlockedExchangeAdd",
        527,
        2,
        memory::INTERLOCKED_EXCHANGE_ADD,
        win98::interlocked_exchange_add,
    ),
    stdcall("GetFileAttributesExA", 371, 3, win98::get_file_attributes_ex),
    stdcall("GetLongPathNameA", 392, 3, win98::get_long_path_name),
    stdcall("GetPrivateProfileSectionW", 414, 4, profile::get_private_profile_section_w),
    stdcall("LZStart", 866, 0, lz::lz_start),
    stdcall("LZDone", 867, 0, lz::lz_done),
    stdcall("LZInit", 868, 1, lz::lz_init),
    stdcall("LZOpenFileA", 869, 3, lz::lz_open_file_a),
    stdcall("LZOpenFileW", 870, 3, lz::lz_open_file_w),
    stdcall("LZRead", 871, 3, lz::lz_read),
    stdcall("LZSeek", 872, 3, lz::lz_seek),
    stdcall("LZCopy", 873, 2, lz::lz_copy),
    stdcall("CopyLZFile", 874, 2, lz::lz_copy),
    stdcall("LZClose", 875, 1, lz::lz_close),
    stdcall("GetExpandedNameA", 876, 2, lz::get_expanded_name_a),
    stdcall("GetExpandedNameW", 877, 2, lz::lz_open_file_w),
    stdcall(
        "GetLogicalDriveStringsA",
        389,
        2,
        disk::get_logical_drive_strings,
    ),
    stdcall("GetLogicalDriveStringsW", 390, 2, not_implemented),
    // Win16 (src/win16/thunk.rs): where 32-bit code a 16-bit function
    // went on to returns, and the trap of the 32-bit slots that call
    // 16-bit procedures.
    stdcall("Win16Return", 878, 0, crate::win16::thunk::win16_return),
    stdcall("Win16Thunk", 879, 0, crate::win16::thunk::thunk32_trap),
    // Added after the Win16 slots, so the stubs above keep their
    // addresses.
    stdcall("GetVolumeInformationA", 479, 8, disk::get_volume_information),
    stdcall("GetVolumeInformationW", 480, 8, not_implemented),
    stdcall("GlobalAddAtomA", 484, 1, atom::global_add_atom),
    stdcall("GlobalFindAtomA", 489, 1, atom::global_find_atom),
    stdcall("GlobalDeleteAtom", 488, 1, atom::global_delete_atom),
    stdcall("GlobalGetAtomNameA", 494, 3, atom::global_get_atom_name),
    // Flat thunks (src/win16/flat.rs): where a Win32 process's task in
    // the Win16 process waits for its calls, and the functions the thunk
    // compiler's code calls.
    Api {
        name: "Win16Serve",
        ordinal: 0,
        args: 0,
        conv: Conv::Loop,
        handler: flat::serve,
    },
    stdcall("ThunkConnect32", 769, 6, flat::thunk_connect32),
    stdcall("QT_Thunk", 561, 0, flat::qt_thunk),
    stdcall("FT_Prolog", 267, 0, flat::ft_prolog),
    stdcall("MapLS", 582, 1, flat::map_ls_api),
    stdcall("UnMapLS", 782, 1, flat::unmap_ls_api),
    stdcall("MapSL", 583, 1, flat::map_sl_api),
    stdcall("MapSLFix", 584, 1, flat::map_sl_api),
    stdcall("UnMapSLFixArray", 783, 2, flat::unmap_sl_fix_array),
    stdcall("SMapLS", 659, 0, flat::smap_ls),
    stdcall("SUnMapLS", 669, 0, flat::sunmap_ls),
    stdcall("SMapLS_IP_EBP_8", 668, 0, flat::smap_ls_ebp_8),
    stdcall("SUnMapLS_IP_EBP_8", 678, 0, flat::sunmap_ls_ebp_8),
    stdcall("SMapLS_IP_EBP_12", 660, 0, flat::smap_ls_ebp_12),
    stdcall("SUnMapLS_IP_EBP_12", 670, 0, flat::sunmap_ls_ebp_12),
    stdcall("SMapLS_IP_EBP_16", 661, 0, flat::smap_ls_ebp_16),
    stdcall("SUnMapLS_IP_EBP_16", 671, 0, flat::sunmap_ls_ebp_16),
    stdcall("SMapLS_IP_EBP_20", 662, 0, flat::smap_ls_ebp_20),
    stdcall("SUnMapLS_IP_EBP_20", 672, 0, flat::sunmap_ls_ebp_20),
    stdcall("SMapLS_IP_EBP_24", 663, 0, flat::smap_ls_ebp_24),
    stdcall("SUnMapLS_IP_EBP_24", 673, 0, flat::sunmap_ls_ebp_24),
    stdcall("SMapLS_IP_EBP_28", 664, 0, flat::smap_ls_ebp_28),
    stdcall("SUnMapLS_IP_EBP_28", 674, 0, flat::sunmap_ls_ebp_28),
    stdcall("SMapLS_IP_EBP_32", 665, 0, flat::smap_ls_ebp_32),
    stdcall("SUnMapLS_IP_EBP_32", 675, 0, flat::sunmap_ls_ebp_32),
    stdcall("SMapLS_IP_EBP_36", 666, 0, flat::smap_ls_ebp_36),
    stdcall("SUnMapLS_IP_EBP_36", 676, 0, flat::sunmap_ls_ebp_36),
    stdcall("SMapLS_IP_EBP_40", 667, 0, flat::smap_ls_ebp_40),
    stdcall("SUnMapLS_IP_EBP_40", 677, 0, flat::sunmap_ls_ebp_40),
    // Windows 98's functions it exports by ordinal only, under those
    // ordinals: VxDCall0 to VxDCall8 (vxd.rs), and the Win16 loader's
    // LoadLibrary16, FreeLibrary16 and GetProcAddress16.
    stdcall("VxDCall0", 1, 1, vxd::vxd_call),
    stdcall("VxDCall1", 2, 2, vxd::vxd_call),
    stdcall("VxDCall2", 3, 3, vxd::vxd_call),
    stdcall("VxDCall3", 4, 4, vxd::vxd_call),
    stdcall("VxDCall4", 5, 5, vxd::vxd_call),
    stdcall("VxDCall5", 6, 6, vxd::vxd_call),
    stdcall("VxDCall6", 7, 7, vxd::vxd_call),
    stdcall("VxDCall7", 8, 8, vxd::vxd_call),
    stdcall("VxDCall8", 9, 9, vxd::vxd_call),
    stdcall("LoadLibrary16", 35, 1, flat::load_library16),
    stdcall("FreeLibrary16", 36, 1, flat::free_library16),
    stdcall("GetProcAddress16", 37, 2, flat::get_proc_address16),
    stdcall("SetProcessShutdownParameters", 734, 2, not_implemented),
    // A debugger's loop. No process here debugs another, so these fail,
    // but SafeDisc 2 resolves both through its own export walk and stops
    // with "Fatal error, code 12" where either is missing.
    stdcall("WaitForDebugEvent", 804, 2, not_implemented),
    stdcall("ContinueDebugEvent", 169, 3, not_implemented),
    // The handlers of the frames the exception dispatcher and RtlUnwind
    // put on the chain around each handler they call (seh.rs).
    Api {
        name: "NestedExceptionHandler",
        ordinal: 0,
        args: 4,
        conv: Conv::Cdecl,
        handler: super::seh::nested_exception_handler,
    },
    Api {
        name: "NestedUnwindHandler",
        ordinal: 0,
        args: 4,
        conv: Conv::Cdecl,
        handler: super::seh::nested_unwind_handler,
    },
    // The flat thunks' FT_Thunk and FT_ExitN (src/win16/flat.rs), and the
    // handler of the exception handler frame FT_Prolog makes.
    stdcall("FT_Thunk", 268, 0, flat::ft_thunk),
    stdcall("FT_Exit0", 252, 0, flat::ft_exit0),
    stdcall("FT_Exit4", 260, 0, flat::ft_exit4),
    stdcall("FT_Exit8", 266, 0, flat::ft_exit8),
    stdcall("FT_Exit12", 253, 0, flat::ft_exit12),
    stdcall("FT_Exit16", 254, 0, flat::ft_exit16),
    stdcall("FT_Exit20", 255, 0, flat::ft_exit20),
    stdcall("FT_Exit24", 256, 0, flat::ft_exit24),
    stdcall("FT_Exit28", 257, 0, flat::ft_exit28),
    stdcall("FT_Exit32", 258, 0, flat::ft_exit32),
    stdcall("FT_Exit36", 259, 0, flat::ft_exit36),
    stdcall("FT_Exit40", 261, 0, flat::ft_exit40),
    stdcall("FT_Exit44", 262, 0, flat::ft_exit44),
    stdcall("FT_Exit48", 263, 0, flat::ft_exit48),
    stdcall("FT_Exit52", 264, 0, flat::ft_exit52),
    stdcall("FT_Exit56", 265, 0, flat::ft_exit56),
    Api {
        name: "FlatThunkHandler",
        ordinal: 0,
        args: 4,
        conv: Conv::Cdecl,
        handler: flat::ft_handler,
    },
    // Windows 98 SE's is one of its stubs that fail with
    // ERROR_CALL_NOT_IMPLEMENTED and return 0, leaving the structure as
    // it was. SafeDisc 1's loader (Omikron's RUNTIME.EXE) resolves it
    // with the process functions it uses and exits with -1 where
    // GetProcAddress finds it missing.
    stdcall("GetStartupInfoW", 442, 1, not_implemented),
    // Another of Windows 98 SE's stubs: it fails with
    // ERROR_CALL_NOT_IMPLEMENTED and returns FALSE, and the SYSTEMTIME
    // it was to fill stays as it was. Myth II 1.8.3 imports it and
    // calls it for the date of each saved game it lists.
    stdcall("SystemTimeToTzSpecificLocalTime", 764, 3, not_implemented),
    stdcall("FindFirstChangeNotificationA", 282, 3, change::find_first),
    stdcall("FindNextChangeNotification", 288, 1, change::find_next),
    stdcall("FindCloseChangeNotification", 281, 1, change::find_close),
    // Test Drive 4's 1.2 patch (RTPatch's PATCHW32.DLL) asks the first,
    // switches to OEM names while it works and back after, and ends with
    // exit code FFh without them.
    stdcall("AreFileApisANSI", 126, 0, are_file_apis_ansi),
    stdcall("SetFileApisToOEM", 716, 0, set_file_apis_to_oem),
    stdcall("SetFileApisToANSI", 715, 0, set_file_apis_to_ansi),
    stdcall("SetupComm", 754, 3, comm::setup_comm),
    stdcall("PurgeComm", 619, 2, comm::purge_comm),
    stdcall("GetCommState", 327, 2, comm::get_comm_state),
    stdcall("SetCommState", 688, 2, comm::set_comm_state),
    stdcall("ClearCommError", 159, 3, comm::clear_comm_error),
    stdcall("SetCommMask", 687, 2, comm::set_comm_mask),
    stdcall("GetCommMask", 324, 2, comm::get_comm_mask),
    stdcall("GetCommModemStatus", 325, 2, comm::get_comm_modem_status),
    stdcall("EscapeCommFunction", 247, 2, comm::escape_comm_function),
    stdcall("SetCommBreak", 685, 1, comm::set_comm_break),
    stdcall("ClearCommBreak", 158, 1, comm::clear_comm_break),
    stdcall("TransmitCommChar", 778, 2, comm::transmit_comm_char),
    stdcall("GetCommTimeouts", 328, 2, comm::get_comm_timeouts),
    stdcall("SetCommTimeouts", 689, 2, comm::set_comm_timeouts),
    // Windows 9x has no MoveFileEx: both are stubs that fail with
    // ERROR_CALL_NOT_IMPLEMENTED, and programs move a file in use at the
    // next start through WININIT.INI instead. InstallShield 6's engine
    // calls MoveFileExA(NULL, NULL, 4) and edits WININIT.INI when
    // GetLastError is then 120.
    stdcall("MoveFileExA", 590, 3, not_implemented),
    stdcall("MoveFileExW", 591, 3, not_implemented),
    // What the critical sections' code traps to (sync.rs): make and free
    // a section's object, wait for a section another thread is in, and
    // hand one that was left to a thread waiting for it.
    stdcall("CriticalSectionCreate", 0, 1, sync::critical_section_create),
    stdcall("CriticalSectionDelete", 0, 1, sync::critical_section_delete),
    stdcall("CriticalSectionWait", 0, 1, sync::critical_section_wait),
    stdcall("CriticalSectionWake", 0, 1, sync::critical_section_wake),
    stdcall(
        "CreateToolhelp32Snapshot",
        206,
        2,
        toolhelp::create_toolhelp32_snapshot,
    ),
    stdcall("Heap32ListFirst", 506, 2, toolhelp::heap32_list_first),
    stdcall("Heap32ListNext", 507, 2, toolhelp::heap32_list_next),
    stdcall("Heap32First", 505, 3, toolhelp::heap32_first),
    stdcall("Heap32Next", 508, 1, toolhelp::heap32_next),
    stdcall("Process32First", 617, 2, toolhelp::process32_first),
    stdcall("Process32Next", 618, 2, toolhelp::process32_next),
    stdcall("Thread32First", 767, 2, toolhelp::thread32_first),
    stdcall("Thread32Next", 768, 2, toolhelp::thread32_next),
    stdcall("Module32First", 587, 2, toolhelp::module32_first),
    stdcall("Module32Next", 588, 2, toolhelp::module32_next),
    stdcall(
        "Toolhelp32ReadProcessMemory",
        776,
        5,
        toolhelp::toolhelp32_read_process_memory,
    ),
    stdcall("DebugBreak", 210, 0, debug_break),
    // Win32s's Universal Thunks (src/win16/universal.rs), and where their
    // thunks' code goes.
    stdcall("UTRegister", 780, 7, crate::win16::universal::ut_register),
    stdcall("UTUnRegister", 781, 1, crate::win16::universal::ut_unregister),
    stdcall("UTGlue32", 0, 4, crate::win16::universal::ut_glue32),
    // The resource functions' W versions, which Windows 95 and 98
    // implement, and EnumResourceLanguagesA.
    stdcall("FindResourceW", 294, 3, module::find_resource_w),
    stdcall("FindResourceExW", 293, 4, module::find_resource_ex_w),
    stdcall("EnumResourceTypesW", 239, 3, module::enum_resource_types_w),
    stdcall("EnumResourceNamesW", 237, 4, module::enum_resource_names_w),
    stdcall(
        "EnumResourceLanguagesA",
        234,
        5,
        module::enum_resource_languages,
    ),
    stdcall(
        "EnumResourceLanguagesW",
        235,
        5,
        module::enum_resource_languages_w,
    ),
    // VxD handles: VWIN32's DOS calls (Prince of Persia 3D).
    stdcall("DeviceIoControl", 218, 8, device::device_io_control),
    // Where the 32-bit target of a 16-bit to 32-bit flat thunk returns
    // to (src/win16/flat.rs).
    stdcall("Win16Back", 0, 0, crate::win16::flat::win16_back),
    // What the thunk compiler's 32-bit code calls around a 16-bit to
    // 32-bit thunk's target, which GeoSafari Animals' XOBGLU32.DLL
    // imports.
    stdcall("K32Thk1632Prolog", 547, 0, crate::win16::flat::k32_thk1632),
    stdcall("K32Thk1632Epilog", 546, 0, crate::win16::flat::k32_thk1632),
    // Installers' check for a disk in a drive (Diablo's).
    stdcall("SetVolumeLabelA", 751, 2, disk::set_volume_label),
    stdcall("SetVolumeLabelW", 752, 2, not_implemented),
    // The local atom table, which QuickTime 2.1's QTOLE32.DLL uses.
    stdcall("AddAtomA", 50, 1, atom::add_atom),
    stdcall("FindAtomA", 278, 1, atom::find_atom),
    stdcall("DeleteAtom", 213, 1, atom::delete_atom),
    stdcall("GetAtomNameA", 313, 3, atom::get_atom_name),
    stdcall("GetLargestConsoleWindowSize", 384, 1, console::get_largest_console_window_size),
    // Windows 9x's stubs: they fail with ERROR_CALL_NOT_IMPLEMENTED and
    // leave the flags as they were, for any handle, as a probe showed on
    // Windows 95. Devastation's copy protection asks the first as it
    // unloads.
    stdcall("GetHandleInformation", 381, 2, not_implemented),
    stdcall("SetHandleInformation", 723, 3, not_implemented),
    // A Unicode stub of Windows 98, made as its GetFileAttributesW is
    // (which returns -1): it sets ERROR_CALL_NOT_IMPLEMENTED and returns
    // FALSE. Windows 95 has no GetFileAttributesEx at all
    // (`version::ONLY_98`).
    stdcall("GetFileAttributesExW", 372, 3, not_implemented),
    // The Sims 2's: its MSVC 7.1 runtime asks IsProcessorFeaturePresent
    // at start-up. Windows 98 SE has it as a stub that fails for every
    // feature and processor (fixtures/probe-kernel32-win98); Windows 95
    // has neither it nor SetThreadExecutionState (`version::ONLY_98`).
    stdcall("IsProcessorFeaturePresent", 541, 1, not_implemented),
    stdcall("SetThreadExecutionState", 744, 1, threads::set_thread_execution_state),
    stdcall("QueueUserAPC", 626, 3, threads::queue_user_apc),
    stdcall("PeekNamedPipe", 614, 6, file::peek_named_pipe),
    // The rest of Windows 9x's functions that it exports as its shared
    // stub, which fails the call (`shared`). GetProcAddress finds them,
    // and a program that imports one loads; F/A-18's imports name one
    // of them CloseProfileUserMapping, and Soldier of Fortune calls
    // SetProcessWorkingSetSize until it fails.
    shared("AddAtomW", 118, 0x01),
    shared("BackupRead", 127, 0x07),
    shared("BackupSeek", 128, 0x06),
    shared("BackupWrite", 129, 0x07),
    shared("BeginUpdateResourceA", 131, 0x02),
    shared("BeginUpdateResourceW", 132, 0x02),
    shared("BuildCommDCBAndTimeoutsW", 135, 0x03),
    shared("BuildCommDCBW", 136, 0x02),
    shared("CallNamedPipeW", 138, 0x07),
    shared("CloseProfileUserMapping", 161, 0x00),
    shared("CommConfigDialogW", 164, 0x03),
    shared("ConnectNamedPipe", 168, 0x02),
    shared("CopyFileExA", 174, 0x06),
    shared("CopyFileExW", 175, 0x06),
    shared("CreateDirectoryExW", 180, 0x03),
    shared("CreateIoCompletionPort", 189, 0x04),
    shared("CreateMailslotW", 192, 0x04),
    stdcall("CreateNamedPipeA", 195, 8, create_named_pipe),
    stdcall("CreateNamedPipeW", 196, 8, create_named_pipe),
    shared("CreateTapePartition", 204, 0x14),
    shared("CreateWaitableTimerW", 208, 0x06),
    shared("DefineDosDeviceW", 212, 0x03),
    shared("DisconnectNamedPipe", 220, 0x01),
    shared("EndUpdateResourceA", 223, 0x02),
    shared("EndUpdateResourceW", 224, 0x02),
    shared("EnumCalendarInfoExW", 228, 0x04),
    shared("EnumCalendarInfoW", 229, 0x04),
    shared("EnumDateFormatsExW", 232, 0x03),
    shared("EnumDateFormatsW", 233, 0x03),
    shared("EnumSystemCodePagesW", 241, 0x02),
    shared("EnumSystemLocalesW", 243, 0x02),
    shared("EnumTimeFormatsW", 245, 0x03),
    shared("EraseTape", 246, 0x13),
    shared("FatalAppExitW", 270, 0x02),
    shared("FillConsoleOutputCharacterW", 277, 0x05),
    shared("FindAtomW", 279, 0x01),
    shared("FindFirstChangeNotificationW", 283, 0x03),
    shared("FindFirstFileExA", 285, 0xF6),
    shared("FindFirstFileExW", 286, 0xF6),
    shared("FoldStringA", 299, 0x05),
    shared("FoldStringW", 300, 0x05),
    shared("GetAtomNameW", 314, 0x03),
    shared("GetBinaryType", 315, 0x02),
    shared("GetBinaryTypeA", 316, 0x02),
    shared("GetBinaryTypeW", 317, 0x02),
    shared("GetCPInfoExW", 320, 0x03),
    shared("GetCalendarInfoW", 322, 0x06),
    shared("GetCompressedFileSizeA", 331, 0xF2),
    shared("GetCompressedFileSizeW", 332, 0xF2),
    shared("GetConsoleTitleW", 341, 0x02),
    shared("GetDefaultCommConfigW", 354, 0x03),
    shared("GetDiskFreeSpaceExW", 358, 0x04),
    shared("GetLongPathNameW", 393, 0x03),
    shared("GetNamedPipeHandleStateW", 400, 0x07),
    shared("GetPrivateProfileIntW", 410, 0x04),
    shared("GetPrivateProfileStructW", 418, 0x05),
    shared("GetProcessPriorityBoost", 424, 0x02),
    shared("GetProcessShutdownParameters", 425, 0x02),
    shared("GetProfileIntW", 431, 0x03),
    shared("GetProfileSectionW", 433, 0x03),
    shared("GetProfileStringW", 435, 0x05),
    shared("GetSystemTimeAdjustment", 455, 0x03),
    shared("GetTapeParameters", 457, 0x14),
    shared("GetTapePosition", 458, 0x15),
    shared("GetTapeStatus", 459, 0x11),
    shared("GetThreadPriorityBoost", 467, 0x02),
    shared("GlobalFindAtomW", 490, 0x01),
    shared("GlobalGetAtomNameW", 495, 0x03),
    shared("HeapSetFlags", 516, 0xF2),
    shared("OpenProfileUserMapping", 604, 0x00),
    shared("OpenWaitableTimerW", 609, 0x03),
    shared("PeekConsoleInputW", 613, 0x04),
    shared("PostQueuedCompletionStatus", 615, 0x04),
    shared("PrepareTape", 616, 0x13),
    shared("QueryDosDeviceW", 621, 0x03),
    shared("QueryNumberOfEventLogRecords", 622, 0x02),
    shared("QueryOldestEventLogRecord", 623, 0x02),
    shared("ReadConsoleInputW", 630, 0x04),
    shared("ReadConsoleOutputCharacterW", 634, 0x05),
    shared("ReadConsoleOutputW", 635, 0x05),
    shared("ReadConsoleW", 636, 0x05),
    shared("ReadDirectoryChangesW", 637, 0x08),
    shared("ReadFileScatter", 640, 0x05),
    shared("ScrollConsoleScreenBufferW", 680, 0x05),
    shared("SetCalendarInfoW", 684, 0x04),
    shared("SetComputerNameW", 691, 0x01),
    shared("SetConsoleCP", 693, 0x01),
    shared("SetConsoleOutputCP", 698, 0x01),
    shared("SetConsoleTitleW", 702, 0x01),
    shared("SetCriticalSectionSpinCount", 704, 0x02),
    shared("SetDefaultCommConfigW", 709, 0x03),
    shared("SetLocaleInfoW", 727, 0x03),
    shared("SetProcessAffinityMask", 732, 0x02),
    shared("SetProcessPriorityBoost", 733, 0x02),
    shared("SetProcessWorkingSetSize", 735, 0x03),
    shared("SetSystemTimeAdjustment", 739, 0x02),
    shared("SetTapeParameters", 740, 0x13),
    shared("SetTapePosition", 741, 0x16),
    shared("SetThreadIdealProcessor", 745, 0x02),
    shared("SetThreadPriorityBoost", 748, 0x02),
    shared("SignalObjectAndWait", 755, 0x14),
    shared("SwitchToThread", 762, 0x00),
    shared("UpdateResourceA", 789, 0x06),
    shared("UpdateResourceW", 790, 0x06),
    shared("VerLanguageNameW", 792, 0x03),
    shared("VirtualAllocEx", 794, 0x05),
    shared("VirtualFreeEx", 796, 0x04),
    shared("WaitNamedPipeW", 810, 0x02),
    shared("WriteConsoleInputW", 815, 0x04),
    shared("WriteConsoleOutputCharacterW", 819, 0x05),
    shared("WriteConsoleOutputW", 820, 0x05),
    shared("WriteConsoleW", 821, 0x05),
    shared("WriteFileGather", 824, 0x05),
    shared("WritePrivateProfileSectionW", 826, 0x03),
    shared("WritePrivateProfileStructW", 830, 0x05),
    shared("WriteProfileSectionW", 833, 0x02),
    shared("WriteProfileStringW", 835, 0x03),
    shared("WriteTapemark", 836, 0x14),
    // Names that Windows 9x's KERNEL32 gives the code of the functions
    // above too.
    stdcall("lstrcat", 848, 2, text::lstrcat_a),
    stdcall("lstrcmp", 851, 2, text::lstrcmp_a),
    stdcall("lstrcmpi", 854, 2, text::lstrcmpi_a),
    stdcall("lstrcpy", 857, 2, text::lstrcpy_a),
    stdcall("lstrcpyn", 860, 3, text::lstrcpyn_a),
    stdcall("lstrlen", 863, 1, text::lstrlen_a),
    stdcall("TlsAllocInternal", 771, 0, memory::tls_alloc),
    stdcall("TlsFreeInternal", 773, 1, memory::tls_free),
    // Windows 98's ThunkInitLS, which it exports by ordinal only
    // (flat.rs).
    stdcall("ThunkInitLS", 43, 5, flat::thunk_init_ls),
    stdcall("CreatePipe", 197, 4, pipe::create),
    stdcall("GetConsoleTitleA", 340, 2, console::get_console_title),
    stdcall("EnumCalendarInfoA", 226, 4, locale::enum_calendar_info_a),
    stdcall("ConvertThreadToFiber", 171, 1, fibers::convert),
    stdcall("CreateFiber", 184, 3, fibers::create),
    stdcall("DeleteFiber", 215, 1, fibers::delete),
    stdcall("SwitchToFiber", 761, 1, fibers::switch),
    // A terminal frame passes control to the existing unhandled path.
    Api {
        name: "FiberEndHandler",
        ordinal: 0,
        args: 4,
        conv: Conv::Cdecl,
        handler: |_, _| Some(1), // ExceptionContinueSearch
    },
    stdcall("CreateDirectoryExA", 179, 3, path::create_directory_ex),
    stdcall("GetPrivateProfileStructA", 417, 5, profile::get_private_profile_struct_a),
    stdcall("WritePrivateProfileStructA", 829, 5, profile::write_private_profile_struct_a),
    stdcall("GetCommProperties", 326, 2, comm::get_comm_properties),
    stdcall("WaitCommEvent", 803, 3, comm::wait_comm_event),
    stdcall("GetCommConfig", 323, 3, comm::get_comm_config),
    stdcall("SetCommConfig", 686, 3, comm::set_comm_config),
    stdcall("BuildCommDCBA", 133, 2, comm_config::build_comm_dcb),
    stdcall(
        "BuildCommDCBAndTimeoutsA",
        134,
        3,
        comm_config::build_comm_dcb_and_timeouts,
    ),
    stdcall(
        "GetDefaultCommConfigA",
        353,
        3,
        comm_config::get_default_comm_config,
    ),
    stdcall(
        "SetDefaultCommConfigA",
        708,
        3,
        comm_config::set_default_comm_config,
    ),
    stdcall(
        "CommConfigDialogA",
        163,
        3,
        super::comdlg32::comm_config_dialog,
    ),
];

/// DebugBreak: Windows 98's is an INT 3, whose breakpoint exception goes
/// to the program's handlers without a debugger, and ends the program if
/// none handles it. A handler that goes on goes on after the call. The
/// record has the one parameter the processor's breakpoint gives. KISS
/// Psycho Circus imports it, and CopyLok's loader refuses to start a game
/// whose imports aren't all there.
///
/// It is a trap, not INT 3 and RET as code: older tables lack it, and
/// `stub_tables::mend` can only give them a trap. So the exception is at
/// the caller's return address rather than at an INT 3 in KERNEL32.
fn debug_break(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    const EXCEPTION_BREAKPOINT: u32 = 0x8000_0003;
    super::seh::raise_from_call(cpu, 0, EXCEPTION_BREAKPOINT, 0, &[0])
}

/// The places in `APIS` of the system's own stubs.
const CALL_RETURN: usize = 43;
const IDLE: usize = 44;
const THREAD_START: usize = 45;
const THREAD_RETURN: usize = 46;

/// Where calls into the program return to (call.rs).
pub fn call_return_address() -> u32 {
    super::stub_tables::fixed_address(0, CALL_RETURN)
}

/// Whether the running process's environment has the variable `name`.
pub fn has_environment_variable(cpu: &mut Cpu, name: &str) -> bool {
    variable(super::process(cpu), name).is_some()
}

/// The process `pid` ends, and its views of files with it.
pub(super) fn process_ending(cpu: &mut Cpu, pid: u32) {
    mapping::process_ending(cpu, pid);
}

/// Whether a program has a file mapping, apart from the system's own page.
pub fn programs_have_mappings(cpu: &Cpu) -> bool {
    mapping::programs_have(&cpu.bus.win32.sections)
}

/// Let go of the file mappings no handle or view holds any more, when a
/// mapping's object went, a view was unmapped or a process ended since
/// the last sweep. Whether that changed anything.
pub fn sweep_mappings(cpu: &mut Cpu) -> bool {
    if !mapping::due(cpu) {
        return false;
    }
    cpu.bus.win32.call_counts.mapping_sweeps += 1;
    mapping::sweep(cpu)
}

/// Committed pages for a built-in DLL's own use, readable and writable
/// (a DIB section's bits): their address, or None when there is no room.
pub fn alloc_pages(cpu: &mut Cpu, size: u32) -> Option<u32> {
    let at = virtual_memory::virtual_alloc(cpu, &[0, size, 0x3000, 4])?;
    (at != 0).then_some(at)
}

/// Free the pages `alloc_pages` gave.
pub fn free_pages(cpu: &mut Cpu, at: u32) {
    virtual_memory::virtual_free(cpu, &[at, 0, 0x8000]);
}

/// The built-in CRT starts its procedure directly, without the
/// Windows 98 SE CreateThread wrapper.
pub(super) fn create_crt_thread(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let handle = threads::make_thread(cpu, args, false)?;
    (!cpu.bus.guest_faulted()).then_some(handle)
}

/// A thread for a built-in DLL's own work, with no guest startup
/// wrapper and its handle closed. Its id, or None if there is no room.
pub fn create_system_thread(cpu: &mut Cpu, start: u32) -> Option<u32> {
    let handle = threads::make_thread(cpu, &[0, 0, start, 0, 0, 0], false)?;
    if handle == 0 {
        return None;
    }
    let id = threads::thread_of(cpu, handle).map(|(p, t)| cpu.bus.win32.processes[p].threads[t].id);
    super::object::close(cpu, handle);
    id
}

/// A file for a built-in DLL (WINMM's multimedia files), opened as
/// CreateFileA opens it with `access`, `share` and `disposition`: its
/// handle, or the error.
pub fn open_handle(
    cpu: &mut Cpu,
    name: &str,
    access: u32,
    share: u32,
    disposition: u32,
) -> Result<u32, u32> {
    let (sft, _) = file::open_file(cpu, name, access, share, disposition)?;
    Ok(file::new_file(cpu, sft, access, share))
}

/// The DOS file that the file `handle` is open as.
pub fn sft_of(cpu: &mut Cpu, handle: u32) -> Option<u16> {
    file::open_of(cpu, handle).map(|open| open.sft)
}

/// Up to `n` bytes of the file `handle` from its pointer, or the error.
pub fn read_file(cpu: &mut Cpu, handle: u32, n: u32) -> Result<Vec<u8>, u32> {
    let open = file::open_of(cpu, handle).ok_or(ERROR_INVALID_HANDLE)?;
    if open.access & file::GENERIC_READ == 0 {
        return Err(ERROR_ACCESS_DENIED);
    }
    if file::io_locked(cpu, open, n, false) {
        return Err(crate::disk::LOCK_VIOLATION as u32);
    }
    crate::interrupts::int21::read_open_file(cpu, open.sft, n as usize).map_err(|e| e as u32)
}

/// Write `data` to the file `handle` at its pointer: the count written,
/// or the error. DOS counts a write in 16 bits, so the bytes go to it
/// `file::CHUNK` at a time, as WriteFile's do, and a short write ends
/// the loop. No bytes set the file's end at its pointer, as in DOS.
pub fn write_file(cpu: &mut Cpu, handle: u32, data: &[u8]) -> Result<u32, u32> {
    let open = file::open_of(cpu, handle).ok_or(ERROR_INVALID_HANDLE)?;
    if open.access & file::GENERIC_WRITE == 0 {
        return Err(ERROR_ACCESS_DENIED);
    }
    if !data.is_empty() && file::io_locked(cpu, open, data.len() as u32, true) {
        return Err(crate::disk::LOCK_VIOLATION as u32);
    }
    let (dos, sft) = (open.dos, open.sft);
    let write = |cpu: &mut Cpu, bytes: &[u8]| {
        super::dos(cpu, |cpu| crate::interrupts::int21::write_open_file(cpu, dos, sft, bytes))
            .map(u32::from)
            .map_err(u32::from)
    };
    if data.is_empty() {
        return write(cpu, data);
    }
    let mut count = 0;
    for chunk in data.chunks(file::CHUNK as usize) {
        let done = write(cpu, chunk)?;
        count += done;
        if (done as usize) < chunk.len() {
            break;
        }
    }
    Ok(count)
}

/// Move the pointer of the file `handle` by `offset` from the start (0),
/// the pointer (1) or the end (2): where it is then, or the error.
pub fn seek_file(cpu: &mut Cpu, handle: u32, offset: i64, method: u32) -> Result<u32, u32> {
    let open = file::open_of(cpu, handle).ok_or(ERROR_INVALID_HANDLE)?;
    let disk = &mut cpu.bus.disk;
    let base = match method {
        0 => 0,
        1 => disk.position(open.sft).unwrap_or(0) as i64,
        2 => disk.file_size(open.sft).unwrap_or(0) as i64,
        _ => return Err(ERROR_INVALID_PARAMETER),
    };
    let to = base
        .checked_add(offset)
        .filter(|&to| to >= 0)
        .ok_or(ERROR_INVALID_PARAMETER)?;
    disk.seek_file(open.sft, to, 0)
        .map(|at| at as u32)
        .map_err(|e| e as u32)
}

/// A Win32 path as DOS takes it (path.rs).
pub fn dos_path(name: &str) -> String {
    path::dos_path(name)
}

/// The full path of the file `name` where SearchPathA looks for it: in
/// the directory it names if it starts with a drive, a backslash, ".\"
/// or "..\", or else in each of those SearchPathA looks in.
pub fn search_file(cpu: &mut Cpu, name: &str) -> Option<String> {
    path::search(cpu, None, name)
}

/// `search_file` for `name` with `extension` added if its file name has
/// none, as SearchPathA(NULL, name, extension, ...) looks for it.
pub fn search_file_with_extension(cpu: &mut Cpu, name: &str, extension: &str) -> Option<String> {
    let mut name = name.to_string();
    path::add_extension(&mut name, extension);
    path::search(cpu, None, &name)
}

/// The program the command line `line` names first, as CreateProcessA
/// finds it with no application name (process.rs).
pub fn program_in_line<'a>(cpu: &mut Cpu, line: &'a str) -> Option<ProgramInLine<'a>> {
    process::program_in_line(cpu, line)
}

/// A file read whole: its bytes, its DOS time and date, and its
/// attributes.
pub type FileData = (Vec<u8>, (u16, u16), u16);

/// The file at the Win32 path `name`, read whole, or the error.
pub fn read_path(cpu: &mut Cpu, name: &str) -> Result<FileData, u32> {
    let full = path::dos_path(&path::full_path(cpu, name));
    path::read_whole(cpu, &full)
}

/// Called with an offset and a length, reads that many bytes of a file
/// from the offset: None when the file ends first or the read fails.
pub type ReadAt<'a> = dyn FnMut(usize, usize) -> Option<Vec<u8>> + 'a;

/// Run `parts` on the file at the Win32 path `name` with a function
/// that reads parts of it, for a caller that needs only some of a large
/// file; or the error of opening it, or of a seek or read that failed,
/// as `read_path` gives it.
pub fn read_path_parts<R>(
    cpu: &mut Cpu,
    name: &str,
    parts: impl FnOnce(&mut ReadAt) -> R,
) -> Result<R, u32> {
    let full = path::dos_path(&path::full_path(cpu, name));
    path::read_parts(cpu, &full, parts)
}

/// Whether a handle CreateFileA opened has the file at the Win32 path
/// `name` open.
pub fn path_in_use(cpu: &mut Cpu, name: &str) -> bool {
    let full = path::dos_path(&path::full_path(cpu, name));
    path::open_sharing(cpu, &full).is_some()
}

/// The current location of a file that VerFindFile is installing.
pub(super) fn find_version_file(
    cpu: &mut Cpu,
    name: &str,
    app: &str,
    shared: bool,
) -> Option<String> {
    path::find_version_file(cpu, name, app, shared)
}

/// The DOS path of the running program, as GetModuleFileNameA(NULL)
/// gives it.
pub fn program_path(cpu: &mut Cpu) -> Option<String> {
    let process = super::process(cpu);
    let base = process.image_base;
    process
        .modules
        .iter()
        .find(|m| m.base == base)
        .map(|m| m.path.clone())
}

/// The address of KERNEL32's function `name`, for a task to call: in the
/// running process's image of KERNEL32, which a state from an older table
/// has in that table's order (stub_tables.rs).
pub fn address_of(cpu: &Cpu, name: &str) -> u32 {
    let index = APIS
        .iter()
        .position(|a| a.name == name)
        .unwrap_or_else(|| panic!("KERNEL32 has no {}", name));
    super::stub_tables::address(cpu, 0, index)
}

/// Where 32-bit code that 16-bit code called returns to (Win16Return).
pub fn win16_return_address(cpu: &Cpu) -> u32 {
    address_of(cpu, "Win16Return")
}

/// The trap id of the 32-bit slots that call 16-bit procedures
/// (Win16Thunk).
pub fn win16_thunk_id() -> u32 {
    let index = APIS
        .iter()
        .position(|a| a.name == "Win16Thunk")
        .expect("KERNEL32 has Win16Thunk");
    let dll = super::stubs::DLLS
        .iter()
        .position(|d| d.name == DLL.name)
        .expect("KERNEL32 is a built-in DLL");
    super::stubs::id(dll, index)
}

/// Path operations for other DLLs (SHELL32's file operations), on Win32
/// paths, each as the KERNEL32 function it names does it, with that
/// function's error.
pub mod files {
    use super::path;
    pub(crate) use super::path::note_move;
    use crate::cpu::Cpu;
    use crate::file_trouble::{self, Asked};
    pub use crate::win32::object::FindEntry;

    /// OpenFile(name, ofstruct, style), for tests elsewhere.
    #[cfg(test)]
    pub fn open_file(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
        super::file::open_file_16(cpu, args)
    }

    /// The full path of `name` as DOS takes it.
    pub fn full_path(cpu: &Cpu, name: &str) -> String {
        path::dos_path(&path::full_path(cpu, name))
    }

    /// `full_path` for a call that takes a path, or the error of a
    /// character that none has, as `path::path_arg` gives it to the
    /// program's own calls.
    fn path_of(cpu: &Cpu, name: &str) -> Result<String, u32> {
        if name.is_empty() || path::has_bad_characters(cpu, name) {
            return Err(path::ERROR_BAD_PATHNAME);
        }
        Ok(full_path(cpu, name))
    }

    /// CreateDirectoryA.
    pub fn create_directory(cpu: &mut Cpu, name: &str) -> Result<(), u32> {
        let path = path::dos_path(name);
        let done = path::make_directory(cpu, &path);
        file_trouble::note(cpu, Asked::MakeFolder, &path, done)
    }

    /// CreateDirectoryA of the name at `name` in the program's memory,
    /// with the last error set if it fails: None if a page isn't there.
    pub fn create_directory_at(cpu: &mut Cpu, name: u32) -> Option<bool> {
        path::create_directory(cpu, &[name, 0]).map(|done| done != 0)
    }

    /// RemoveDirectoryA.
    pub fn remove_directory(cpu: &mut Cpu, name: &str) -> Result<(), u32> {
        let path = path::dos_path(name);
        let done = path::unmake_directory(cpu, &path);
        file_trouble::note(cpu, Asked::RemoveFolder, &path, done)
    }

    /// DeleteFileA.
    pub fn delete_file(cpu: &mut Cpu, name: &str) -> Result<(), u32> {
        let full = path_of(cpu, name)?;
        let done = path::delete(cpu, &full);
        file_trouble::note(cpu, Asked::Delete, &full, done)
    }

    /// CopyFileA.
    pub fn copy_file(cpu: &mut Cpu, from: &str, to: &str, fail: bool) -> Result<(), u32> {
        let (from, to) = (path_of(cpu, from)?, path_of(cpu, to)?);
        let done = path::copy_path(cpu, &from, &to, fail);
        path::note_copy(cpu, &from, &to, done);
        done
    }

    /// MoveFileA.
    pub fn move_file(cpu: &mut Cpu, from: &str, to: &str) -> Result<(), u32> {
        let from = path_of(cpu, from)?;
        let to = match path_of(cpu, to) {
            Ok(to) => to,
            // A name that isn't there comes before a bad new one.
            Err(code) => return Err(path::missing(cpu, &from).unwrap_or(code)),
        };
        let done = path::move_path(cpu, &from, &to);
        path::note_move(cpu, &from, &to, done);
        done
    }

    /// GetFileAttributesA.
    pub fn attributes(cpu: &mut Cpu, name: &str) -> Result<u32, u32> {
        let full = path_of(cpu, name)?;
        path::attributes(cpu, &full)
    }

    /// SetFileAttributesA with DOS's attributes.
    pub fn set_attributes(cpu: &mut Cpu, name: &str, attr: u32) -> Result<(), u32> {
        let full = path_of(cpu, name)?;
        path::set_attributes(cpu, &full, attr)
    }

    /// The entries of the directory `dir` whose names match `pattern`,
    /// as FindFirstFileA finds them, "." and ".." among them.
    pub fn find(cpu: &Cpu, dir: &str, pattern: &str) -> Result<Vec<FindEntry>, u32> {
        let full = full_path(cpu, dir);
        path::find_entries(cpu, &full, pattern)
    }

    /// What FindFirstFileA and FindNextFileA find for `spec`, a path
    /// with a file name or a pattern, all at once; or the error
    /// FindFirstFileA sets.
    pub fn find_spec(cpu: &Cpu, spec: &str) -> Result<Vec<FindEntry>, u32> {
        if spec.is_empty() || path::has_bad_characters(cpu, spec) {
            return Err(path::ERROR_BAD_PATHNAME);
        }
        path::find_path(cpu, &path::dos_path(spec))
    }

    /// The bytes of the file `name`, read as ReadFile reads them.
    pub fn read_whole(cpu: &mut Cpu, name: &str) -> Result<Vec<u8>, u32> {
        let full = full_path(cpu, name);
        path::read_whole(cpu, &full).map(|(data, _, _)| data)
    }

    /// `read_whole`, stopping where `keep` is no longer true of the bytes
    /// read so far (`path::read_while`).
    pub fn read_while(
        cpu: &mut Cpu,
        name: &str,
        keep: impl Fn(&[u8]) -> bool,
    ) -> Result<Vec<u8>, u32> {
        let full = full_path(cpu, name);
        path::read_while(cpu, &full, keep).map(|(data, _, _)| data)
    }

    /// Whether `name` is a file.
    pub fn is_file(cpu: &mut Cpu, name: &str) -> bool {
        let full = full_path(cpu, name);
        cpu.bus.disk.is_file(&full)
    }

    /// Whether a file or directory takes the name `name` from a file
    /// MoveFileA would move there (`DiskController::name_taken`).
    pub fn name_taken(cpu: &mut Cpu, name: &str) -> bool {
        let full = full_path(cpu, name);
        cpu.bus.disk.name_taken(&full)
    }

    /// Write `data` as the whole file `name`, made anew.
    pub fn write_whole(cpu: &mut Cpu, name: &str, data: &[u8]) -> Result<(), u32> {
        let full = full_path(cpu, name);
        cpu.bus
            .disk
            .long_name_call(|disk| disk.write_whole_file(&full, data, None))
            .map_err(|e| e as u32)
    }

    /// How `run` starts a program: with its first window shown as `show`
    /// says, with a console of its own if it is `apart`, and with
    /// STARTUPINFO's flags of a program that START.EXE started, if
    /// `from_start`.
    pub struct Start {
        pub show: u32,
        pub apart: bool,
        pub from_start: bool,
    }

    /// CreateProcessA for the command line `line`: a handle of the new
    /// process, or the error.
    pub fn run(cpu: &mut Cpu, line: &str, how: Start) -> Result<u32, u32> {
        let mut startup = super::process::startup_showing(how.show as u16);
        if how.from_start {
            super::process::mark_from_dos(&mut startup);
        }
        let flags = if how.apart {
            super::process::CREATE_NEW_CONSOLE
        } else {
            0
        };
        let [process, thread, _, _] =
            super::process::spawn(cpu, None, Some(line), None, false, flags, startup)?;
        crate::win32::object::close(cpu, thread);
        Ok(process)
    }

    /// CloseHandle.
    pub fn close(cpu: &mut Cpu, handle: u32) {
        crate::win32::object::close(cpu, handle);
    }

    /// Whether the file `handle` was opened with GENERIC_WRITE.
    pub fn writable(cpu: &mut Cpu, handle: u32) -> bool {
        super::file::open_of(cpu, handle)
            .is_some_and(|open| open.access & super::GENERIC_WRITE != 0)
    }

    /// SetEndOfFile at `size`, for a file opened to write. False if the
    /// size can't be set.
    pub fn set_size(cpu: &mut Cpu, handle: u32, size: u32) -> bool {
        let Some(open) = super::file::open_of(cpu, handle) else {
            return false;
        };
        open.access & super::GENERIC_WRITE != 0
            && !super::file::resize_locked(cpu, open.sft, size)
            && cpu.bus.disk.set_file_size(open.sft, size as u64).is_ok()
    }

    /// SearchPathA without an extension: the full path of the file
    /// `name` in `dirs` (separated by semicolons), or where SearchPathA
    /// looks without them.
    pub fn search(cpu: &mut Cpu, dirs: Option<&str>, name: &str) -> Option<String> {
        path::search(cpu, dirs, name)
    }

    /// `search` in the directories `dirs`, whose names can have a
    /// semicolon.
    pub fn search_in(cpu: &Cpu, dirs: &[String], name: &str) -> Option<String> {
        path::search_in(cpu, dirs, name)
    }

    /// Where ShellExecuteExA looks for `name`, from `directory`.
    pub fn search_from(cpu: &mut Cpu, directory: &str, name: &str) -> Option<String> {
        path::search_from(cpu, directory, name)
    }

    /// ExpandEnvironmentStringsA of `text` into `room` bytes: the bytes
    /// it writes there, and the size the whole expansion needs.
    pub fn expand_into(cpu: &mut Cpu, text: &[u8], room: u32) -> (Vec<u8>, u32) {
        super::env::expand_into(cpu, text, room)
    }

    /// ExpandEnvironmentStringsA.
    pub fn expand(cpu: &mut Cpu, text: &str) -> String {
        let (out, _) = super::env::expand(cpu, &crate::dosstr::to_bytes(text));
        crate::dosstr::from_bytes(&out)
    }

    /// GetCurrentDirectoryA.
    pub fn current_directory(cpu: &Cpu) -> String {
        path::current_directory(cpu, cpu.bus.disk.get_current_drive())
    }

    /// SetCurrentDirectoryA.
    pub fn change_directory(cpu: &mut Cpu, name: &str) -> Result<(), u32> {
        path::change_directory(cpu, name)
    }

    /// GetTempPathA's folder, with a backslash at its end, made if it
    /// isn't there.
    pub fn temp_dir(cpu: &mut Cpu) -> String {
        path::temp_dir(cpu)
    }
}

/// A writable view of the file mapping `handle` for a DIB section whose
/// bits are in it: the view's address and the mapping's size, or None
/// with the error set.
pub fn map_dib_view(cpu: &mut Cpu, handle: u32) -> Option<(u32, u32)> {
    mapping::dib_view(cpu, handle)
}

/// Let go of the view `map_dib_view` gave.
pub fn unmap_dib_view(cpu: &mut Cpu, at: u32) {
    mapping::unmap_view_of_file(cpu, &[at]);
}

/// The data of the resource `name` of type `kind` in the module `module`
/// (0: the program), as FindResourceA takes them: its address and size,
/// or the error. None if a name's page isn't there.
pub fn resource_data(
    cpu: &mut Cpu,
    module: u32,
    kind: u32,
    name: u32,
) -> Option<Result<(u32, u32), u32>> {
    module::resource_data(cpu, module, kind, name)
}

/// The memory a lookup of a resource in `module` (0: the program)
/// reads, for an idle proof (`idle::reads_also`): the image's headers and
/// its resource section. None for a module the process hasn't loaded or
/// one with no resources.
pub fn resource_reads(cpu: &mut Cpu, module: u32) -> Option<[(u32, u32); 2]> {
    module::resource_reads(cpu, module)
}

/// The data of the resource `name` of the named type `kind` ("WAVE"), as
/// `resource_data` gives it.
pub fn named_resource_data(
    cpu: &mut Cpu,
    module: u32,
    kind: &str,
    name: u32,
) -> Option<Result<(u32, u32), u32>> {
    module::named_resource_data(cpu, module, kind, name)
}

/// CreateFileA(name, access, share, security, disposition, flags,
/// template) of the file `name`, with the other arguments of `args`, for
/// SHLWAPI's wrapper of CreateFileW.
pub fn create_file_named(cpu: &mut Cpu, name: &str, args: &[u32]) -> Option<u32> {
    file::create_file_named(cpu, name, args)
}

/// FindResourceW(module, name, type), for SHLWAPI's wrapper of it.
pub fn find_resource_w(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    module::find_resource_w(cpu, args)
}

/// The data of the resource `name` ("#123" for a number) of the numbered
/// type `kind` in `module` (`module::resource_of_type`).
pub fn resource_of_type(
    cpu: &mut Cpu,
    module: u32,
    kind: u16,
    name: &str,
) -> Result<(u32, u32), u32> {
    module::resource_of_type(cpu, module, kind, name)
}

/// The data of the resource whose type and name are the names `kind`
/// and `name` in the module `module`: its address and size, or the error
/// FindResourceA would set.
pub fn resource_named(
    cpu: &mut Cpu,
    module: u32,
    kind: &str,
    name: &str,
) -> Result<(u32, u32), u32> {
    module::resource_named(cpu, module, kind, name)
}

/// `named_resource_data` with `name` a Unicode string, or an id.
pub fn named_resource_data_w(
    cpu: &mut Cpu,
    module: u32,
    kind: &str,
    name: u32,
) -> Option<Result<(u32, u32), u32>> {
    module::named_resource_data_w(cpu, module, kind, name)
}

/// IsBadStringPtrA(at, max): whether the string at `at`, up to its 0 or
/// `max` bytes, can't be read. Unlike a service's own read, a page that
/// isn't there doesn't fault.
pub fn bad_string_ptr(cpu: &mut Cpu, at: u32, max: u32) -> bool {
    virtual_memory::is_bad_string_ptr_a(cpu, &[at, max]) != Some(0)
}

/// GlobalAlloc(flags, size) for a built-in DLL (the clipboard's data):
/// the handle, or 0.
pub fn global_alloc(cpu: &mut Cpu, flags: u32, size: u32) -> u32 {
    global::global_alloc(cpu, &[flags, size]).unwrap_or(0)
}

/// GlobalSize(handle): the size of its block, or 0.
pub fn global_size(cpu: &mut Cpu, handle: u32) -> u32 {
    global::global_size(cpu, &[handle]).unwrap_or(0)
}

/// Whether `handle` is a block of the running process: its address and
/// size (0 and 0 for a moveable block with no memory), with the last
/// error and its lock count left as they are.
pub fn global_block(cpu: &mut Cpu, handle: u32) -> Option<(u32, u32)> {
    global::block_of(cpu, handle)
}

/// The bytes of the block `handle` of the running process, read without a
/// page fault, or None.
pub fn global_bytes(cpu: &mut Cpu, handle: u32) -> Option<Vec<u8>> {
    global::block_bytes(cpu, handle)
}

/// Give a clipboard-created moveable copy back to its process's heap.
pub(crate) fn free_clipboard_copy(cpu: &mut Cpu, pid: u32, handle: u32) {
    let Some(index) = cpu.bus.win32.processes.iter().position(|process| process.id == pid) else {
        return;
    };
    let mut process = std::mem::take(&mut cpu.bus.win32.processes[index]);
    if let Some(i) = process.moveables.iter().position(|entry| entry.handle == handle) {
        let entry = process.moveables.remove(i);
        if entry.block != 0 {
            process.heap.free(&process.memory, &mut cpu.bus, entry.block);
        }
        process.heap.free(&process.memory, &mut cpu.bus, handle - 4);
    }
    cpu.bus.win32.processes[index] = process;
}

/// A moveable block with `bytes` for the running process, made without a
/// page fault and with the last error left alone: its handle, or None.
pub fn global_moveable_of(cpu: &mut Cpu, bytes: &[u8]) -> Option<u32> {
    global::moveable_of(cpu, bytes)
}

/// GlobalReAlloc(handle, size, flags) for a built-in DLL: the handle,
/// or 0.
pub fn global_realloc(cpu: &mut Cpu, handle: u32, size: u32, flags: u32) -> u32 {
    global::global_realloc(cpu, &[handle, size, flags]).unwrap_or(0)
}

/// GlobalFree(handle) for a built-in DLL: true when it returns NULL.
pub fn global_free(cpu: &mut Cpu, handle: u32) -> bool {
    global::global_free(cpu, &[handle]) == Some(0)
}

/// ANSI text in Unicode, by the system's ANSI code page.
pub fn ansi_to_wide(cpu: &Cpu, bytes: &[u8]) -> Vec<u16> {
    text::ansi_to_wide(cpu, bytes)
}

/// Unicode text in the system's ANSI code page, '?' for what it lacks.
pub fn wide_to_ansi(cpu: &Cpu, units: &[u16]) -> Vec<u8> {
    text::wide_to_ansi(cpu, units)
}

/// CreateEventA(attributes, manual, initial, name), for SHLWAPI's
/// wrapper of CreateEventW.
pub fn create_event_a(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    sync::create_event(cpu, args)
}

/// The UTF-16 string at `at` up to its zero, without it. None if a page
/// isn't there.
pub fn read_wide_string(cpu: &mut Cpu, at: u32) -> Option<Vec<u16>> {
    text::read_wide_string(cpu, at)
}

/// CompareStringA(locale, flags, a, a_len, b, b_len) on Unicode strings,
/// their lengths in characters, for SHLWAPI's wrapper of CompareStringW.
pub fn compare_string_wide(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    sort::compare_string_wide(cpu, args)
}

/// lstrcmpA's comparison of two Unicode strings, without their zeros,
/// or lstrcmpiA's with `ignore_case`.
pub fn compare_units(ignore_case: bool, a: &[u16], b: &[u16]) -> std::cmp::Ordering {
    let flags = if ignore_case { sort::NORM_IGNORECASE } else { 0 };
    sort::compare(flags, a, b)
}

/// CompareStringA's comparison of two Unicode strings with `flags`
/// (NORM_IGNORECASE and the others it takes), for OLEAUT32's VarBstrCmp.
pub fn sort_compare(flags: u32, a: &[u16], b: &[u16]) -> std::cmp::Ordering {
    sort::compare(flags, a, b)
}

/// lstrcmpiA's comparison of two strings of the code page `page`,
/// without their zeros.
pub fn compare_nocase(
    page: crate::win32::nls::CodePage,
    a: &[u8],
    b: &[u8],
) -> std::cmp::Ordering {
    let (a, b) = (page.decode(a), page.decode(b));
    sort::compare(sort::NORM_IGNORECASE, &a, &b)
}

/// The address of the memory of the global handle `handle`, as
/// GlobalLock gives it (without locking it), or 0.
pub fn global_address(cpu: &mut Cpu, handle: u32) -> u32 {
    let at = global::global_lock(cpu, &[handle]).unwrap_or(0);
    if at != 0 {
        global::global_unlock(cpu, &[handle]);
    }
    at
}

/// The file named by the string at `name`, read into pages
/// `alloc_pages` gives: their address and the file's size, which the
/// caller frees with `free_pages`. Some(None) when it can't be read, with
/// the error set; None if a page of the name isn't there.
pub fn read_whole_file(cpu: &mut Cpu, name: u32) -> Option<Option<(u32, u32)>> {
    const GENERIC_READ: u32 = 0x8000_0000;
    const OPEN_EXISTING: u32 = 3;
    let handle = file::create_file(cpu, &[name, GENERIC_READ, 1, 0, OPEN_EXISTING, 0, 0])?;
    if handle == 0xFFFF_FFFF {
        return Some(None);
    }
    let size = file::get_file_size(cpu, &[handle, 0]).unwrap_or(0xFFFF_FFFF);
    let pages = if size == 0xFFFF_FFFF {
        None
    } else {
        alloc_pages(cpu, size + 4)
    };
    let mut result = None;
    if let Some(at) = pages {
        let read = file::read_file(cpu, &[handle, at, size, at + size, 0]).unwrap_or(0);
        if read != 0 && cpu.bus.guest_read_32(at + size) == size {
            result = Some((at, size));
        } else {
            free_pages(cpu, at);
        }
    }
    threads::close_handle(cpu, &[handle]);
    Some(result)
}

/// Where the main thread starts when DLLs' entry points run first.
pub fn process_start_address() -> u32 {
    let index = APIS.iter().position(|a| a.name == "ProcessStart");
    super::stub_tables::fixed_address(0, index.expect("ProcessStart"))
}

/// The idle loop's stub (thread.rs).
pub fn idle_address() -> u32 {
    super::stub_tables::fixed_address(0, IDLE)
}

/// Where a new thread starts, and where its function returns to.
pub fn thread_start_address() -> u32 {
    super::stub_tables::fixed_address(0, THREAD_START)
}

pub fn thread_return_address() -> u32 {
    super::stub_tables::fixed_address(0, THREAD_RETURN)
}

fn call_return(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    super::call::returned(cpu);
    None
}

fn idle(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    super::thread::idle_trap(cpu);
    None
}

fn thread_start(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    super::thread::start(cpu);
    None
}

/// The id of `ProcessReturn`, which the loader puts on the stack.
pub const PROCESS_RETURN: usize = 0;

const TRUE: u32 = 1;
const FALSE: u32 = 0;
const INVALID_HANDLE_VALUE: u32 = 0xFFFF_FFFF;
/// Error codes (GetLastError).
const ERROR_INVALID_FUNCTION: u32 = 1;
const ERROR_PATH_NOT_FOUND: u32 = 3;
const ERROR_ACCESS_DENIED: u32 = 5;
const ERROR_INVALID_HANDLE: u32 = 6;
const ERROR_ALREADY_EXISTS: u32 = 183;
const ERROR_NOT_ENOUGH_MEMORY: u32 = 8;
const ERROR_INVALID_DRIVE: u32 = 15;
const ERROR_INVALID_PARAMETER: u32 = 87;
const ERROR_CALL_NOT_IMPLEMENTED: u32 = 120;
const ERROR_INSUFFICIENT_BUFFER: u32 = 122;
const ERROR_MOD_NOT_FOUND: u32 = 126;
const ERROR_PROC_NOT_FOUND: u32 = 127;
const ERROR_ENVVAR_NOT_FOUND: u32 = 203;

fn set_error(cpu: &mut Cpu, code: u32) {
    super::set_last_error(cpu, code);
}

/// A function Windows 9x has only as a stub that fails: most of the
/// Unicode (W) ones, Windows 98's GetFileAttributesExW among them.
/// Programs check for this error to fall back to the ANSI functions.
fn not_implemented(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    set_error(cpu, ERROR_CALL_NOT_IMPLEMENTED);
    Some(FALSE)
}

/// `not_implemented` for a function that returns an error code, as the
/// tape functions do: 1, ERROR_INVALID_FUNCTION.
fn not_implemented_one(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    set_error(cpu, ERROR_CALL_NOT_IMPLEMENTED);
    Some(1)
}

/// CreateNamedPipeA and CreateNamedPipeW: the shared stub, which returns
/// INVALID_HANDLE_VALUE on Windows 98 and NULL on Windows 95.
fn create_named_pipe(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    set_error(cpu, ERROR_CALL_NOT_IMPLEMENTED);
    Some(if super::version::is_98(cpu) {
        INVALID_HANDLE_VALUE
    } else {
        0
    })
}

/// `not_implemented` for a function that fails with -1:
/// INVALID_HANDLE_VALUE, INVALID_FILE_ATTRIBUTES.
fn not_implemented_handle(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    set_error(cpu, ERROR_CALL_NOT_IMPLEMENTED);
    Some(INVALID_HANDLE_VALUE)
}

/// The string at `at`, read as ANSI text into a Rust string one char per
/// byte (`dosstr`). None if a page isn't there.
fn string_at(cpu: &mut Cpu, at: u32) -> Option<String> {
    let bytes = cpu.bus.guest_read_asciiz(at, 0x1_0000);
    (!cpu.bus.guest_faulted()).then(|| crate::dosstr::from_bytes(&bytes))
}

/// The program's entry point returned: its main thread ends with the
/// value it returned, and with it the process, unless other threads run.
fn process_return(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    let code = cpu.eax();
    module::exit_thread(cpu, code);
    None
}

/// ExitProcess: the DLLs learn that the process ends, then it does.
fn exit_process(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    module::exit_process(cpu, args[0]);
    None
}

/// STD_INPUT_HANDLE, STD_OUTPUT_HANDLE and STD_ERROR_HANDLE (-10, -11
/// and -12): handles of DOS's handles 0, 1 and 2, or those the parent or
/// SetStdHandle gave. A GUI program has none unless it was given them or
/// made them with AllocConsole. For one it doesn't have, the call gives
/// INVALID_HANDLE_VALUE and leaves the last error as it was, as on
/// Windows 98 SE (fixtures/probe-gui-std-handles).
fn get_std_handle(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    match args[0] as i32 {
        n @ -12..=-10 => match super::process(cpu).std[(-10 - n) as usize] {
            0 => Some(INVALID_HANDLE_VALUE),
            handle => Some(handle),
        },
        _ => {
            set_error(cpu, ERROR_INVALID_HANDLE);
            Some(INVALID_HANDLE_VALUE)
        }
    }
}

fn get_command_line(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(super::process(cpu).command_line)
}

/// GetCommandLineW, which Windows 95 has: the command line in Unicode,
/// in the page after the ANSI one.
fn get_command_line_w(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(super::process(cpu).command_line + super::memory::PAGE)
}

/// The version in the low word (minor in the high byte), and the high
/// bits set for Windows 9x (version.rs).
fn get_version(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(super::version::info(super::version::current(cpu)).get_version)
}

/// The module named `name` (with ".DLL" when it has no extension), or
/// with NULL the program's. A bare name finds the module of that file
/// name loaded last, and a path the module loaded from that file, as
/// Windows 95 does with two X.DLL from two folders (#2681). A path that
/// no module was loaded from finds the module by its file name.
///
/// With NULL, EDX is left pointing at the program's module record, as
/// Windows 98 SE's KERNEL32 leaves it (`loader::module_record`), which
/// protections read.
fn get_module_handle(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if args[0] == 0 {
        return Some(module_handle(cpu, None));
    }
    let name = crate::dosstr::from_bytes(&cpu.bus.guest_read_asciiz(args[0], 260));
    if cpu.bus.guest_faulted() {
        return None;
    }
    Some(module_handle(cpu, Some(&name)))
}

/// What GetModuleHandleA gives for the name `name`, or for None the
/// program's handle.
pub fn module_handle(cpu: &mut Cpu, name: Option<&str>) -> u32 {
    let Some(name) = name else {
        let process = super::process(cpu);
        let (base, record) = (process.image_base, process.command_line);
        cpu.set_edx(super::loader::module_record(record));
        return base;
    };
    match super::running_module_named(cpu, name) {
        Some(base) => base,
        None => {
            set_error(cpu, ERROR_MOD_NOT_FOUND);
            0
        }
    }
}

// GetLastError and SetLastError are x86 code that reads and writes the
// last error at TIB+60h, where Windows 98 SE's TlsGetValue clears it,
// with no trap. They find the TIB through fs:[18h] as that TlsGetValue
// does, so a program that has put another selector in FS reads its own
// memory there. Windows 98 SE's own (4.10.2222) reach the same field
// without FS: through KERNEL32's pointer to the running thread's
// database, where it is at +68h (the TIB starts at +8), and with no
// thread GetLastError returns a value of KERNEL32's own. The handlers
// below are for states saved when they were traps.

/// GetLastError(): the running thread's last error.
const GET_LAST_ERROR: &[u8] = &[
    0x64, 0x8B, 0x15, 0x18, 0x00, 0x00, 0x00, // mov edx, fs:[18h]
    0x8B, 0x42, 0x60, //                         mov eax, [edx+60h]
    0xC3, //                                     ret
];

/// SetLastError(code).
const SET_LAST_ERROR: &[u8] = &[
    0x8B, 0x44, 0x24, 0x04, //                   mov eax, [esp+4]
    0x64, 0x8B, 0x15, 0x18, 0x00, 0x00, 0x00, // mov edx, fs:[18h]
    0x89, 0x42, 0x60, //                         mov [edx+60h], eax
    0xC2, 0x04, 0x00, //                         ret 4
];

fn get_last_error(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(super::last_error(cpu))
}

fn set_last_error(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    super::set_last_error(cpu, args[0]);
    Some(0)
}

/// Whether the file functions take their names in the ANSI code page:
/// TRUE until the process calls SetFileApisToOEM. The built-in Windows
/// takes every name as ANSI either way, which differs only for names
/// with characters from 80h up.
fn are_file_apis_ansi(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(u32::from(!super::process(cpu).file_apis_oem))
}

/// SetFileApisToOEM: the file functions are to take OEM names.
fn set_file_apis_to_oem(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    super::process(cpu).file_apis_oem = true;
    Some(0)
}

/// SetFileApisToANSI: the file functions are to take ANSI names again.
fn set_file_apis_to_ansi(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    super::process(cpu).file_apis_oem = false;
    Some(0)
}

/// Milliseconds since Windows started (`idle::windows_millis`), by the
/// machine's clock. A Win16 task with the shim `Win31Ticks` gets Windows
/// 3.1's, which move on once a tick of the PC's timer
/// (win32/shims/win31.rs): USER's GetTickCount and GetCurrentTime, and
/// SYSTEM.DRV's GetSystemMSecCount, come here.
fn get_tick_count(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    if crate::win16::has_task_shim(cpu, super::shims::Shim::Win31Ticks) {
        return Some(crate::idle::win31_tick_count(cpu));
    }
    Some(crate::idle::tick_count(cpu))
}

/// The environment variable `name`'s place in the environment: names are
/// found whatever their case.
fn variable(process: &super::Process, name: &str) -> Option<usize> {
    process
        .environment
        .iter()
        .position(|s| super::split_variable(s).is_some_and(|(n, _)| n.eq_ignore_ascii_case(name)))
}

/// The value of the variable at `args[0]` into the buffer at `args[1]` of
/// `args[2]` bytes: its length, or when the buffer is too small, the size
/// it needs. No name is found for NULL.
fn get_environment_variable(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[name, buffer, size] = args else {
        unreachable!()
    };
    if name == 0 {
        set_error(cpu, ERROR_ENVVAR_NOT_FOUND);
        return Some(0);
    }
    let name = string_at(cpu, name)?;
    let process = super::process(cpu);
    let Some(value) = super::variable_value(&process.environment, &name) else {
        set_error(cpu, ERROR_ENVVAR_NOT_FOUND);
        return Some(0);
    };
    let mut bytes = crate::dosstr::to_bytes(value);
    let len = bytes.len() as u32;
    if size <= len {
        return Some(len + 1);
    }
    bytes.push(0);
    cpu.bus.guest_write_bytes(buffer, &bytes);
    Some(len)
}

/// Set the variable at `args[0]` to the string at `args[1]`, or with NULL
/// or, as on Windows 95, an empty string remove it. A name can start with
/// "=" but not have one further on: MSVCRT's _chdir keeps each drive's
/// current directory as "=C:", and fails when it can't.
fn set_environment_variable(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let name = string_at(cpu, args[0])?;
    let value = match args[1] {
        0 => None,
        at => Some(string_at(cpu, at)?).filter(|v| !v.is_empty()),
    };
    // A name is one that split_variable can't split.
    if name.is_empty() || super::split_variable(&name).is_some() {
        set_error(cpu, ERROR_INVALID_PARAMETER);
        return Some(FALSE);
    }
    let process = super::process(cpu);
    let found = variable(process, &name);
    match (found, value) {
        (Some(i), Some(value)) => process.environment[i] = format!("{}={}", name, value),
        (None, Some(value)) => process.environment.push(format!("{}={}", name, value)),
        (Some(i), None) => {
            process.environment.remove(i);
        }
        (None, None) => {}
    }
    Some(TRUE)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A built-in DLL's write of more than DOS counts in 16 bits reports
    /// all of it (QuickTime's installer copies QTW32.CPL, 341,504 bytes).
    #[test]
    fn write_file_counts_more_than_a_dos_write() {
        let root = crate::test_dir::path("kernel32-write-wide");
        std::fs::create_dir_all(&root).unwrap();
        let mut cpu = Cpu::new(root.clone());
        cpu.bus.win32.processes.push(Default::default());
        let data: Vec<u8> = (0..0x1_8001u32).map(|i| (i ^ (i >> 9)) as u8).collect();
        let handle = open_handle(
            &mut cpu,
            "C:\\WIDE.DAT",
            file::GENERIC_WRITE,
            0,
            file::CREATE_ALWAYS,
        )
        .unwrap();
        assert_eq!(write_file(&mut cpu, handle, &data), Ok(data.len() as u32));
        crate::win32::object::close(&mut cpu, handle);
        assert_eq!(std::fs::read(root.join("WIDE.DAT")).unwrap(), data);
    }

    /// On a drive mounted read-only every file counts as read-only, but an
    /// open to read and write opens to read alone. So while another handle
    /// is in its way it fails with a sharing violation, which a program
    /// can wait out (`write_refused`).
    #[test]
    fn an_open_file_on_a_read_only_drive_is_a_sharing_violation() {
        let dir = crate::test_dir::path("kernel32-read-only-drive");
        let data = dir.join("data");
        std::fs::create_dir_all(&data).unwrap();
        std::fs::write(data.join("A.DAT"), b"data").unwrap();
        let mut cpu = Cpu::new(dir);
        cpu.bus.win32.processes.push(Default::default());
        let options = crate::disk::MountOptions {
            read_only: true,
            ..Default::default()
        };
        let disk = &mut cpu.bus.disk;
        disk.mount(crate::disk::DRIVE_D, &data, options, false)
            .unwrap();
        let open = |cpu: &mut Cpu, access: u32, share: u32| {
            open_handle(cpu, "D:\\A.DAT", access, share, file::OPEN_EXISTING)
        };
        let both = file::GENERIC_READ | file::GENERIC_WRITE;
        let held = open(&mut cpu, file::GENERIC_READ, file::FILE_SHARE_READ).unwrap();
        assert_eq!(open(&mut cpu, both, 3), Err(file::ERROR_SHARING_VIOLATION));
        // To write alone it is refused with or without the other handle.
        assert_eq!(
            open(&mut cpu, file::GENERIC_WRITE, 3),
            Err(ERROR_ACCESS_DENIED)
        );
        crate::win32::object::close(&mut cpu, held);
        assert_eq!(
            open(&mut cpu, file::GENERIC_WRITE, 3),
            Err(ERROR_ACCESS_DENIED)
        );
        assert!(open(&mut cpu, both, 3).is_ok());
    }

    /// On a disk image, DOS's 8.3 calls don't find a long name, and a
    /// module's path has long names (GetModuleFileNameA). A DOS call's
    /// 8.3 path is still the module's file (`loaded_module`).
    #[test]
    fn a_dos_call_finds_a_module_loaded_by_its_long_name_on_an_image() {
        let root = crate::test_dir::path("kernel32-loaded-long");
        std::fs::create_dir_all(&root).unwrap();
        let mut cpu = Cpu::new(root);
        let image = crate::diskimage::DiskImage::blank_hard_disk("C.IMG", 8 << 20, None).unwrap();
        let disk = &mut cpu.bus.disk;
        disk.mount_disk_image(2, image, Default::default()).unwrap();
        disk.long_name_call(|d| d.create_directory(r"C:\My Game")).unwrap();
        let h = disk
            .long_name_call(|d| d.create_file(r"C:\My Game\Run Me.exe", 0x1000))
            .unwrap();
        disk.close_file(h);
        assert!(!loaded_module(&mut cpu, r"C:\MYGAME~1\RUNME~1.EXE"));
        let mut process = crate::win32::Process::default();
        process.modules.push(crate::win32::Module {
            path: r"C:\My Game\Run Me.exe".into(),
            ..Default::default()
        });
        cpu.bus.win32.processes.push(process);
        assert!(loaded_module(&mut cpu, r"C:\MYGAME~1\RUNME~1.EXE"));
        assert!(!loaded_module(&mut cpu, r"C:\MYGAME~1\OTHER.EXE"));
    }
}
