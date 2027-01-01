//! The built-in Windows: Win32 programs, their DLLs, and the conformance
//! programs (tests/conformance).
//!
//! One test program for the files in this folder (Cargo.toml lists the
//! groups): each file is a module, and the helpers they share are
//! declared here, once.

#[path = "../common/cdimage/mod.rs"]
mod cdimage;
#[path = "../common/dyndiff/mod.rs"]
mod dyndiff;
#[path = "../common/win16/mod.rs"]
mod win16;

use rust_dos::cpu::Cpu;

/// What the program that just ended was stopped for, if it was: it called
/// a function the built-in Windows doesn't have, nothing took its
/// exception, or the entry point of a DLL it imports failed. A fault in a
/// 16-bit task ends it with 0xFF too, but only the log says so, and this
/// doesn't see it: a test of 16-bit code has to expect another code.
fn stopped_for(cpu: &Cpu) -> Option<String> {
    const SAID: [&str; 3] = [
        "which the built-in Windows doesn't have yet",
        " ended: ",
        "Initialization of the dynamic link library ",
    ];
    // Without the console, no stop would ever be found.
    let console = cpu
        .host_console
        .as_ref()
        .expect("a machine that keeps what the program prints");
    let said = String::from_utf8_lossy(&console.stderr).into_owned();
    let stopped = SAID.iter().any(|message| said.contains(message));
    (cpu.errorlevel == 0xFF && stopped).then_some(said)
}

/// Check that the program that just ended wasn't stopped. One that was
/// has the exit code 0xFF, which is also what a program with all eight of
/// its checks passed gives, so a test would take the one for the other.
fn assert_ended_by_itself(cpu: &Cpu) {
    if let Some(said) = stopped_for(cpu) {
        panic!("the program was stopped: {said}");
    }
}

mod conformance_tests;
mod win32_audio_tests;
mod win32_button_extra_tests;
mod win32_button_settext_tests;
mod win32_child_zorder_paint_tests;
mod win32_co_file_time_tests;
mod win32_co_lock_object_external_tests;
mod win32_combo_dropdown_tests;
mod win32_comctl32_tests;
mod win32_com_server_tests;
mod win32_cd_sharing_tests;
mod win32_comm_tests;
mod win32_create_directory_tests;
mod win32_d3d8_tests;
mod win32_d3d9_tests;
mod win32_d3d_tests;
mod win32_dde_tests;
mod win32_ddraw_tests;
mod win32_dialog_arrows_tests;
mod win32_dinput_tests;
mod win32_dinput_unicode_tests;
mod win32_dispdib_tests;
mod win32_dll_files_tests;
mod win32_dos_children_tests;
mod win32_dmusic_tests;
mod win32_dpnet_tests;
mod win32_drawdib_tests;
mod win32_dshow_tests;
mod win32_dxdiag_tests;
mod win32_edit_tests;
mod win32_file_lock_tests;
mod win32_glide_tests;
mod win32_hook_tests;
mod win32_imagehlp_tests;
mod win32_iostream_tests;
mod win32_journal_tests;
mod win32_keyboard_tests;
mod win32_library_fix_tests;
mod win32_listbox_partial_row_tests;
mod win32_loaded_file_tests;
mod win32_local_atom_tests;
mod win32_locale_tests;
mod win32_menu_bar_tests;
mod win32_min_disabled_tests;
mod win32_msvcrt_files_tests;
mod win32_msxml_tests;
mod win32_ole_menu_tests;
mod win32_ole_run_tests;
mod win32_oleaut32_tests;
mod win32_olesvr_tests;
mod win32_open_files_tests;
mod win32_opengl_tests;
mod win32_palette_tests;
mod win32_path_wildcard_tests;
mod win32_radio_group_tests;
mod win32_rasapi32_tests;
mod win32_remove_directory_tests;
mod win32_screen_tests;
mod win32_scroll_covered_tests;
mod win32_scrollbar_caret_tests;
mod win32_shdocvw_tests;
mod win32_shell_tests;
mod win32_show_erase_tests;
mod win32_shims_tests;
mod win32_small_icon_tests;
mod win32_tests;
mod win32_translated_call_tests;
mod win32_universal_thunk_tests;
mod win32_vwin32_tests;
mod win32_wait_speed_tests;
mod win32_vxdldr_tests;
mod win32_win98_tests;
mod win32_winmm_tests;
mod win32_winsock_tests;
mod win32_wrappers_tests;
mod win32_zorder_tests;
mod wine_dlls;
