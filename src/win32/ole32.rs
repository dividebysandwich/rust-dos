//! OLE32.DLL: what programs of Windows 95's time call COM's library for.
//! CoCreateInstance and CoGetClassObject give a class object the program
//! registered (CoRegisterClassObject), make the built-in DLLs' classes
//! (com.rs) through a class factory of OLE32's own, or load the
//! in-process server the registry names for the class (compobj.rs).
//! There are the task allocator (CoTaskMemAlloc, CoGetMalloc), the
//! functions between GUIDs, ProgIDs and their strings, streams on global
//! memory and PROPVARIANTs.
//!
//! A thread has to call CoInitialize (or OleInitialize) before it makes
//! objects, as on Windows. Each process's task allocator is one object,
//! made the first time CoGetMalloc is called, which Release doesn't free.

use super::com::{
    self, CLASS_E_CLASSNOTAVAILABLE, CLASS_E_NOAGGREGATION, CO_E_NOTINITIALIZED, E_INVALIDARG,
    E_NOINTERFACE, E_OUTOFMEMORY, E_POINTER, Guid, IID_ICLASSFACTORY, IID_IUNKNOWN,
    REGDB_E_CLASSNOTREG, S_OK,
};
use super::stubs::{Api, Conv, Dll, Vtable};
use crate::cpu::Cpu;
use crate::savestate::Since;

mod advise;
pub(super) mod bindctx;
mod calls;
mod compobj;
pub(crate) use compobj::ole_reg_get_misc_status;
mod dataadvise;
mod dragdrop;
mod medium;
pub(crate) use medium::{copy_object as duplicate_gdi_object, ole_duplicate_data};
mod moniker;
mod propvariant;
mod persist;
mod regverbs;
pub(crate) use regverbs::user_type_name;
mod rpc;
mod run;
pub(crate) mod storage;
pub mod stream;
mod usertype;

pub use calls::step;
pub(super) use moniker::{get_active, register_active, revoke_active};
pub(super) use calls::call_list;
pub(super) use propvariant::call_all;
pub(super) use rpc::ndr;
pub(super) use stream::method;

