//! The built-in Windows 3.1: Win16 programs, their DLLs, and the
//! conformance programs (tests/conformance16).
//!
//! One test program for the files in this folder (Cargo.toml lists the
//! groups): each file is a module, and the helpers they share are
//! declared here, once.

#[path = "../common/cdimage/mod.rs"]
mod cdimage;
#[path = "../common/win16/mod.rs"]
mod win16;

mod task_program;

mod win16_cd_speed_tests;
mod win16_comm_tests;
mod win16_conformance_tests;
mod win16_ddeml_tests;
mod win16_drive_tests;
mod win16_exec_tests;
mod win16_file_dialog_tests;
mod win16_gdi_heap_tests;
mod win16_gdi_tests;
mod win16_game_fix_tests;
mod win16_generic_thunk_tests;
mod win16_get_proc_address_tests;
mod win16_hook_tests;
mod win16_kernel_debug_tests;
mod win16_level0_tests;
mod win16_lfn_tests;
mod win16_lock_tests;
mod win16_mdi_tests;
mod win16_mmsystem_tests;
mod win16_ole2_tests;
mod win16_olesvr_tests;
mod win16_registry_tests;
mod win16_resource_tests;
mod win16_send_message_tests;
mod win16_setupx_tests;
mod win16_switch_stack_tests;
mod win16_system_files_tests;
mod win16_task_files_tests;
mod win16_tests;
mod win16_thhook_tests;
mod win16_tick_tests;
mod win16_toolhelp_tests;
mod win16_typelib_tests;
mod win16_user_tests;
mod win16_vdd_tests;
mod win16_version_tests;
mod win16_vfw_tests;
mod win16_wing_tests;