pub static DLL: Dll = Dll {
    name: "OLE32.DLL",
    base: 0xBF90_0000,
    apis: APIS,
    vars: &[],
    init: None,
    term: None,
    vtables: VTABLES,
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

/// The functions. Append only (see `stubs`). The methods of OLE32's own
/// objects have ordinal 0: they aren't exported.
static APIS: &[Api] = &[
    stdcall("CoInitialize", 44, 1, compobj::co_initialize),
    stdcall("CoInitializeEx", 45, 2, compobj::co_initialize_ex),
    stdcall("CoUninitialize", 79, 0, compobj::co_uninitialize),
    stdcall("OleInitialize", 192, 1, compobj::ole_initialize),
    stdcall("OleUninitialize", 215, 0, compobj::ole_uninitialize),
    stdcall("CoCreateInstance", 18, 5, co_create_instance),
    stdcall("CoGetClassObject", 29, 5, co_get_class_object),
    stdcall("CoTaskMemAlloc", 75, 1, co_task_mem_alloc),
    stdcall("CoTaskMemRealloc", 77, 2, co_task_mem_realloc),
    stdcall("CoTaskMemFree", 76, 1, co_task_mem_free),
    stdcall("CoGetMalloc", 35, 2, co_get_malloc),
    stdcall("StringFromGUID2", 254, 3, string_from_guid2),
    stdcall("StringFromCLSID", 253, 2, string_from_clsid),
    stdcall("StringFromIID", 255, 2, string_from_clsid),
    stdcall("CLSIDFromString", 12, 2, clsid_from_string),
    stdcall("IIDFromString", 152, 2, clsid_from_string),
    stdcall("IsEqualGUID", 154, 2, is_equal_guid),
    stdcall("CoCreateGuid", 17, 1, co_create_guid),
    stdcall("CoFreeUnusedLibraries", 26, 0, nothing),
    stdcall("CoGetCurrentProcess", 31, 0, co_get_current_process),
    stdcall("CLSIDFromProgID", 11, 2, compobj::clsid_from_prog_id),
    stdcall(
        "IClassFactory_QueryInterface",
        0,
        3,
        factory_query_interface,
    ),
    stdcall("IClassFactory_AddRef", 0, 1, factory_add_ref),
    stdcall("IClassFactory_Release", 0, 1, factory_release),
    stdcall(
        "IClassFactory_CreateInstance",
        0,
        4,
        factory_create_instance,
    ),
    stdcall("IClassFactory_LockServer", 0, 2, factory_lock_server),
    stdcall("IMalloc_QueryInterface", 0, 3, malloc_query_interface),
    stdcall("IMalloc_AddRef", 0, 1, malloc_add_ref),
    stdcall("IMalloc_Release", 0, 1, malloc_add_ref),
    stdcall("IMalloc_Alloc", 0, 2, malloc_alloc),
    stdcall("IMalloc_Realloc", 0, 3, malloc_realloc),
    stdcall("IMalloc_Free", 0, 2, malloc_free),
    stdcall("IMalloc_GetSize", 0, 2, malloc_get_size),
    stdcall("IMalloc_DidAlloc", 0, 2, malloc_did_alloc),
    stdcall("IMalloc_HeapMinimize", 0, 1, malloc_heap_minimize),
    stdcall("CreateStreamOnHGlobal", 96, 3, stream::create_stream_on_hglobal),
    stdcall("GetHGlobalFromStream", 109, 2, stream::get_hglobal_from_stream),
    stdcall(
        "CreateILockBytesOnHGlobal",
        91,
        3,
        stream::create_ilockbytes_on_hglobal,
    ),
    stdcall(
        "GetHGlobalFromILockBytes",
        108,
        2,
        stream::get_hglobal_from_ilockbytes,
    ),
    stdcall("PropVariantClear", 220, 1, propvariant::prop_variant_clear),
    stdcall("PropVariantCopy", 221, 2, propvariant::prop_variant_copy),
    stdcall("ProgIDFromCLSID", 217, 2, compobj::prog_id_from_clsid),
    stdcall("CoRegisterClassObject", 60, 5, compobj::co_register_class_object),
    stdcall("CoRevokeClassObject", 69, 1, compobj::co_revoke_class_object),
    stdcall(
        "CoRegisterMessageFilter",
        62,
        2,
        compobj::co_register_message_filter,
    ),
    stdcall("CoGetPSClsid", 38, 2, compobj::co_get_ps_clsid),
    stdcall("CoRegisterPSClsid", 63, 2, compobj::co_register_ps_clsid),
    stdcall("CoMarshalInterface", 54, 6, compobj::co_marshal_interface),
    stdcall("CoUnmarshalInterface", 82, 3, compobj::co_unmarshal_interface),
    stdcall("CoReleaseMarshalData", 65, 1, compobj::co_release_marshal_data),
    stdcall(
        "CoMarshalInterThreadInterfaceInStream",
        53,
        3,
        compobj::co_marshal_inter_thread_interface_in_stream,
    ),
    stdcall(
        "CoGetInterfaceAndReleaseStream",
        34,
        3,
        compobj::co_get_interface_and_release_stream,
    ),
    stdcall("OleSetMenuDescriptor", 213, 5, compobj::ole_set_menu_descriptor),
    stdcall("CoGetTreatAsClass", 42, 2, compobj::co_get_treat_as_class),
    stdcall("IStream_QueryInterface", 0, 3, stream::query_interface),
    stdcall("IStream_AddRef", 0, 1, stream::add_ref),
    stdcall("IStream_Release", 0, 1, stream::release),
    stdcall("IStream_Read", 0, 4, stream::read),
    stdcall("IStream_Write", 0, 4, stream::write),
    stdcall("IStream_Seek", 0, 5, stream::seek),
    stdcall("IStream_SetSize", 0, 3, stream::stream_set_size),
    stdcall("IStream_CopyTo", 0, 6, stream::copy_to),
    stdcall("IStream_Commit", 0, 2, stream::nothing),
    stdcall("IStream_Revert", 0, 1, stream::nothing),
    stdcall("IStream_LockRegion", 0, 6, stream::lock_region),
    stdcall("IStream_UnlockRegion", 0, 6, stream::nothing),
    stdcall("IStream_Stat", 0, 3, stream::stat),
    stdcall("IStream_Clone", 0, 2, stream::clone),
    stdcall("ILockBytes_ReadAt", 0, 6, stream::read_at),
    stdcall("ILockBytes_WriteAt", 0, 6, stream::write_at),
    stdcall("ILockBytes_Flush", 0, 1, stream::nothing),
    stdcall("ILockBytes_SetSize", 0, 3, stream::stream_set_size),
    stdcall("ReleaseStgMedium", 228, 1, medium::release_stg_medium),
    stdcall(
        "CoFileTimeToDosDateTime",
        23,
        3,
        super::kernel32::time::file_time_to_dos_date_time,
    ),
    stdcall(
        "CoDosDateTimeToFileTime",
        21,
        3,
        super::kernel32::time::dos_date_time_to_file_time,
    ),
    stdcall("CoTreatAsClass", 78, 2, compobj::co_treat_as_class),
    stdcall("ProxyMethod", 0, 0, rpc::proxy_method),
    stdcall("OleMainWndProc", 0, 4, rpc::wnd_proc),
    stdcall("CoResumeClassObjects", 67, 0, compobj::co_resume_class_objects),
    stdcall("CoAddRefServerProcess", 13, 0, compobj::co_add_ref_server_process),
    stdcall("CoReleaseServerProcess", 66, 0, compobj::co_release_server_process),
    stdcall("CoFreeAllLibraries", 24, 0, nothing),
    stdcall("IStorage_QueryInterface", 0, 3, storage::storage_query_interface),
    stdcall("IStorage_AddRef", 0, 1, storage::storage_add_ref),
    stdcall("IStorage_Release", 0, 1, storage::storage_release),
    stdcall("IStorage_CreateStream", 0, 6, storage::create_stream),
    stdcall("IStorage_OpenStream", 0, 6, storage::open_stream),
    stdcall("IStorage_CreateStorage", 0, 6, storage::create_storage),
    stdcall("IStorage_OpenStorage", 0, 7, storage::open_storage),
    stdcall("IStorage_CopyTo", 0, 5, storage::copy_to),
    stdcall("IStorage_MoveElementTo", 0, 5, storage::move_element_to),
    stdcall("IStorage_Commit", 0, 2, storage::commit),
    stdcall("IStorage_Revert", 0, 1, storage::revert),
    stdcall("IStorage_EnumElements", 0, 5, storage::enum_elements),
    stdcall("IStorage_DestroyElement", 0, 2, storage::destroy_element),
    stdcall("IStorage_RenameElement", 0, 3, storage::rename_element),
    stdcall("IStorage_SetElementTimes", 0, 5, storage::set_element_times),
    stdcall("IStorage_SetClass", 0, 2, storage::set_class),
    stdcall("IStorage_SetStateBits", 0, 3, storage::set_state_bits),
    stdcall("IStorage_Stat", 0, 3, storage::storage_stat),
    stdcall("IStorageStream_QueryInterface", 0, 3, storage::stream_query_interface),
    stdcall("IStorageStream_AddRef", 0, 1, storage::stream_add_ref),
    stdcall("IStorageStream_Release", 0, 1, storage::stream_release),
    stdcall("IStorageStream_Read", 0, 4, storage::stream_read),
    stdcall("IStorageStream_Write", 0, 4, storage::stream_write),
    stdcall("IStorageStream_Seek", 0, 5, storage::stream_seek),
    stdcall("IStorageStream_SetSize", 0, 3, storage::stream_set_size),
    stdcall("IStorageStream_CopyTo", 0, 6, storage::stream_copy_to),
    stdcall("IStorageStream_Commit", 0, 2, storage::stream_nothing),
    stdcall("IStorageStream_Revert", 0, 1, storage::stream_nothing),
    stdcall("IStorageStream_LockRegion", 0, 6, storage::stream_lock_region),
    stdcall("IStorageStream_UnlockRegion", 0, 6, storage::stream_lock_region),
    stdcall("IStorageStream_Stat", 0, 3, storage::stream_stat),
    stdcall("IStorageStream_Clone", 0, 2, storage::stream_clone),
    stdcall("IEnumSTATSTG_QueryInterface", 0, 3, storage::enum_query_interface),
    stdcall("IEnumSTATSTG_AddRef", 0, 1, storage::enum_add_ref),
    stdcall("IEnumSTATSTG_Release", 0, 1, storage::enum_release),
    stdcall("IEnumSTATSTG_Next", 0, 4, storage::enum_next),
    stdcall("IEnumSTATSTG_Skip", 0, 2, storage::enum_skip),
    stdcall("IEnumSTATSTG_Reset", 0, 1, storage::enum_reset),
    stdcall("IEnumSTATSTG_Clone", 0, 2, storage::enum_clone),
    stdcall("StgCreateDocfile", 241, 4, storage::stg_create_docfile),
    stdcall("StgOpenStorage", 249, 6, storage::stg_open_storage),
    stdcall("StgIsStorageFile", 246, 1, storage::stg_is_storage_file),
    stdcall("WriteClassStm", 262, 2, persist::write_class_stm),
    stdcall("ReadClassStm", 223, 2, persist::read_class_stm),
    stdcall("WriteClassStg", 261, 2, persist::write_class_stg),
    stdcall("ReadClassStg", 222, 2, persist::read_class_stg),
    stdcall("OleSaveToStream", 209, 2, persist::ole_save_to_stream),
    stdcall("OleLoadFromStream", 197, 3, persist::ole_load_from_stream),
    stdcall("RegisterDragDrop", 227, 2, dragdrop::register_drag_drop),
    stdcall("RevokeDragDrop", 229, 1, dragdrop::revoke_drag_drop),
    stdcall("CreateFileMoniker", 89, 2, moniker::create_file_moniker),
    stdcall("CreateItemMoniker", 92, 3, moniker::create_item_moniker),
    stdcall("GetRunningObjectTable", 111, 2, moniker::get_running_object_table),
    stdcall("IMoniker_QueryInterface", 0, 3, moniker::moniker_query_interface),
    stdcall("IMoniker_AddRef", 0, 1, moniker::moniker_add_ref),
    stdcall("IMoniker_Release", 0, 1, moniker::moniker_release),
    stdcall("IMoniker_GetClassID", 0, 2, moniker::moniker_get_class_id),
    stdcall("IMoniker_IsDirty", 0, 1, moniker::moniker_is_dirty),
    stdcall("IMoniker_Load", 0, 2, moniker::moniker_not_implemented),
    stdcall("IMoniker_Save", 0, 3, moniker::moniker_not_implemented),
    stdcall("IMoniker_GetSizeMax", 0, 2, moniker::moniker_not_implemented),
    stdcall("IMoniker_BindToObject", 0, 5, moniker::moniker_bind),
    stdcall("IMoniker_BindToStorage", 0, 5, moniker::moniker_bind),
    stdcall("IMoniker_Reduce", 0, 5, moniker::moniker_reduce),
    stdcall("IMoniker_ComposeWith", 0, 4, moniker::moniker_not_implemented),
    stdcall("IMoniker_Enum", 0, 3, moniker::moniker_enum),
    stdcall("IMoniker_IsEqual", 0, 2, moniker::moniker_is_equal),
    stdcall("IMoniker_Hash", 0, 2, moniker::moniker_hash),
    stdcall("IMoniker_IsRunning", 0, 4, moniker::moniker_is_running),
    stdcall("IMoniker_GetTimeOfLastChange", 0, 4, moniker::moniker_get_time_of_last_change),
    stdcall("IMoniker_Inverse", 0, 2, moniker::moniker_not_implemented),
    stdcall("IMoniker_CommonPrefixWith", 0, 3, moniker::moniker_not_implemented),
    stdcall("IMoniker_RelativePathTo", 0, 3, moniker::moniker_not_implemented),
    stdcall("IMoniker_GetDisplayName", 0, 4, moniker::moniker_get_display_name),
    stdcall("IMoniker_ParseDisplayName", 0, 6, moniker::moniker_not_implemented),
    stdcall("IMoniker_IsSystemMoniker", 0, 2, moniker::moniker_is_system_moniker),
    stdcall("IRunningObjectTable_QueryInterface", 0, 3, moniker::rot_query_interface),
    stdcall("IRunningObjectTable_AddRef", 0, 1, moniker::rot_add_ref),
    stdcall("IRunningObjectTable_Release", 0, 1, moniker::rot_add_ref),
    stdcall("IRunningObjectTable_Register", 0, 5, moniker::rot_register),
    stdcall("IRunningObjectTable_Revoke", 0, 2, moniker::rot_revoke),
    stdcall("IRunningObjectTable_IsRunning", 0, 2, moniker::rot_is_running),
    stdcall("IRunningObjectTable_GetObject", 0, 3, moniker::rot_get_object),
    stdcall("IRunningObjectTable_NoteChangeTime", 0, 3, moniker::rot_note_change_time),
    stdcall("IRunningObjectTable_GetTimeOfLastChange", 0, 3, moniker::rot_get_time_of_last_change),
    stdcall("IRunningObjectTable_EnumRunning", 0, 2, moniker::rot_enum_running),
    stdcall("CoDisconnectObject", 20, 2, compobj::co_disconnect_object),
    stdcall("CoLoadLibrary", 50, 2, compobj::co_load_library),
    stdcall("CoFreeLibrary", 25, 1, compobj::co_free_library),
    // Setup Factory 7's runtime imports these four, and its UPX stub exits
    // when one is missing.
    stdcall("OleFlushClipboard", 187, 0, ole_flush_clipboard),
    stdcall("OleIsCurrentClipboard", 194, 1, ole_is_current_clipboard),
    stdcall(
        "StgCreateDocfileOnILockBytes",
        242,
        4,
        storage::stg_create_docfile_on_ilockbytes,
    ),
    stdcall(
        "StgOpenStorageOnILockBytes",
        251,
        6,
        storage::stg_open_storage_on_ilockbytes,
    ),
    stdcall("OleRun", 207, 1, run::ole_run),
    stdcall("CoFileTimeNow", 22, 1, co_file_time_now),
    stdcall(
        "OleCreateMenuDescriptor",
        181,
        2,
        compobj::ole_create_menu_descriptor,
    ),
    stdcall(
        "OleDestroyMenuDescriptor",
        183,
        1,
        compobj::ole_destroy_menu_descriptor,
    ),
    stdcall(
        "CoLockObjectExternal",
        51,
        3,
        compobj::co_lock_object_external,
    ),
    stdcall(
        "OleRegGetMiscStatus",
        205,
        3,
        compobj::ole_reg_get_misc_status,
    ),
    stdcall("CreateOleAdviseHolder", 94, 1, advise::create_ole_advise_holder),
    stdcall("IOleAdviseHolder_QueryInterface", 0, 3, advise::query_interface),
    stdcall("IOleAdviseHolder_AddRef", 0, 1, advise::add_ref),
    stdcall("IOleAdviseHolder_Release", 0, 1, advise::release),
    stdcall("IOleAdviseHolder_Advise", 0, 3, advise::advise),
    stdcall("IOleAdviseHolder_Unadvise", 0, 2, advise::unadvise),
    stdcall("IOleAdviseHolder_EnumAdvise", 0, 2, advise::enum_advise),
    stdcall("IOleAdviseHolder_SendOnRename", 0, 2, advise::send_on_rename),
    stdcall("IOleAdviseHolder_SendOnSave", 0, 1, advise::send_on_save),
    stdcall("IOleAdviseHolder_SendOnClose", 0, 1, advise::send_on_close),
    stdcall("CreateBindCtx", 84, 2, bindctx::create_bind_ctx),
    stdcall("IBindCtx_QueryInterface", 0, 3, bindctx::query_interface),
    stdcall("IBindCtx_AddRef", 0, 1, bindctx::add_ref),
    stdcall("IBindCtx_Release", 0, 1, bindctx::release),
    stdcall("IBindCtx_RegisterObjectBound", 0, 2, bindctx::register_object_bound),
    stdcall("IBindCtx_RevokeObjectBound", 0, 2, bindctx::revoke_object_bound),
    stdcall("IBindCtx_ReleaseBoundObjects", 0, 1, bindctx::release_bound_objects),
    stdcall("IBindCtx_SetBindOptions", 0, 2, bindctx::set_bind_options),
    stdcall("IBindCtx_GetBindOptions", 0, 2, bindctx::get_bind_options),
    stdcall("IBindCtx_GetRunningObjectTable", 0, 2, bindctx::running_object_table),
    stdcall("IBindCtx_RegisterObjectParam", 0, 3, bindctx::register_object_param),
    stdcall("IBindCtx_GetObjectParam", 0, 3, bindctx::get_object_param),
    stdcall("IBindCtx_EnumObjectParam", 0, 2, bindctx::enum_object_param),
    stdcall("IBindCtx_RevokeObjectParam", 0, 2, bindctx::revoke_object_param),
    stdcall("OleLockRunning", 198, 3, run::ole_lock_running),
    stdcall("OleIsRunning", 195, 1, run::ole_is_running),
    stdcall("OleSetContainedObject", 212, 2, run::ole_set_contained_object),
    stdcall("CreateDataAdviseHolder", 86, 1, dataadvise::create_data_advise_holder),
    stdcall("IDataAdviseHolder_QueryInterface", 0, 3, dataadvise::query_interface),
    stdcall("IDataAdviseHolder_AddRef", 0, 1, dataadvise::add_ref),
    stdcall("IDataAdviseHolder_Release", 0, 1, dataadvise::release),
    stdcall("IDataAdviseHolder_Advise", 0, 6, dataadvise::advise),
    stdcall("IDataAdviseHolder_Unadvise", 0, 2, dataadvise::unadvise),
    stdcall("IDataAdviseHolder_EnumAdvise", 0, 2, dataadvise::enum_advise),
    stdcall("IDataAdviseHolder_SendOnDataChange", 0, 4, dataadvise::send_on_data_change),
    stdcall("IEnumSTATDATA_QueryInterface", 0, 3, dataadvise::enum_query_interface),
    stdcall("IEnumSTATDATA_AddRef", 0, 1, dataadvise::enum_add_ref),
    stdcall("IEnumSTATDATA_Release", 0, 1, dataadvise::enum_release),
    stdcall("IEnumSTATDATA_Next", 0, 4, dataadvise::enum_next),
    stdcall("IEnumSTATDATA_Skip", 0, 2, dataadvise::enum_skip),
    stdcall("IEnumSTATDATA_Reset", 0, 1, dataadvise::enum_reset),
    stdcall("IEnumSTATDATA_Clone", 0, 2, dataadvise::enum_clone),
    stdcall("OleRegGetUserType", 206, 3, regverbs::ole_reg_get_user_type),
    stdcall("OleRegEnumVerbs", 204, 2, regverbs::ole_reg_enum_verbs),
    stdcall("IEnumOLEVERB_QueryInterface", 0, 3, regverbs::enum_query_interface),
    stdcall("IEnumOLEVERB_AddRef", 0, 1, regverbs::enum_add_ref),
    stdcall("IEnumOLEVERB_Release", 0, 1, regverbs::enum_release),
    stdcall("IEnumOLEVERB_Next", 0, 4, regverbs::enum_next),
    stdcall("IEnumOLEVERB_Skip", 0, 2, regverbs::enum_skip),
    stdcall("IEnumOLEVERB_Reset", 0, 1, regverbs::enum_reset),
    stdcall("IEnumOLEVERB_Clone", 0, 2, regverbs::enum_clone),
    stdcall("OleDuplicateData", 186, 3, medium::ole_duplicate_data),
    stdcall("WriteFmtUserTypeStg", 263, 3, usertype::write_fmt_user_type_stg),
    stdcall("ReadFmtUserTypeStg", 224, 3, usertype::read_fmt_user_type_stg),
    stdcall("DoDragDrop", 101, 4, dragdrop::do_drag_drop),
    stdcall("CreateDataCache", 87, 4, create_data_cache),
];

/// OleFlushClipboard(): S_OK. The built-in OLE32 has no OleSetClipboard,
/// so no data object is on the clipboard to render and release, and
/// Windows answers S_OK then.
fn ole_flush_clipboard(_cpu: &mut Cpu, _args: &[u32]) -> Option<u32> {
    Some(S_OK)
}

/// OleIsCurrentClipboard(object): S_FALSE, since no data object of the
/// program's is on the clipboard (see `ole_flush_clipboard`).
fn ole_is_current_clipboard(_cpu: &mut Cpu, _args: &[u32]) -> Option<u32> {
    Some(com::S_FALSE)
}

/// CreateDataCache(outer, clsid, iid, out): a stand-in. There is no data
/// cache here, so it gives no object and E_OUTOFMEMORY, as when Windows
/// has no memory for one.
fn create_data_cache(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    super::log_stand_in(cpu, "OLE32.DLL", "CreateDataCache", "makes no cache and fails");
    com::write_out(cpu, args[3], 0);
    Some(E_OUTOFMEMORY)
}

/// The vtables, by their places in this list.
static VTABLES: &[Vtable] = &[
    Vtable {
        name: "IClassFactory",
        methods: &[
            "IClassFactory_QueryInterface",
            "IClassFactory_AddRef",
            "IClassFactory_Release",
            "IClassFactory_CreateInstance",
            "IClassFactory_LockServer",
        ],
    },
    Vtable {
        name: "IMalloc",
        methods: &[
            "IMalloc_QueryInterface",
            "IMalloc_AddRef",
            "IMalloc_Release",
            "IMalloc_Alloc",
            "IMalloc_Realloc",
            "IMalloc_Free",
            "IMalloc_GetSize",
            "IMalloc_DidAlloc",
            "IMalloc_HeapMinimize",
        ],
    },
    Vtable {
        name: "IStream",
        methods: &[
            "IStream_QueryInterface",
            "IStream_AddRef",
            "IStream_Release",
            "IStream_Read",
            "IStream_Write",
            "IStream_Seek",
            "IStream_SetSize",
            "IStream_CopyTo",
            "IStream_Commit",
            "IStream_Revert",
            "IStream_LockRegion",
            "IStream_UnlockRegion",
            "IStream_Stat",
            "IStream_Clone",
        ],
    },
    Vtable {
        name: "ILockBytes",
        methods: &[
            "IStream_QueryInterface",
            "IStream_AddRef",
            "IStream_Release",
            "ILockBytes_ReadAt",
            "ILockBytes_WriteAt",
            "ILockBytes_Flush",
            "ILockBytes_SetSize",
            "IStream_LockRegion",
            "IStream_UnlockRegion",
            "IStream_Stat",
        ],
    },
    Vtable {
        name: "IStorage",
        methods: &[
            "IStorage_QueryInterface",
            "IStorage_AddRef",
            "IStorage_Release",
            "IStorage_CreateStream",
            "IStorage_OpenStream",
            "IStorage_CreateStorage",
            "IStorage_OpenStorage",
            "IStorage_CopyTo",
            "IStorage_MoveElementTo",
            "IStorage_Commit",
            "IStorage_Revert",
            "IStorage_EnumElements",
            "IStorage_DestroyElement",
            "IStorage_RenameElement",
            "IStorage_SetElementTimes",
            "IStorage_SetClass",
            "IStorage_SetStateBits",
            "IStorage_Stat",
        ],
    },
    Vtable {
        name: "IStorageStream",
        methods: &[
            "IStorageStream_QueryInterface",
            "IStorageStream_AddRef",
            "IStorageStream_Release",
            "IStorageStream_Read",
            "IStorageStream_Write",
            "IStorageStream_Seek",
            "IStorageStream_SetSize",
            "IStorageStream_CopyTo",
            "IStorageStream_Commit",
            "IStorageStream_Revert",
            "IStorageStream_LockRegion",
            "IStorageStream_UnlockRegion",
            "IStorageStream_Stat",
            "IStorageStream_Clone",
        ],
    },
    Vtable {
        name: "IEnumSTATSTG",
        methods: &[
            "IEnumSTATSTG_QueryInterface",
            "IEnumSTATSTG_AddRef",
            "IEnumSTATSTG_Release",
            "IEnumSTATSTG_Next",
            "IEnumSTATSTG_Skip",
            "IEnumSTATSTG_Reset",
            "IEnumSTATSTG_Clone",
        ],
    },
    Vtable {
        name: "IMoniker",
        methods: &[
            "IMoniker_QueryInterface",
            "IMoniker_AddRef",
            "IMoniker_Release",
            "IMoniker_GetClassID",
            "IMoniker_IsDirty",
            "IMoniker_Load",
            "IMoniker_Save",
            "IMoniker_GetSizeMax",
            "IMoniker_BindToObject",
            "IMoniker_BindToStorage",
            "IMoniker_Reduce",
            "IMoniker_ComposeWith",
            "IMoniker_Enum",
            "IMoniker_IsEqual",
            "IMoniker_Hash",
            "IMoniker_IsRunning",
            "IMoniker_GetTimeOfLastChange",
            "IMoniker_Inverse",
            "IMoniker_CommonPrefixWith",
            "IMoniker_RelativePathTo",
            "IMoniker_GetDisplayName",
            "IMoniker_ParseDisplayName",
            "IMoniker_IsSystemMoniker",
        ],
    },
    Vtable {
        name: "IRunningObjectTable",
        methods: &[
            "IRunningObjectTable_QueryInterface",
            "IRunningObjectTable_AddRef",
            "IRunningObjectTable_Release",
            "IRunningObjectTable_Register",
            "IRunningObjectTable_Revoke",
            "IRunningObjectTable_IsRunning",
            "IRunningObjectTable_GetObject",
            "IRunningObjectTable_NoteChangeTime",
            "IRunningObjectTable_GetTimeOfLastChange",
            "IRunningObjectTable_EnumRunning",
        ],
    },
    Vtable {
        name: "IOleAdviseHolder",
        methods: &[
            "IOleAdviseHolder_QueryInterface",
            "IOleAdviseHolder_AddRef",
            "IOleAdviseHolder_Release",
            "IOleAdviseHolder_Advise",
            "IOleAdviseHolder_Unadvise",
            "IOleAdviseHolder_EnumAdvise",
            "IOleAdviseHolder_SendOnRename",
            "IOleAdviseHolder_SendOnSave",
            "IOleAdviseHolder_SendOnClose",
        ],
    },
    Vtable {
        name: "IBindCtx",
        methods: &[
            "IBindCtx_QueryInterface",
            "IBindCtx_AddRef",
            "IBindCtx_Release",
            "IBindCtx_RegisterObjectBound",
            "IBindCtx_RevokeObjectBound",
            "IBindCtx_ReleaseBoundObjects",
            "IBindCtx_SetBindOptions",
            "IBindCtx_GetBindOptions",
            "IBindCtx_GetRunningObjectTable",
            "IBindCtx_RegisterObjectParam",
            "IBindCtx_GetObjectParam",
            "IBindCtx_EnumObjectParam",
            "IBindCtx_RevokeObjectParam",
        ],
    },
    Vtable {
        name: "IDataAdviseHolder",
        methods: &[
            "IDataAdviseHolder_QueryInterface",
            "IDataAdviseHolder_AddRef",
            "IDataAdviseHolder_Release",
            "IDataAdviseHolder_Advise",
            "IDataAdviseHolder_Unadvise",
            "IDataAdviseHolder_EnumAdvise",
            "IDataAdviseHolder_SendOnDataChange",
        ],
    },
    Vtable {
        name: "IEnumSTATDATA",
        methods: &[
            "IEnumSTATDATA_QueryInterface",
            "IEnumSTATDATA_AddRef",
            "IEnumSTATDATA_Release",
            "IEnumSTATDATA_Next",
            "IEnumSTATDATA_Skip",
            "IEnumSTATDATA_Reset",
            "IEnumSTATDATA_Clone",
        ],
    },
    Vtable {
        name: "IEnumOLEVERB",
        methods: &[
            "IEnumOLEVERB_QueryInterface",
            "IEnumOLEVERB_AddRef",
            "IEnumOLEVERB_Release",
            "IEnumOLEVERB_Next",
            "IEnumOLEVERB_Skip",
            "IEnumOLEVERB_Reset",
            "IEnumOLEVERB_Clone",
        ],
    },
];
const CLASS_FACTORY: usize = 0;
const MALLOC: usize = 1;

const IID_IMALLOC: Guid = Guid::new(2, 0, 0, [0xC0, 0, 0, 0, 0, 0, 0, 0x46]);

/// OLE32's state: the system's, kept per thread and process.
#[derive(Clone, Debug, Default)]
pub struct State {
    /// The apartments, registered class objects and proxy/stub classes.
    com: compobj::Com,
    /// Each process's task allocator, once it has one: (process id,
    /// address).
    mallocs: Vec<(u32, u32)>,
    /// The streams and byte arrays on global memory, by their ids.
    globals: Vec<Option<stream::Global>>,
    /// The objects other processes hold and the proxies of them.
    rpc: Added<rpc::Rpc>,
    /// The docfiles open and the objects of them.
    storage: Added<storage::Storages>,
    /// The processes that called OleInitialize and the drop targets
    /// registered.
    drag_drop: Since<DROP_TARGETS, dragdrop::DropTargets>,
    /// The Running Object Table.
    rot: Since<ROT_SAVED, moniker::Rot>,
}

/// The W32 section's version that added local servers' state: a state
/// saved by an older rust-dos has none.
pub const LOCAL_SERVERS: u16 = 77;

/// State OLE32 has had since `LOCAL_SERVERS`.
pub type Added<T> = crate::savestate::Since<LOCAL_SERVERS, T>;

/// The W32 section's version that added drag and drop's state.
pub const DROP_TARGETS: u16 = 82;

/// The W32 section's version that added the Running Object Table.
pub const ROT_SAVED: u16 = 110;

fn state(cpu: &mut Cpu) -> &mut State {
    &mut cpu.bus.win32.ole
}

fn dll_index() -> usize {
    super::stubs::DLLS
        .iter()
        .position(|d| d.name == DLL.name)
        .expect("OLE32 is a built-in DLL")
}

/// The place of the vtable `name` in `VTABLES`.
fn vtable(name: &str) -> usize {
    VTABLES
        .iter()
        .position(|v| v.name == name)
        .expect("a vtable of OLE32's")
}

/// A process ended: its threads' initializations and its allocator go.
pub fn process_ended(cpu: &mut Cpu, pid: u32, tids: &[u32]) {
    let ole = state(cpu);
    ole.mallocs.retain(|&(p, _)| p != pid);
    compobj::process_ended(cpu, pid, tids);
    stream::process_ended(cpu, pid);
    rpc::process_ended(cpu, pid);
    storage::process_ended(cpu, pid);
    dragdrop::process_ended(cpu, pid);
    moniker::process_ended(cpu, pid);
}

/// The address of OLE32's function `name`.
fn address_of(name: &str) -> u32 {
    let index = APIS
        .iter()
        .position(|a| a.name == name)
        .unwrap_or_else(|| panic!("OLE32 has no {}", name));
    super::stubs::stub_address(dll_index(), index)
}

fn nothing(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(S_OK)
}

/// Where the objects of the class at `clsid` come from, for the context
/// `context`; or the HRESULT to fail with.
fn class_for(cpu: &mut Cpu, clsid: u32, context: u32) -> Result<compobj::Source, u32> {
    let clsid = Guid::read(cpu, clsid).ok_or(E_INVALIDARG)?;
    if !compobj::initialized(cpu) {
        return Err(CO_E_NOTINITIALIZED);
    }
    compobj::source(cpu, &clsid, context).ok_or(REGDB_E_CLASSNOTREG)
}

/// CoCreateInstance(clsid, outer, context, iid, out): an object made by
/// the class's class object.
fn co_create_instance(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [clsid, outer, context, iid, out] = args[..] else {
        return Some(E_INVALIDARG);
    };
    if out == 0 {
        return Some(E_POINTER);
    }
    com::write_out(cpu, out, 0);
    let source = match class_for(cpu, clsid, context) {
        Ok(source) => source,
        Err(e) => return Some(e),
    };
    let Some(wanted) = Guid::read(cpu, iid) else {
        return Some(E_INVALIDARG);
    };
    match source {
        compobj::Source::Builtin(index) => {
            if outer != 0 {
                return Some(CLASS_E_NOAGGREGATION);
            }
            // DirectMusic's classes are apartment-threaded: a thread of
            // the multithreaded apartment gets one through a proxy, which
            // Windows 98 has only for IUnknown (REGDB_E_IIDNOTREG for the
            // others).
            if wanted != com::IID_IUNKNOWN
                && compobj::in_multithreaded_apartment(cpu)
                && com::class_at(index).is_some_and(|c| super::dmusic::is_apartment_class(&c.clsid))
            {
                return Some(0x8004_0155);
            }
            Some(create(cpu, index, &wanted, out))
        }
        compobj::Source::Registered(object) => {
            compobj::start_class(cpu, true, clsid, iid, out, outer, object)
        }
        compobj::Source::Server => compobj::start_class(cpu, true, clsid, iid, out, outer, 0),
        compobj::Source::Local => rpc::activate(cpu, true, clsid, iid, out, outer),
    }
}

/// CoGetClassObject(clsid, context, server info, iid, out): a class
/// object registered in the process, a built-in DLL's, or the one the
/// in-process server the registry names gives.
fn co_get_class_object(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [clsid, context, _, iid, out] = args[..] else {
        return Some(E_INVALIDARG);
    };
    if out == 0 {
        return Some(E_INVALIDARG);
    }
    com::write_out(cpu, out, 0);
    let source = match class_for(cpu, clsid, context) {
        Ok(source) => source,
        Err(e) => return Some(e),
    };
    let Some(wanted) = Guid::read(cpu, iid) else {
        return Some(E_INVALIDARG);
    };
    match source {
        compobj::Source::Builtin(index) => Some(new_factory(cpu, index, &wanted, out)),
        compobj::Source::Registered(object) => {
            compobj::start_class(cpu, false, clsid, iid, out, 0, object)
        }
        compobj::Source::Server => compobj::start_class(cpu, false, clsid, iid, out, 0, 0),
        compobj::Source::Local => rpc::activate(cpu, false, clsid, iid, out, 0),
    }
}

/// A DLL's DllGetClassObject(clsid, iid, out), for its classes alone: the
/// DLL `dll`, as `stubs::DLLS` names it. Needs no CoInitialize.
pub fn dll_get_class_object(cpu: &mut Cpu, dll: &str, args: &[u32]) -> u32 {
    dll_get_class_object_of(cpu, args, |class| class.dll == dll)
}

/// DllGetClassObject(clsid, iid, out) of a DLL whose classes are those
/// of `com::CLASSES` that `owns` gives.
pub fn dll_get_class_object_of(
    cpu: &mut Cpu,
    args: &[u32],
    owns: impl Fn(&com::Class) -> bool,
) -> u32 {
    let [clsid, iid, out] = args[..] else {
        return E_INVALIDARG;
    };
    if out == 0 {
        return E_POINTER;
    }
    com::write_out(cpu, out, 0);
    let (Some(clsid), Some(iid)) = (Guid::read(cpu, clsid), Guid::read(cpu, iid)) else {
        return E_INVALIDARG;
    };
    match com::find_class(&clsid) {
        Some((index, class)) if owns(class) => new_factory(cpu, index, &iid, out),
        _ => CLASS_E_CLASSNOTAVAILABLE,
    }
}

/// A class factory of the class at `index` of `com::CLASSES`, given as
/// the interface `iid` at `out`. Its block keeps its reference count
/// after the header.
pub(crate) fn new_factory(cpu: &mut Cpu, index: usize, iid: &Guid, out: u32) -> u32 {
    if *iid != IID_ICLASSFACTORY && *iid != IID_IUNKNOWN {
        return E_NOINTERFACE;
    }
    let Some(this) = com::new_interface(cpu, dll_index(), CLASS_FACTORY, index as u32, 4) else {
        return E_OUTOFMEMORY;
    };
    cpu.bus.guest_write_32(this + com::HEADER, 1);
    if !com::write_out(cpu, out, this) {
        com::free_interface(cpu, this);
        return E_POINTER;
    }
    S_OK
}

/// The class a factory `this` makes, if `this` is one.
fn factory(cpu: &mut Cpu, this: u32) -> Option<usize> {
    match com::interface_of(cpu, dll_index(), this)? {
        (CLASS_FACTORY, index) => Some(index as usize),
        _ => None,
    }
}

fn factory_query_interface(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, iid, out] = args[..] else {
        return Some(E_INVALIDARG);
    };
    if factory(cpu, this).is_none() {
        return Some(E_INVALIDARG);
    }
    match Guid::read(cpu, iid) {
        Some(g) if g == IID_ICLASSFACTORY || g == IID_IUNKNOWN => {
            factory_add_ref(cpu, &[this]);
            com::write_out(cpu, out, this);
            Some(S_OK)
        }
        _ => {
            com::write_out(cpu, out, 0);
            Some(E_NOINTERFACE)
        }
    }
}

fn factory_add_ref(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let this = args[0];
    factory(cpu, this)?;
    let refs = cpu.bus.guest_read_32(this + com::HEADER) + 1;
    cpu.bus.guest_write_32(this + com::HEADER, refs);
    Some(refs)
}

fn factory_release(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let this = args[0];
    if factory(cpu, this).is_none() {
        return Some(0);
    }
    let refs = cpu.bus.guest_read_32(this + com::HEADER).saturating_sub(1);
    cpu.bus.guest_write_32(this + com::HEADER, refs);
    if refs == 0 {
        com::free_interface(cpu, this);
    }
    Some(refs)
}

/// IClassFactory::CreateInstance(this, outer, iid, out).
fn factory_create_instance(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, outer, iid, out] = args[..] else {
        return Some(E_INVALIDARG);
    };
    let Some(index) = factory(cpu, this) else {
        return Some(E_INVALIDARG);
    };
    if out == 0 {
        return Some(E_POINTER);
    }
    // The NAT helpers' factories leave the out pointer as it was when
    // they refuse an outer object, without calling it, as Windows 98 SE's
    // DirectX 9.0c does (fixtures/probe-dpnh-win98, the third round).
    if outer != 0 && is_nat_factory(index) {
        return Some(CLASS_E_NOAGGREGATION);
    }
    com::write_out(cpu, out, 0);
    if outer != 0 {
        return Some(CLASS_E_NOAGGREGATION);
    }
    let Some(iid) = Guid::read(cpu, iid) else {
        return Some(E_INVALIDARG);
    };
    Some(create(cpu, index, &iid, out))
}

/// Whether the class at `index` of `com::CLASSES` is one of DirectPlay
/// 8's NAT helpers' (dpnet/nathelp.rs).
fn is_nat_factory(index: usize) -> bool {
    com::class_at(index).is_some_and(|c| super::dpnet::nathelp::is_nat_class(&c.clsid))
}

/// Make an object of the class at `index` of `com::CLASSES`, given as
/// the interface `iid` at `out`: the class's HRESULT.
fn create(cpu: &mut Cpu, index: usize, iid: &Guid, out: u32) -> u32 {
    // The index comes from the factory's interface, which the program
    // may have made up.
    let Some(class) = com::class_at(index) else {
        return CLASS_E_CLASSNOTAVAILABLE;
    };
    // The class's DLL, which COM loads for its objects' methods.
    if super::loader::map_builtin_named(cpu, class.dll).is_none() {
        return E_OUTOFMEMORY;
    }
    let result = (class.create)(cpu, iid, out);
    cpu.bus.log_string(&format!(
        "[W32] OLE32 makes a {} ({}): {:08X}",
        class.name, iid, result
    ));
    result
}

/// IClassFactory::LockServer(this, lock): S_OK. The NAT helpers'
/// factories give CO_E_NOTINITIALIZED in a thread that hasn't initialized
/// COM, as Windows 98 SE's DirectX 9.0c does (fixtures/probe-dpnh-win98,
/// the third round); a lock doesn't change their DllCanUnloadNow there.
fn factory_lock_server(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let nat = args
        .first()
        .and_then(|&this| factory(cpu, this))
        .is_some_and(is_nat_factory);
    if nat && !compobj::initialized(cpu) {
        return Some(CO_E_NOTINITIALIZED);
    }
    Some(S_OK)
}

/// A block of the process heap for the task allocator, or 0.
pub(crate) fn task_alloc(cpu: &mut Cpu, size: u32) -> u32 {
    super::with_process(cpu, |p, bus| p.heap.alloc(&mut p.memory, bus, size.max(1))).unwrap_or(0)
}

/// A call that frees the task allocator's block `at`, for a task to make
/// after calls into the program that read it: HeapFree on the process
/// heap, which KERNEL32 has in every process, where OLE32's
/// CoTaskMemFree is there only once a program loads OLE32.
pub(crate) fn task_free_call(cpu: &mut Cpu, at: u32) -> Vec<u32> {
    let heap = super::with_process(cpu, |p, _| p.heap.base);
    vec![super::kernel32::address_of(cpu, "HeapFree"), heap, 0, at]
}

pub(crate) fn task_free(cpu: &mut Cpu, at: u32) {
    if at != 0 {
        super::with_process(cpu, |p, bus| p.heap.free(&p.memory, bus, at));
    }
}

fn task_size(cpu: &mut Cpu, at: u32) -> Option<u32> {
    super::with_process(cpu, |p, _| p.heap.size(at))
}

/// The block `at` made `size` bytes long, moved if it has to be: its
/// address, or 0 with `at` left as it was. One with a range of its own
/// (`Heap::adopt`), as a DirectDraw surface's, can't be resized.
pub(crate) fn task_realloc(cpu: &mut Cpu, at: u32, size: u32) -> u32 {
    if at == 0 {
        return task_alloc(cpu, size);
    }
    if size == 0 {
        task_free(cpu, at);
        return 0;
    }
    let Some(old) = task_size(cpu, at) else {
        return 0;
    };
    if super::with_process(cpu, |p, _| p.heap.is_alone(at)) {
        // `task_free` would leave it, and the copy would be a second
        // block.
        return 0;
    }
    let to = task_alloc(cpu, size);
    if to != 0 {
        let mut bytes = vec![0; old.min(size) as usize];
        cpu.bus.guest_read_bytes(at, &mut bytes);
        cpu.bus.guest_write_bytes(to, &bytes);
        task_free(cpu, at);
    }
    to
}

fn co_task_mem_alloc(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(task_alloc(cpu, args[0]))
}

fn co_task_mem_realloc(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(task_realloc(cpu, args[0], args[1]))
}

fn co_task_mem_free(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    task_free(cpu, args[0]);
    Some(0)
}

/// CoGetMalloc(context, out): the process's task allocator.
pub(super) fn co_get_malloc(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [_, out] = args[..] else {
        return Some(E_INVALIDARG);
    };
    let pid = super::user32::current_pid(cpu);
    let known = state(cpu)
        .mallocs
        .iter()
        .find(|&&(p, _)| p == pid)
        .map(|&(_, at)| at);
    let at = match known {
        Some(at) => at,
        None => {
            let Some(at) = com::new_interface(cpu, dll_index(), MALLOC, 0, 0) else {
                return Some(E_OUTOFMEMORY);
            };
            state(cpu).mallocs.push((pid, at));
            at
        }
    };
    if !com::write_out(cpu, out, at) {
        return Some(E_POINTER);
    }
    Some(S_OK)
}

fn malloc_query_interface(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, iid, out] = args[..] else {
        return Some(E_INVALIDARG);
    };
    match Guid::read(cpu, iid) {
        Some(g) if g == IID_IMALLOC || g == IID_IUNKNOWN => {
            com::write_out(cpu, out, this);
            Some(S_OK)
        }
        _ => {
            com::write_out(cpu, out, 0);
            Some(E_NOINTERFACE)
        }
    }
}

/// AddRef and Release: the allocator stays while the process runs.
fn malloc_add_ref(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(1)
}

fn malloc_alloc(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(task_alloc(cpu, args[1]))
}

fn malloc_realloc(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(task_realloc(cpu, args[1], args[2]))
}

fn malloc_free(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    task_free(cpu, args[1]);
    Some(0)
}

/// GetSize: the block's size, or -1 for one that isn't the allocator's.
fn malloc_get_size(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(task_size(cpu, args[1]).unwrap_or(u32::MAX))
}

fn malloc_did_alloc(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(task_size(cpu, args[1]).is_some() as u32)
}

fn malloc_heap_minimize(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(0)
}

/// Write `text` with its 0 at `at` as UTF-16, its characters ASCII.
fn put_wide(cpu: &mut Cpu, at: u32, text: &str) {
    for (i, c) in text.bytes().chain([0]).enumerate() {
        cpu.bus.guest_write_16(at + 2 * i as u32, c as u16);
    }
}

/// CoFileTimeNow(out): the time now, in UTC, as a FILETIME. Tiberian
/// Sun's saved games are docfiles, which take their times from it.
fn co_file_time_now(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let out = args[0];
    if out == 0 || !cpu.bus.guest_probe(out, 8, true) {
        return Some(E_INVALIDARG);
    }
    let now = super::kernel32::time::file_time_now(cpu);
    cpu.bus.guest_write_32(out, now as u32);
    cpu.bus.guest_write_32(out + 4, (now >> 32) as u32);
    Some(S_OK)
}

/// StringFromGUID2(guid, buffer, characters): the characters written,
/// with the 0, or 0 if they don't fit.
fn string_from_guid2(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [guid, buffer, len] = args[..] else {
        return Some(0);
    };
    let Some(guid) = Guid::read(cpu, guid) else {
        return Some(0);
    };
    let text = guid.to_string();
    let n = text.len() as u32 + 1;
    if len < n || !cpu.bus.guest_probe(buffer, 2 * n as usize, true) {
        return Some(0);
    }
    put_wide(cpu, buffer, &text);
    Some(n)
}

/// StringFromCLSID and StringFromIID(guid, out): the string in a block
/// of the task allocator.
fn string_from_clsid(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [guid, out] = args[..] else {
        return Some(E_INVALIDARG);
    };
    let Some(guid) = Guid::read(cpu, guid) else {
        return Some(E_INVALIDARG);
    };
    let text = guid.to_string();
    let at = task_alloc(cpu, 2 * (text.len() as u32 + 1));
    if at == 0 {
        return Some(E_OUTOFMEMORY);
    }
    put_wide(cpu, at, &text);
    if !com::write_out(cpu, out, at) {
        task_free(cpu, at);
        return Some(E_POINTER);
    }
    Some(S_OK)
}

/// CO_E_CLASSSTRING: a string that isn't a GUID's.
const CO_E_CLASSSTRING: u32 = 0x8004_01F3;

/// CLSIDFromString and IIDFromString(string, out). A null string is
/// GUID_NULL.
fn clsid_from_string(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [string, out] = args[..] else {
        return Some(E_INVALIDARG);
    };
    if string == 0 {
        return Some(if com::GUID_NULL.write(cpu, out) {
            S_OK
        } else {
            E_INVALIDARG
        });
    }
    let mut text = String::new();
    for i in 0..40u32 {
        let c = cpu.bus.guest_read_16(string + 2 * i);
        if c == 0 {
            break;
        }
        text.push(char::from_u32(c as u32).unwrap_or('?'));
    }
    // Not a GUID's string: a ProgID's, as Windows takes it too.
    let Some(guid) = Guid::parse(&text).or_else(|| compobj::prog_id_class(cpu, &text)) else {
        return Some(CO_E_CLASSSTRING);
    };
    Some(if guid.write(cpu, out) {
        S_OK
    } else {
        E_INVALIDARG
    })
}

fn is_equal_guid(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let a = Guid::read(cpu, args[0]);
    let b = Guid::read(cpu, args[1]);
    Some((a.is_some() && a == b) as u32)
}

/// CoCreateGuid(out): a GUID of version 4, from the emulated clock, so
/// that runs are the same.
fn co_create_guid(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(if new_guid(cpu).write(cpu, args[0]) {
        S_OK
    } else {
        E_INVALIDARG
    })
}

/// A new random GUID (version 4), from the emulated clock and a count
/// of the GUIDs made, so that a run repeats its GUIDs.
pub(super) fn new_guid(cpu: &mut Cpu) -> Guid {
    let counter = &mut cpu.bus.win32.guids;
    *counter += 1;
    let seed = cpu.bus.clock.icount ^ (*counter as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    let mut x = seed | 1;
    let mut bytes = [0; 16];
    for b in bytes.iter_mut() {
        // xorshift64*
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        *b = (x.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 56) as u8;
    }
    bytes[7] = bytes[7] & 0x0F | 0x40;
    bytes[8] = bytes[8] & 0x3F | 0x80;
    Guid(bytes)
}

/// RPC_S_OK, RPC_S_OUT_OF_MEMORY and RPC_S_INVALID_ARG.
const RPC_S_OK: u32 = 0;
const RPC_S_OUT_OF_MEMORY: u32 = 14;
const RPC_S_INVALID_ARG: u32 = 87;

/// RPCRT4's UuidCreate(uuid): a new UUID, as CoCreateGuid makes it.
/// Windows 98 makes one from the network card's address and the time,
/// and says RPC_S_UUID_LOCAL_ONLY without a card; a random one (version
/// 4), as Windows 2000 and Wine make, is unique anywhere, so this says
/// RPC_S_OK.
pub(super) fn uuid_create(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(if new_guid(cpu).write(cpu, args[0]) {
        RPC_S_OK
    } else {
        RPC_S_INVALID_ARG
    })
}

/// RPCRT4's UuidToStringA(uuid, out): the UUID as a string in small
/// letters without braces ("6ba57c31-..."), in a block RpcStringFreeA
/// frees, at `out`. A NULL `uuid` is the nil UUID, as in Wine, the
/// way UuidFromStringA reads a NULL string.
pub(super) fn uuid_to_string_a(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [uuid, out] = args[..] else {
        return Some(RPC_S_INVALID_ARG);
    };
    let uuid = if uuid == 0 {
        com::GUID_NULL
    } else {
        let Some(uuid) = Guid::read(cpu, uuid) else {
            return Some(RPC_S_INVALID_ARG);
        };
        uuid
    };
    let text = uuid.to_string().to_ascii_lowercase();
    let text = text.trim_matches(['{', '}']);
    let at = task_alloc(cpu, text.len() as u32 + 1);
    if at == 0 {
        return Some(RPC_S_OUT_OF_MEMORY);
    }
    let mut bytes = text.as_bytes().to_vec();
    bytes.push(0);
    cpu.bus.guest_write_bytes(at, &bytes);
    if !com::write_out(cpu, out, at) {
        task_free(cpu, at);
        return Some(RPC_S_INVALID_ARG);
    }
    Some(RPC_S_OK)
}

/// RPCRT4's RpcStringFreeA(string): frees the string at the pointer
/// `string` holds, which an RPC function such as UuidToStringA made,
/// and clears the pointer.
pub(super) fn rpc_string_free_a(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if args[0] == 0 || !cpu.bus.guest_probe(args[0], 4, true) {
        return Some(RPC_S_INVALID_ARG);
    }
    let at = cpu.bus.guest_read_32(args[0]);
    task_free(cpu, at);
    cpu.bus.guest_write_32(args[0], 0);
    Some(RPC_S_OK)
}

/// RPC_S_INVALID_STRING_UUID.
const RPC_S_INVALID_STRING_UUID: u32 = 1705;

/// RPCRT4's UuidFromStringA(string, uuid): the UUID a string such as
/// UuidToStringA writes ("6ba57c31-..."), in either case and without
/// braces, at `uuid`. A NULL string is the nil UUID.
pub(super) fn uuid_from_string_a(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [string, uuid] = args[..] else {
        return Some(RPC_S_INVALID_ARG);
    };
    let parsed = if string == 0 {
        Some(com::GUID_NULL)
    } else {
        // Up to the string's NUL and no further, so that a short string
        // at the end of the memory there doesn't fault.
        let bytes = cpu.bus.guest_read_asciiz(string, 37);
        if cpu.bus.guest_faulted() {
            return None;
        }
        match bytes.len() {
            36 => std::str::from_utf8(&bytes)
                .ok()
                .and_then(|s| Guid::parse(&format!("{{{s}}}"))),
            _ => None,
        }
    };
    let Some(parsed) = parsed else {
        return Some(RPC_S_INVALID_STRING_UUID);
    };
    Some(if parsed.write(cpu, uuid) {
        RPC_S_OK
    } else {
        RPC_S_INVALID_ARG
    })
}

/// RPCRT4's UuidEqual(uuid1, uuid2, status): TRUE if the two UUIDs are
/// the same. A NULL pointer is the nil UUID. As on Windows 98 SE, RPC_S_OK
/// goes to `status` before the UUIDs are read, so a status inside one of
/// them counts, and the reads stop at the first byte that differs, or with
/// a NULL pointer at the first four bytes that aren't 0.
pub(super) fn uuid_equal(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let bus = &mut cpu.bus;
    let (first, second) = (args[0], args[1]);
    // A status that crosses into missing memory keeps its bytes.
    if !bus.guest_probe(args[2], 4, true) {
        return None;
    }
    bus.guest_write_32(args[2], RPC_S_OK);
    let equal = if first == 0 || second == 0 {
        let uuid = first | second;
        uuid == 0
            || (0..16)
                .step_by(4)
                .all(|i| bus.guest_read_32(uuid.wrapping_add(i)) == 0)
    } else {
        (0..16).all(|i| {
            bus.guest_read_8(first.wrapping_add(i)) == bus.guest_read_8(second.wrapping_add(i))
        })
    };
    (!bus.guest_faulted()).then_some(equal as u32)
}

fn co_get_current_process(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(super::user32::current_pid(cpu))
}

crate::state_fields!(State {
    com,
    mallocs,
    globals,
    rpc,
    storage,
    drag_drop,
    rot
});
