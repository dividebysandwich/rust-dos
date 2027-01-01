//! ANSI MFC42 applications with modal dialogs or a main window.
//! The application supplies its own derived objects and vtables.
//! Thiscall uses ECX and callee cleanup, so the ordinary stdcall stub
//! counts only explicit arguments.
//! See fixtures/probe-mfc42-* for the callback and layout probes.

mod archive;
mod checks;
mod dialog_init;
mod disk;
mod exceptions;
mod exchange;
mod fonts;
mod lists;
mod messages;
mod profile;
mod string_list;
mod strings;
mod targets;
mod thread;
mod windows;

use super::stubs::{self, Api, Conv, Dll, Handler, Var};
use super::task::{self, Next, Task};
use super::user32::window::{
    SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, WS_CHILD, WS_DISABLED, WS_MINIMIZE,
    WS_VISIBLE,
};
use super::{call, msvcrt, process, user32};
use crate::cpu::Cpu;

pub static DLL: Dll = Dll {
    name: "MFC42.DLL",
    base: 0xBF2E_0000,
    apis: APIS,
    vars: &[
        Var {
            name: "state",
            ordinal: 0,
            size: 8192,
        },
        window_var("CWnd_wndBottom", 6377),
        window_var("CWnd_wndNoTopMost", 6378),
        window_var("CWnd_wndTop", 6379),
        window_var("CWnd_wndTopMost", 6380),
        Var {
            name: "CDialog_messageMap",
            ordinal: 4234,
            size: 8,
        },
        Var {
            name: "CWnd_messageMap",
            ordinal: 4275,
            size: 8,
        },
        runtime_var("CButton_class", 1795),
        runtime_var("CCmdTarget_class", 1799),
        runtime_var("CObject_class", 1871),
        runtime_var("CWnd_class", 1949),
        runtime_var("CWinApp_class", 1946),
        runtime_var("CWinThread_class", 1948),
        runtime_var("CDialog_class", 1816),
        runtime_var("CDC_class", 1815),
        runtime_var("CClientDC_class", 1798),
        runtime_var("CPaintDC_class", 1899),
        runtime_var("CGdiObject_class", 1843),
        runtime_var("CPtrList_class", 1910),
        runtime_var("CObList_class", 1872),
        runtime_var("CFile_class", 1833),
        runtime_var("CMemFile_class", 1860),
        runtime_var("CSyncObject_class", 1936),
        runtime_var("CEvent_class", 1831),
        runtime_var("CMenu_class", 1862),
        runtime_var("CObArray_class", 1870),
        Var {
            name: "DiskFileTables",
            ordinal: 0,
            size: 336,
        },
        Var {
            name: "ArchiveExceptionTable",
            ordinal: 0,
            size: 304,
        },
        runtime_var("CDynLinkLibrary_class", 1828),
        Var {
            name: "DynLinkData",
            ordinal: 0,
            size: 128,
        },
        runtime_var("CUIntArray_class", 1943),
        runtime_var("CBrush_class", 1794),
        // The map. The room after it held its entries before there were
        // more.
        Var {
            name: "CWinApp_messageMap",
            ordinal: 4274,
            size: 56,
        },
        runtime_var("CException_class", 1832),
        runtime_var("CFileException_class", 1835),
        // The longest name needs more room than runtime_var gives.
        Var {
            name: "CArchiveException_class",
            ordinal: 1789,
            size: 48,
        },
        Var {
            name: "ExceptionTables",
            ordinal: 0,
            size: 84,
        },
        Var {
            name: "CFileTable",
            ordinal: 0,
            size: 92,
        },
        runtime_var("CBitmap_class", 1792),
        runtime_var("CCheckListBox_class", 1797),
        runtime_var("CComboBox_class", 1802),
        runtime_var("CEdit_class", 1829),
        runtime_var("CFont_class", 1838),
        runtime_var("CListBox_class", 1847),
        runtime_var("CListCtrl_class", 1848),
        runtime_var("CPalette_class", 1900),
        runtime_var("CRichEditCtrl_class", 1916),
        runtime_var("CScrollBar_class", 1919),
        runtime_var("CSpinButtonCtrl_class", 1927),
        runtime_var("CStatic_class", 1929),
        Var {
            name: "TargetMaps",
            ordinal: 0,
            size: targets::MAPS_SIZE,
        },
        Var {
            name: "CCmdTargetTable",
            ordinal: 0,
            size: 88,
        },
        runtime_var("CImageList_class", 1846),
        Var {
            name: "CListCtrl_messageMap",
            ordinal: 4243,
            size: 8,
        },
        Var {
            name: "ListTables",
            ordinal: 0,
            size: lists::TABLES_SIZE,
        },
        // The map's entries, which outgrew the room after it.
        Var {
            name: "CWinApp_entries",
            ordinal: 0,
            size: 96,
        },
        Var {
            name: "CCheckListBox_messageMap",
            ordinal: 4225,
            size: 8,
        },
        Var {
            name: "CCheckListBox_entries",
            ordinal: 0,
            size: checks::ENTRIES,
        },
        // Its name is too long for runtime_var.
        Var {
            name: "CCriticalSection_class",
            ordinal: 1804,
            size: 48,
        },
        runtime_var("CPen_class", 1901),
        runtime_var("CRgn_class", 1914),
        runtime_var("CStringList_class", 1935),
        Var {
            name: "StringListTable",
            ordinal: 0,
            size: string_list::TABLE_SIZE,
        },
    ],
    init: Some(init),
    term: None,
    vtables: &[],
    resources: None,
};

// A shared-runtime CRuntimeClass followed by its ANSI name.
const fn runtime_var(name: &'static str, ordinal: u16) -> Var {
    Var {
        name,
        ordinal,
        size: 40,
    }
}

// A class accessor is both a virtual method and, on a derived
// descriptor, a plain function with no receiver.
const fn class_api<const N: usize>(name: &'static str) -> Api {
    api(name, 0, 0, |_, _| Some(stubs::var_address(index(), N)))
}

// The same accessor, exported by ordinal.
const fn class_method<const N: usize>(name: &'static str, ordinal: u16) -> Api {
    api(name, ordinal, 0, |_, _| {
        Some(stubs::var_address(index(), N))
    })
}

const fn window_var(name: &'static str, ordinal: u16) -> Var {
    Var {
        name,
        ordinal,
        size: 64,
    }
}

// CWnd::SetWindowPos takes another CWnd, even when the caller
// selects a special z-order handle. These are objects exported by
// ordinal, available before any CWnd constructor is called. See
// fixtures/probe-mfc42-controls.
fn init(bus: &mut crate::bus::Bus, process: &mut super::Process) -> Option<()> {
    use super::user32::window::{HWND_BOTTOM, HWND_NOTOPMOST, HWND_TOP, HWND_TOPMOST};

    let table = state() + WINDOW_TABLE;
    for (slot, name) in [
        (0, "CWnd_GetRuntimeClass"),
        (5, "CCmdTarget_OnCmdMsg"),
        (12, "DialogParentMap"),
        (23, "CWnd_Create"),
        (24, "CWnd_DestroyWindow"),
        (32, "CWnd_OnCommand"),
        (38, "CWnd_PreTranslateMessage"),
        (40, "CWnd_WindowProc"),
        (43, "CWnd_PostNcDestroy"),
        (44, "CWnd_OnChildNotify"),
    ] {
        let api = APIS.iter().position(|a| a.name == name)?;
        let handler = super::stub_tables::address_for_new(bus, index(), api);
        process.memory.write_32(bus, table + slot * 4, handler)?;
    }
    let methods = targets::METHODS
        .iter()
        .chain(targets::WINDOW_METHODS)
        .chain(&windows::CWND_SLOTS);
    for &(slot, name) in methods {
        let api = APIS.iter().position(|a| a.name == name)?;
        let handler = super::stub_tables::address_for_new(bus, index(), api);
        process.memory.write_32(bus, table + slot * 4, handler)?;
    }
    let order = [HWND_BOTTOM, HWND_NOTOPMOST, HWND_TOP, HWND_TOPMOST];
    for (i, handle) in order.into_iter().enumerate() {
        let object = stubs::var_address(index(), 1 + i);
        process.memory.write_32(bus, object, table)?;
        for (offset, field) in targets::fields() {
            process.memory.write_32(bus, object + offset, field)?;
        }
        process.memory.write_32(bus, object + 32, handle)?;
    }
    // A derived dialog can import the map directly, without calling
    // GetMessageMap on a stock dialog first.
    let map = stubs::var_address(index(), 5);
    let resolve = |bus: &crate::bus::Bus, name: &str| {
        let api = APIS.iter().position(|a| a.name == name)?;
        Some(super::stub_tables::address_for_new(bus, index(), api))
    };
    let target = resolve(bus, "DialogTargetMap")?;
    let window_type = resolve(bus, "CWnd_GetRuntimeClass")?;
    let target_type = resolve(bus, "TargetClass")?;
    let object_type = resolve(bus, "ObjectClass")?;
    let end_type = resolve(bus, "DialogEndMap")?;
    let factory = resolve(bus, "CreateCWnd")?;
    let parent = resolve(bus, "DialogParentMap")?;
    let ok = resolve(bus, "DialogOkCommand")?;
    let cancel = resolve(bus, "DialogCancelCommand")?;
    let exit = resolve(bus, "CWinApp_OnAppExit")?;
    // The exported descriptors are compared by address, even for
    // base classes. The accessors are called without an object.
    // See fixtures/probe-mfc42-hierarchy.
    let descriptors = [
        (7, "CButton", 64, window_type, 0),
        (8, "CCmdTarget", 32, object_type, 0),
        (9, "CObject", 4, end_type, 0),
        (10, "CWnd", 64, target_type, factory),
        (11, "CWinApp", 196, resolve(bus, "ThreadClass")?, 0),
        (12, "CWinThread", 108, target_type, 0),
        (13, "CDialog", 96, window_type, 0),
        (14, "CDC", 16, object_type, resolve(bus, "CreateCDC")?),
        (15, "CClientDC", 20, resolve(bus, "DCClass")?, 0),
        (16, "CPaintDC", 84, resolve(bus, "DCClass")?, 0),
        (17, "CGdiObject", 8, object_type, resolve(bus, "CreateGDI")?),
        (18, "CPtrList", 28, object_type, 0),
        (19, "CObList", 28, object_type, resolve(bus, "CreateObList")?),
        (20, "CFile", 16, object_type, 0),
        (21, "CMemFile", 40, resolve(bus, "FileClass")?, 0),
        (22, "CSyncObject", 8, object_type, 0),
        (23, "CEvent", 8, resolve(bus, "SyncObjectClass")?, 0),
        (24, "CMenu", 8, object_type, resolve(bus, "CreateMenuObject")?),
        (25, "CObArray", 20, object_type, resolve(bus, "CreateCObArray")?),
        (28, "CDynLinkLibrary", 64, target_type, 0),
        (30, "CUIntArray", 20, object_type, 0),
        (31, "CBrush", 8, resolve(bus, "GdiClass")?, 0),
        (33, "CException", 8, object_type, 0),
        (34, "CFileException", 20, resolve(bus, "ExceptionClass")?, 0),
        (35, "CArchiveException", 16, resolve(bus, "ExceptionClass")?, 0),
        (38, "CBitmap", 8, resolve(bus, "GdiClass")?, 0),
        (39, "CCheckListBox", 72, resolve(bus, "ListBoxClass")?, 0),
        (40, "CComboBox", 64, window_type, 0),
        (41, "CEdit", 64, window_type, 0),
        (42, "CFont", 8, resolve(bus, "GdiClass")?, 0),
        (43, "CListBox", 64, window_type, 0),
        (44, "CListCtrl", 64, window_type, 0),
        (45, "CPalette", 8, resolve(bus, "GdiClass")?, 0),
        (46, "CRichEditCtrl", 64, window_type, 0),
        (47, "CScrollBar", 64, window_type, 0),
        (48, "CSpinButtonCtrl", 64, window_type, 0),
        (49, "CStatic", 64, window_type, 0),
        (52, "CImageList", 8, object_type, resolve(bus, "CreateImageList")?),
        (58, "CCriticalSection", 32, resolve(bus, "SyncObjectClass")?, 0),
        (59, "CPen", 8, resolve(bus, "GdiClass")?, 0),
        (60, "CRgn", 8, resolve(bus, "GdiClass")?, 0),
        (61, "CStringList", 28, object_type, resolve(bus, "CreateCStringList")?),
    ];
    let library_methods = [
        (0, resolve(bus, "DynLinkClass")?),
        (5, resolve(bus, "CCmdTarget_OnCmdMsg")?),
        (12, target),
    ];
    targets::init_maps(bus, process, end_type)?;
    process.memory.write_32(bus, map, parent)?;
    process.memory.write_32(bus, map + 4, state() + 0x848)?;
    for (i, word) in dialog_entries(ok, cancel).into_iter().enumerate() {
        process
            .memory
            .write_32(bus, state() + 0x848 + i as u32 * 4, word)?;
    }
    process.memory.write_32(bus, state() + 0x838, map)?;
    // Derived windows can import the parent map before the first
    // window is constructed. See fixtures/probe-mfc42-types.
    let wnd = stubs::var_address(index(), 6);
    process.memory.write_32(bus, wnd, target)?;
    process.memory.write_32(bus, wnd + 4, state() + 0x878)?;
    process.memory.write_32(bus, state() + 0x834, wnd)?;
    let app = app_map();
    let list = stubs::var_address(index(), 55);
    let update = resolve(bus, "CWinApp_OnUpdateRecentFileMenu")?;
    let open = resolve(bus, "CWinApp_OnOpenRecentFile")?;
    // The recent files have the IDs E110h to E11Fh.
    let entries = [
        [WM_COMMAND, 0, ID_APP_EXIT, ID_APP_EXIT, 12, exit],
        [WM_COMMAND, messages::UPDATE_CODE, 0xe110, 0xe110, 44, update],
        [WM_COMMAND, 0, 0xe110, 0xe11f, 2, open],
    ];
    process.memory.write_32(bus, app, target)?;
    process.memory.write_32(bus, app + 4, list)?;
    for (i, word) in entries.into_iter().flatten().enumerate() {
        process.memory.write_32(bus, list + i as u32 * 4, word)?;
    }
    // CWnd's map comes next: CListBox's has no entries.
    let map = stubs::var_address(index(), 56);
    let list = stubs::var_address(index(), 57);
    process.memory.write_32(bus, map, parent)?;
    process.memory.write_32(bus, map + 4, list)?;
    for (i, (msg, signature, name)) in checks::HANDLERS.into_iter().enumerate() {
        let entry = list + i as u32 * 24;
        let handler = resolve(bus, name)?;
        for (offset, word) in [(0, msg), (16, signature), (20, handler)] {
            process.memory.write_32(bus, entry + offset, word)?;
        }
    }
    // The default module starts with MFC itself as the last library.
    // Keep only the serial classes we implement, in their observed
    // order. See fixtures/probe-mfc42-dynlink and
    // fixtures/probe-mfc42-string-list.
    let table = library_table();
    let system = table + 64;
    let strings = stubs::var_address(index(), 61);
    let list = stubs::var_address(index(), 19);
    let array = stubs::var_address(index(), 25);
    for (slot, handler) in library_methods {
        process.memory.write_32(bus, table + slot * 4, handler)?;
    }
    process.memory.write_32(bus, strings + 20, list)?;
    process.memory.write_32(bus, list + 20, array)?;
    let fields = library_fields(DLL.base, DLL.base, strings, 0, 1, 0);
    for (i, word) in fields.into_iter().enumerate() {
        process.memory.write_32(bus, system + i as u32 * 4, word)?;
    }
    process.memory.write_32(bus, state() + LIBRARY_HEAD, system)?;
    process.memory.write_32(bus, state() + LIBRARY_HEAD + 4, 60)?;
    for (index_in_dll, name, size, base, create) in descriptors {
        let class = stubs::var_address(index(), index_in_dll);
        let text = class + 24;
        process.memory.write(bus, text, name.as_bytes())?;
        let schema = match name {
            "CObList" | "CObArray" | "CStringList" => 0,
            _ => 0xffff,
        };
        for (i, field) in [text, size, schema, create, base].into_iter().enumerate() {
            process.memory.write_32(bus, class + i as u32 * 4, field)?;
        }
    }
    lists::init(bus, process)
}

const fn api(name: &'static str, ordinal: u16, args: u8, handler: Handler) -> Api {
    Api {
        name,
        ordinal,
        args,
        handler,
        conv: Conv::Stdcall,
    }
}

static APIS: &[Api] = &[
    api("AfxGetModuleState", 1168, 0, module_state),
    api("AfxFindResourceHandle", 1146, 2, find_resource_handle),
    api("CWinApp_ctor", 561, 1, app_ctor),
    api("CWinApp_dtor", 815, 0, app_dtor),
    api("AfxWinMain", 1576, 4, win_main),
    api("CDialog_ctor", 324, 2, dialog_ctor),
    api("CDialog_dtor", 641, 0, dialog_dtor),
    api("CWnd_ctor", 567, 0, window_ctor),
    api("CWnd_dtor", 692, 0, window_dtor),
    api("CDialog_DoModal", 2514, 0, modal),
    api("CDialog_OnInitDialog", 4710, 0, dialog_init::on_init_dialog),
    api("CDialog_OnOK", 4853, 0, on_ok),
    api("CDialog_OnCancel", 4376, 0, on_cancel),
    api("DDX_Control", 2302, 3, control),
    api("CMenu_FromHandle", 2863, 1, menu),
    api("CListBox_GetText", 3803, 2, list_text),
    api("CString_ctor", 540, 0, string_ctor),
    api("CString_dtor", 800, 0, string_dtor),
    api("CString_assign", 860, 1, string_assign),
    api("CString_LoadString", 4160, 1, load_string),
    Api {
        conv: Conv::Cdecl,
        ..api("operator_new", 823, 1, operator_new)
    },
    Api {
        conv: Conv::Cdecl,
        ..api("operator_delete", 825, 1, msvcrt::startup::free)
    },
    api("CWinApp_Enable3dControls", 2621, 0, enable_controls),
    api("DialogProc", 0, 4, dialog_proc),
    api("CWinApp_InitApplication", 3922, 0, init_application),
    api("CWinApp_ExitInstance", 2725, 0, exit_instance),
    api("CWnd_WindowProc", 6374, 3, window_proc),
    api("ControlProc", 0, 4, control_proc),
    api("CDataExchange_Fail", 2737, 0, exchange::fail),
    api("CPtrList_ctor", 501, 1, ptr_list),
    api("CPtrList_dtor", 773, 0, drop_list),
    api("CSyncObject_ctor", 543, 1, sync_object),
    api("CSyncObject_dtor", 803, 0, drop_sync),
    api("CString_from_text", 537, 1, string_from_text),
    api("CString_copy", 535, 1, string_copy),
    api("CString_share", 858, 1, string_share),
    api("CString_MakeLower", 4202, 0, string_lower),
    api("CString_Find", 2764, 1, string_find),
    api("CString_Left", 4129, 2, string_left),
    api("CString_Mid", 4277, 2, string_mid),
    api("CString_concat", 924, 3, string_concat),
    api("CTime_GetCurrentTime", 3811, 1, current_time),
    api("CTime_Format", 2820, 2, format_time),
    api("CWinApp_SetRegistryKey", 6117, 1, profile::set_registry_key),
    api("CWinApp_GetProfileInt", 3521, 3, profile::get_int),
    api("AfxRegisterWndClass", 1233, 4, register_class),
    api("CWnd_CreateRect", 6442, 8, create_rect),
    api("CWnd_CreateEx", 2152, 11, create_window),
    api("CWnd_Default", 2379, 0, default_message),
    api("CreationHook", 0, 3, windows::creation_hook),
    api("AttachedProc", 0, 4, attached_proc),
    api("CDC_FromHandle", 2859, 1, dc_from_handle),
    api("CWnd_FromHandle", 2864, 1, window_from_handle),
    api("CWnd_CenterWindow", 1768, 1, center),
    api("CRuntimeClass_CreateObject", 2233, 0, create_object),
    api("CWnd_SubclassWindow", 6242, 1, subclass),
    api("CWnd_ShowWindow", 6215, 1, show_window),
    api("CClientDC_ctor", 289, 1, client_dc),
    api("CClientDC_dtor", 613, 0, drop_client_dc),
    api("CPaintDC_ctor", 470, 1, paint_dc),
    api("CPaintDC_dtor", 755, 0, drop_paint_dc),
    api("CWinApp_Run", 5714, 0, run),
    api("CWinThread_PumpMessage", 5307, 0, pump),
    api("CWinThread_PreTranslateMessage", 5289, 1, pre_translate),
    api("CWnd_PreTranslateMessage", 5290, 1, pre_translate_window),
    api("CWnd_SetWindowPos", 6197, 6, position_window),
    api("CWnd_MoveWindow", 4299, 5, move_window),
    api("CWinApp_OnIdle", 4698, 1, on_idle),
    api("CWnd_base_dtor", 818, 0, window_dtor),
    api("CWnd_UnsubclassWindow", 6320, 0, unsubclass),
    api("CWnd_DestroyWindow", 2446, 0, destroy_window),
    api("CWnd_Create", 2124, 7, create_child),
    api("CWnd_ModifyStyleEx", 4287, 3, modify_style_ex),
    api("CObList_ctor", 415, 1, object_list),
    api("CPtrList_AddHead", 998, 1, add_head),
    api("CPlex_Create", 2107, 3, plex),
    api("CPlex_FreeDataChain", 2841, 0, drop_chain),
    api("CDC_ctor", 323, 0, dc_ctor),
    api("CDC_Attach", 1640, 1, dc_attach),
    api("CDC_Detach", 2450, 0, dc_detach),
    api("CDC_SetBkMode", 5875, 1, background_mode),
    api("CGdiObject_FromHandle", 2860, 1, gdi_from_handle),
    api("CGdiObject_Attach", 1641, 1, gdi_attach),
    api("CGdiObject_DeleteObject", 2414, 0, gdi_delete),
    api("CString_GetBuffer", 2915, 1, string_buffer),
    api("CString_ReleaseBuffer", 5572, 1, release_buffer),
    api("CString_append_char", 940, 1, append_char),
    api("CString_prefix", 926, 3, string_prefix),
    api("GraphicsRuntimeClass", 0, 0, graphics_class),
    api("CreateCDC", 0, 0, |cpu, _| DC.create(cpu)),
    api("CreateTempDC", 0, 0, |cpu, _| TEMP_DC.create(cpu)),
    api("CreateTempGDI", 0, 0, |cpu, _| TEMP_OBJECT.create(cpu)),
    api("CCommandLineInfo_ctor", 296, 0, command_ctor),
    api("CCommandLineInfo_dtor", 617, 0, command_dtor),
    api("CWinApp_ParseCommandLine", 5214, 1, parse_command),
    api("CWnd_GetDlgItem", 3092, 1, dialog_item),
    api("CWnd_EnableWindow", 2642, 1, enable_window),
    api("CWnd_SetWindowText", 6199, 1, set_window_text),
    api("CWnd_CheckDlgButton", 1779, 2, check_button),
    api("CWnd_CheckRadioButton", 1783, 3, check_radio),
    api("CWnd_IsDlgButtonChecked", 4055, 1, button_checked),
    api("DialogMap", 3361, 0, dialog_map),
    // CWnd::DoDataExchange, which CDialog doesn't override.
    api("DialogExchange", 2502, 1, dialog_exchange),
    api("CCommandLineInfo_ParseParam", 5220, 3, parse_param),
    // CWnd::GetMessageMap. The name is from before it had its ordinal.
    api("DialogParentMap", 3402, 0, dialog_parent_map),
    api("DialogOkCommand", 0, 0, dialog_ok_command),
    api("DialogCancelCommand", 0, 0, dialog_cancel_command),
    api("DialogTargetMap", 0, 0, dialog_target_map),
    api("DialogEndMap", 0, 0, |_, _| Some(0)),
    api("CWinApp_GetProfileString", 3522, 4, profile::get_string),
    api("CSingleLock_ctor", 521, 2, single_lock),
    api("CSingleLock_Lock", 4167, 1, lock),
    api("CSingleLock_Unlock", 6307, 0, unlock),
    api("CEvent_ctor", 348, 4, event),
    api("CEvent_dtor", 663, 0, drop_sync),
    api("EventWait", 0, 1, event_wait),
    api("EventRelease", 0, 0, event_release),
    api("AfxBeginThread", 1105, 6, begin_thread),
    api("ThreadEntry", 0, 1, thread_entry),
    api("DeleteCDC", 0, 1, delete_dc_wrapper),
    api("CDC_SelectFont", 5789, 1, select_graphics_object),
    api("CDC_SetBkColor", 5873, 1, |cpu, args| {
        change_attribute(cpu, args[0], super::gdi32::dc::set_bk_color)
    }),
    api("CDC_SetTextColor", 6172, 1, |cpu, args| {
        change_attribute(cpu, args[0], super::gdi32::dc::set_text_color)
    }),
    Api {
        conv: Conv::Cdecl,
        ..api("AfxEnableControlContainer", 1134, 1, enable_container)
    },
    api("CWnd_Attach", 1651, 1, wnd_attach),
    api("CWnd_Detach", 2463, 0, wnd_detach),
    api("CWnd_SetFocus", 5981, 0, set_focus),
    api("CWnd_GetStyle", 3797, 0, get_style),
    api("CWnd_GetWindowText", 3874, 1, window_text),
    api("CWnd_OnDestroy", 6453, 0, default_message),
    api("CCmdTarget_OnCmdMsg", 4424, 4, on_cmd_msg),
    api("CButton_dtor", 609, 0, window_dtor),
    api("CObject_IsKindOf", 4083, 1, is_kind_of),
    api("CDC_TextOut", 0, 4, text_out),
    api("CDC_SelectPen", 5788, 1, select_graphics_object),
    api("CDC_MoveTo", 4297, 3, move_to),
    api("CDC_LineTo", 4133, 2, line_to),
    api("CDC_SetTextAlign", 6170, 1, set_text_align),
    api("CWnd_GetRuntimeClass", 3742, 0, |_, _| {
        Some(stubs::var_address(index(), 10))
    }),
    api("TargetClass", 0, 0, |_, _| {
        Some(stubs::var_address(index(), 8))
    }),
    api("ObjectClass", 3663, 0, |_, _| {
        Some(stubs::var_address(index(), 9))
    }),
    api("CreateCWnd", 0, 0, |cpu, _| {
        let obj = msvcrt::heap_alloc(cpu, 64)?;
        init_window(cpu, obj);
        Some(obj)
    }),
    api("CObList_AddHead", 996, 1, add_head),
    api("CObList_dtor", 715, 0, drop_list),
    api("CString_repeat", 536, 2, string_repeat),
    api("CString_join", 922, 3, |cpu, args| {
        join(cpu, args, Part::String, Part::String)
    }),
    api("CString_join_char", 923, 3, |cpu, args| {
        join(cpu, args, Part::String, Part::Char)
    }),
    api("CString_char_join", 925, 3, |cpu, args| {
        join(cpu, args, Part::Char, Part::String)
    }),
    api("CString_append", 939, 1, append_string),
    api("CDC_DrawText", 0, 4, draw_text),
    api("CObList_RemoveAll", 5597, 0, remove_all),
    api("CMemFile_ctor", 403, 1, archive::mem_file),
    api("CMemFile_Detach", 2454, 0, archive::detach),
    api("CMemFile_dtor", 703, 0, archive::drop_file),
    api("CFile_GetLength", 3318, 0, archive::length),
    api("CArchive_ctor", 273, 4, archive::archive),
    api("CArchive_Flush", 2801, 0, archive::flush),
    api("CArchive_Close", 1969, 0, archive::close),
    api("CArchive_dtor", 603, 0, archive::drop_archive),
    api("CArchive_WriteString", 882, 2, archive::write_string),
    Api {
        conv: Conv::Cdecl,
        ..api("CString_Format", 2818, 2, string_format)
    },
    api("CString_append_text", 941, 1, append_text),
    api("CreateMenuObject", 0, 0, |cpu, _| {
        let obj = msvcrt::heap_alloc(cpu, 8)?;
        let class = address(cpu, "MenuClass");
        put(cpu, state() + 0x11f0, class);
        put(cpu, obj, state() + 0x11f0);
        put(cpu, obj + 4, 0);
        Some(obj)
    }),
    api("TempMenuClass", 0, 0, |_, _| Some(state() + 0x12c0)),
    api("CreateTempMenu", 0, 0, |cpu, _| {
        let obj = msvcrt::heap_alloc(cpu, 8)?;
        init_temp_menu(cpu, obj, 0);
        Some(obj)
    }),
    api("CreateGDI", 0, 0, create_gdi),
    api("CreateObList", 0, 0, create_list),
    class_method::<11>("AppClass", 3738),
    class_api::<12>("ThreadClass"),
    class_method::<13>("DialogClass", 3597),
    class_api::<14>("DCClass"),
    class_api::<15>("ClientDCClass"),
    class_api::<16>("PaintDCClass"),
    class_method::<17>("GdiClass", 3626),
    class_method::<18>("PtrListClass", 3702),
    class_api::<19>("ObListClass"),
    Api {
        ordinal: 3614,
        ..class_api::<20>("FileClass")
    },
    class_api::<21>("MemFileClass"),
    class_api::<22>("SyncObjectClass"),
    class_api::<23>("EventClass"),
    class_api::<24>("MenuClass"),
    api("CObArray_ctor", 414, 0, |cpu, _| init_array(cpu, cpu.ecx())),
    api("CObArray_dtor", 713, 0, |cpu, _| drop_array(cpu, false)),
    class_api::<25>("CObArrayClass"),
    api("CreateCObArray", 0, 0, |cpu, _| {
        let obj = operator_new(cpu, &[20])?;
        if obj == 0 {
            return Some(0);
        }
        init_array(cpu, obj)
    }),
    api("DeleteCObArray", 0, 1, |cpu, args| drop_array(cpu, args[0] & 1 != 0)),
    api("AFX_CLASSINIT_ctor", 266, 1, register_runtime_class),
    api("AfxInitExtensionModule", 1182, 2, init_extension),
    api("CFile_ctor", 353, 2, disk::open),
    api("CFile_dtor", 665, 0, disk::close),
    api("CFile_Close", 1979, 0, disk::close),
    api("CFile_Write", 6385, 2, disk::write),
    api("CArchive_FillBuffer", 2740, 1, disk::fill),
    api("CArchive_ReadString", 879, 2, disk::read_string),
    api("DeleteFileException", 0, 1, disk::delete_exception),
    api("CRect_DeflateRect", 2380, 4, deflate_rect),
    api("CObList_RemoveHead", 5621, 0, remove_head),
    api("CWnd_GetCurrentMessage", 3021, 0, current_message),
    api("CObList_Find", 2762, 2, find_object),
    api("CObList_RemoveAt", 5607, 1, remove_at),
    api("CDynLinkLibrary_ctor", 342, 2, construct_library),
    class_api::<28>("DynLinkClass"),
    api("CObArray_SetSize", 6141, 2, resize_array),
    api("CObArray_SetAtGrow", 5859, 2, set_at_grow),
    api("CDialog_EndDialog", 2645, 1, windows::end_dialog),
    api("AfxTermExtensionModule", 1253, 2, term_extension),
    api("CUIntArray_ctor", 559, 0, init_uint_array),
    api("CUIntArray_dtor", 812, 0, |cpu, _| drop_array(cpu, false)),
    api("CUIntArray_SetSize", 6144, 2, resize_array),
    class_api::<30>("CUIntArrayClass"),
    api("DeleteCUIntArray", 0, 1, |cpu, args| drop_array(cpu, args[0] & 1 != 0)),
    api("CDialog_Create", 2086, 2, create_dialog),
    api("ModelessProc", 0, 4, modeless_proc),
    // CDialog::OnCmdMsg. The name is from before it had its ordinal.
    api("DialogOnCmdMsg", 4425, 4, messages::dialog_on_cmd_msg),
    api("CDC_dtor", 640, 0, dc_dtor),
    api("CWnd_GetDlgCtrlID", 3089, 0, dialog_control_id),
    api("CString_FindChar", 2763, 1, string_find_char),
    api("CDC_SelectObject", 5785, 2, select_object),
    api("CRect_NormalizeRect", 4317, 0, normalize_rect),
    api("CDC_SaveDC", 5736, 0, save_dc),
    api("CDC_RestoreDC", 5678, 1, restore_dc),
    api("CBrush_ctor", 283, 1, brush_ctor),
    class_method::<31>("BrushClass", 3573),
    api("DeleteBrush", 0, 1, delete_brush),
    api("CGdiObject_Detach", 2452, 0, gdi_detach),
    api("CDC_SelectPalette", 5791, 2, select_palette),
    api("CButton_OnChildNotify", 4396, 4, button_notify),
    api("CWnd_OnChildNotify", 4407, 4, messages::child_notify),
    api("CWnd_OnCommand", 4441, 2, messages::on_command),
    api("CWnd_OnCtlColor", 4480, 3, messages::on_ctl_color),
    api("CDialog_OnCtlColor", 4476, 3, messages::on_ctl_color),
    api("CWnd_OnMeasureItem", 4774, 2, messages::on_measure_item),
    api("CComboBox_OnChildNotify", 4398, 4, messages::combo_notify),
    api("CWnd_PostNcDestroy", 5241, 0, |_, _| Some(0)),
    api("CWnd_ModifyStyle", 4284, 3, modify_style),
    api("CWnd_IsWindowEnabled", 4123, 0, is_window_enabled),
    api("CWnd_GetWindowTextBuffer", 3873, 2, window_text_buffer),
    api("CComboBox_GetLBText", 3317, 2, combo_text),
    api("CComboBox_dtor", 616, 0, window_dtor),
    api("CEdit_dtor", 656, 0, window_dtor),
    api("CSpinButtonCtrl_dtor", 793, 0, window_dtor),
    api("CStatic_dtor", 795, 0, window_dtor),
    api("CPen_ctor", 472, 3, pen_ctor),
    api("CDC_SelectBrush", 5787, 1, select_graphics_object),
    api("CDC_SelectStockObject", 5794, 1, select_stock_object),
    api("DeletePen", 0, 1, delete_brush),
    api("CWnd_OnCompareItem", 4446, 2, messages::on_compare_item),
    api("CWnd_OnDeleteItem", 4496, 2, messages::on_delete_item),
    api("CWinApp_GetMessageMap", 3401, 0, |_, _| Some(app_map())),
    api("CWinApp_OnAppExit", 4357, 0, on_app_exit),
    api("CWnd_OnChildMessage", 0, 2, messages::on_child_message),
    api("CTestCmdUI_Enable", 0, 1, messages::enable_command),
    api("CTestCmdUI_Ignore", 0, 1, |_, _| Some(0)),
    api("CListBox_VKeyToItem", 6366, 2, messages::key_to_item),
    api("CListBox_CharToItem", 1771, 2, messages::key_to_item),
    api("CWnd_UpdateData", 6334, 1, update_data),
    api("CListBox_OnChildNotify", 4401, 4, messages::list_notify),
    // Its own part, dragging, has no counterpart here yet.
    api("CDragListBox_OnChildNotify", 4399, 4, messages::list_notify),
    api("CHeaderCtrl_OnChildNotify", 4400, 4, button_notify),
    api("CListCtrl_OnChildNotify", 4402, 4, button_notify),
    api("CStatusBarCtrl_OnChildNotify", 4405, 4, button_notify),
    api("CTabCtrl_OnChildNotify", 4406, 4, button_notify),
    api("CComboBox_DrawItem", 2578, 1, |_, _| Some(0)),
    api("CComboBox_MeasureItem", 4218, 1, |_, _| Some(0)),
    api("CComboBox_CompareItem", 2023, 1, |_, _| Some(0)),
    api("CComboBox_DeleteItem", 2411, 1, |_, _| Some(0)),
    api("CListBox_DrawItem", 2581, 1, |_, _| Some(0)),
    api("CListBox_MeasureItem", 4219, 1, |_, _| Some(0)),
    api("CListBox_CompareItem", 2024, 1, |_, _| Some(0)),
    api("CListBox_DeleteItem", 2413, 1, |_, _| Some(0)),
    api("CButton_DrawItem", 2575, 1, |_, _| Some(0)),
    api("CHeaderCtrl_DrawItem", 2580, 1, |_, _| Some(0)),
    api("CListCtrl_DrawItem", 2582, 1, |_, _| Some(0)),
    api("CStatusBarCtrl_DrawItem", 2586, 1, |_, _| Some(0)),
    api("CTabCtrl_DrawItem", 2587, 1, |_, _| Some(0)),
    api("CString_Right", 5710, 2, strings::right),
    api("CString_MidCount", 4278, 3, strings::mid),
    api("CString_FindOneOf", 2784, 1, strings::find_one_of),
    Api {
        conv: Conv::Cdecl,
        ..api("CString_FormatResource", 2817, 2, strings::format_resource)
    },
    api("CUIntArray_SetAtGrow", 5862, 2, set_at_grow),
    api("AfxIsValidAddress", 1187, 3, valid_address),
    api("CException_ctor", 350, 0, exceptions::construct),
    class_api::<33>("ExceptionClass"),
    class_method::<34>("FileExceptionClass", 3616),
    class_api::<35>("ArchiveExceptionClass"),
    api("ObjectSerialize", 0, 1, |_, _| Some(0)),
    api("ObjectAssertValid", 0, 0, |_, _| Some(0)),
    api("CException_GetErrorMessage", 0, 3, exceptions::no_message),
    api("CFileException_GetErrorMessage", 3127, 3, exceptions::file_message),
    api("CArchiveException_GetErrorMessage", 3123, 3, exceptions::archive_message),
    api("CException_ReportError", 5651, 2, exceptions::report),
    api("CFileException_OsErrorToException", 5208, 1, exceptions::os_error_to_exception),
    api("AfxMessageBox", 1200, 3, exceptions::message_box),
    api("CWinApp_DoMessageBox", 2512, 3, exceptions::do_message_box),
    api("CFile_default_ctor", 354, 0, disk::construct),
    api("CFile_Open", 5186, 3, disk::open_method),
    api("CFont_CreatePointFont", 2243, 3, fonts::create_point_font),
    api("DeleteCFile", 0, 1, disk::delete),
    class_method::<7>("ButtonClass", 3574),
    class_method::<38>("BitmapClass", 3571),
    class_method::<39>("CheckListBoxClass", 3577),
    class_method::<40>("ComboBoxClass", 3582),
    class_method::<41>("EditClass", 3610),
    class_method::<42>("FontClass", 3619),
    class_method::<43>("ListBoxClass", 3639),
    class_method::<44>("ListCtrlClass", 3640),
    class_method::<45>("PaletteClass", 3692),
    class_method::<46>("RichEditCtrlClass", 3708),
    class_method::<47>("ScrollBarClass", 3711),
    class_method::<48>("SpinButtonCtrlClass", 3719),
    class_method::<49>("StaticClass", 3721),
    api("CCmdTarget_ctor", 290, 0, targets::construct),
    api("CCmdTarget_GetCommandMap", 2976, 0, targets::command_map),
    api("CCmdTarget_GetConnectionHook", 2982, 1, |_, _| Some(0)),
    api("CCmdTarget_GetConnectionMap", 2985, 0, targets::connection_map),
    api("CCmdTarget_GetDispatchIID", 3079, 1, |_, _| Some(0)),
    api("CCmdTarget_GetDispatchMap", 3081, 0, targets::dispatch_map),
    api("CCmdTarget_GetEventSinkMap", 3136, 0, targets::event_sink_map),
    api("CCmdTarget_GetExtraConnectionPoints", 3147, 1, |_, _| Some(0)),
    api("CCmdTarget_GetInterfaceHook", 3259, 1, |_, _| Some(0)),
    api("CCmdTarget_GetInterfaceMap", 3262, 0, targets::interface_map),
    api("CCmdTarget_GetTypeInfoCount", 3825, 0, |_, _| Some(0)),
    api("CCmdTarget_GetTypeLib", 3830, 2, targets::type_library),
    api("CCmdTarget_GetTypeLibCache", 3831, 0, |_, _| Some(0)),
    api("CCmdTarget_IsInvokeAllowed", 4080, 1, |_, _| Some(1)),
    api("CCmdTarget_OnCreateAggregates", 4465, 0, |_, _| Some(1)),
    api("CCmdTarget_OnFinalRelease", 4622, 0, targets::final_release),
    api("CWnd_OnFinalRelease", 4627, 0, targets::window_final_release),
    api("CWnd_OnAmbientProperty", 4353, 3, targets::ambient_property),
    api("CWnd_SetOccDialogInfo", 6055, 1, |_, _| Some(0)),
    api("CDialog_SetOccDialogInfo", 6052, 1, targets::set_dialog_info),
    api("CWnd_OnWndMsg", 5163, 4, windows::on_wnd_msg),
    api("CWnd_DefWindowProc", 2385, 3, windows::def_window_proc),
    api("CWnd_OnNotify", 4837, 3, windows::on_notify),
    api("CWnd_OnParentNotify", 4881, 2, windows::on_parent_notify),
    api("CWnd_OnNcDestroy", 4809, 0, windows::on_nc_destroy),
    api("CWnd_PreSubclassWindow", 5277, 0, |_, _| Some(0)),
    api("CWnd_PreCreateWindow", 5261, 1, windows::pre_create_window),
    api("CWnd_CalcWindowRect", 1727, 2, windows::calc_window_rect),
    api("CWnd_OnToolHitTest", 5065, 3, windows::on_tool_hit_test),
    api("CWnd_GetScrollBarCtrl", 3749, 1, |_, _| Some(0)),
    api("CWnd_ContinueModal", 2055, 0, windows::continue_modal),
    api("CWnd_EndModalLoop", 2648, 1, windows::end_modal_loop),
    api("CWnd_GetSuperWndProcAddr", 3798, 0, |cpu, _| {
        Some(cpu.ecx().wrapping_add(44))
    }),
    api("CWnd_CheckAutoCenter", 1776, 0, |_, _| Some(1)),
    api("CDialog_CheckAutoCenter", 1775, 0, windows::check_auto_center),
    api("CWnd_IsFrameWnd", 4078, 0, |_, _| Some(0)),
    api("CWnd_IsDialogMessage", 4047, 1, windows::is_dialog_message),
    api("CDialog_PreTranslateMessage", 5280, 1, windows::pre_translate_dialog),
    api("CDialog_OnSetFont", 4998, 1, |_, _| Some(0)),
    api("CDialog_PreInitDialog", 5265, 0, |_, _| Some(0)),
    class_method::<52>("ImageListClass", 3634),
    api("TempImageListClass", 0, 0, lists::temporary_class),
    api("CreateImageList", 0, 0, lists::create_image_list),
    api("CreateTempImageList", 0, 0, lists::create_temporary),
    api("DeleteImageList", 0, 1, lists::delete_image_list),
    api("ListNcDestroy", 0, 0, lists::nc_destroy),
    api("CImageList_ctor", 384, 0, lists::image_ctor),
    api("CImageList_dtor", 686, 0, lists::image_dtor),
    api("CImageList_Attach", 1642, 1, lists::image_attach),
    api("CImageList_FromHandle", 2862, 1, lists::image_from_handle),
    api("CListCtrl_dtor", 693, 0, lists::list_dtor),
    api("CListCtrl_GetItemData", 3286, 1, lists::item_data),
    api("CListCtrl_GetMessageMap", 3370, 0, lists::message_map),
    api("CListCtrl_InsertColumn", 3996, 5, lists::insert_column),
    api("CListCtrl_InsertItem", 3998, 7, lists::insert_item),
    api("CListCtrl_SetItem", 6007, 8, lists::set_item),
    // These four are global functions, though they take a CDataExchange.
    api("DDV_MaxChars", 2289, 3, exchange::max_chars),
    api("DDV_MinMaxInt", 2294, 4, exchange::min_max_int),
    api("DDX_TextInt", 2362, 3, exchange::text_int),
    api("DDX_TextString", 2370, 3, exchange::text_string),
    api("CRichEditCtrl_dtor", 781, 0, exchange::rich_dtor),
    api("CRichEditCtrl_Create", 2111, 4, exchange::rich_create),
    api("CRichEditCtrl_SetParaFormat", 6070, 1, exchange::rich_para_format),
    api("CRichEditCtrl_SetSel", 6134, 2, exchange::rich_select),
    api(
        "CRichEditCtrl_SetSelectionCharFormat",
        6136,
        1,
        exchange::rich_char_format,
    ),
    api("CWinThread_IsIdleMessage", 4079, 1, thread::is_idle_message),
    api("CWinThread_ProcessMessageFilter", 5300, 2, thread::process_message_filter),
    api("CWinThread_GetMainWnd", 3346, 0, thread::main_window),
    api("CWinThread_Delete", 2396, 0, thread::delete),
    api("CWinApp_ProcessWndProcException", 5302, 2, thread::window_exception),
    // No document manager or list of recent files exists, as in a program
    // that makes neither. OpenDocumentFile's own code then reads through a
    // null pointer. The answer here is that no document opened.
    api("CWinApp_OpenDocumentFile", 5199, 1, |_, _| Some(0)),
    api("CWinApp_AddToRecentFileList", 1089, 1, |_, _| Some(0)),
    api("CWinApp_SaveAllModified", 5731, 0, |_, _| Some(1)),
    api("CWinApp_OnDDECommand", 4486, 1, |_, _| Some(0)),
    api("CWinApp_OnUpdateRecentFileMenu", 5130, 1, thread::update_recent),
    api("CWinApp_OnOpenRecentFile", 4862, 1, |_, _| Some(1)),
    api("CWinApp_DoWaitCursor", 2554, 1, thread::do_wait_cursor),
    api("CCmdTarget_BeginWaitCursor", 1669, 0, thread::begin_wait),
    api("CCmdTarget_EndWaitCursor", 2652, 0, thread::end_wait),
    api("CWinApp_WinHelp", 6375, 2, thread::app_help),
    api("CWnd_WinHelp", 6376, 2, thread::window_help),
    api("MessageFilterHook", 0, 3, thread::filter_hook),
    api("CScrollBar_dtor", 783, 0, window_dtor),
    api("CButton_Create", 2078, 5, checks::create_button),
    api("CCheckListBox_Enable", 2615, 2, checks::enable),
    api("CCheckListBox_GetCheck", 2937, 1, checks::get_check),
    api("CCheckListBox_IsEnabled", 4060, 1, checks::is_enabled),
    api("CCheckListBox_SetCheck", 5890, 2, checks::set_check),
    api("CCheckListBox_SetCheckStyle", 5896, 1, checks::set_check_style),
    api("CCheckListBox_OnChildNotify", 4397, 4, checks::child_notify),
    api("CCheckListBox_DrawItem", 2576, 1, checks::draw_item),
    api("CCheckListBox_MeasureItem", 4217, 1, |_, _| Some(0)),
    api("CCheckListBox_OnGetCheckPosition", 4644, 9, checks::check_position),
    api("CCheckListBox_OnCreate", 4453, 1, checks::on_create),
    api("CCheckListBox_OnSetFont", 4997, 2, checks::on_set_font),
    api("CCheckListBox_OnLButtonDown", 4758, 3, checks::on_button_down),
    api("CCheckListBox_OnLButtonDblClk", 4754, 3, checks::on_double_click),
    api("CCheckListBox_OnKeyDown", 4734, 3, checks::on_key_down),
    api("CCheckListBox_OnLBAddString", 4744, 2, checks::on_add_string),
    api("CCheckListBox_OnLBFindString", 4745, 2, checks::on_find_string),
    api("CCheckListBox_OnLBFindStringExact", 4746, 2, checks::on_find_string_exact),
    api("CCheckListBox_OnLBGetItemData", 4747, 2, checks::on_get_item_data),
    api("CCheckListBox_OnLBGetText", 4748, 2, checks::on_get_text),
    api("CCheckListBox_OnLBInsertString", 4749, 2, checks::on_insert_string),
    api("CCheckListBox_OnLBSelectString", 4751, 2, checks::on_select_string),
    api("CCheckListBox_OnLBSetItemData", 4752, 2, checks::on_set_item_data),
    api("CCheckListBox_OnLBSetItemHeight", 4753, 2, checks::on_set_item_height),
    api("CWnd_ExecuteDlgInit", 2719, 1, dialog_init::execute_named),
    api("CWnd_ExecuteDlgInitData", 2718, 1, dialog_init::execute_data),
    api("CWinApp_WriteProfileInt", 6402, 3, profile::write_int),
    api("CWinApp_WriteProfileString", 6403, 3, profile::write_string),
    api("CPtrList_AddTail", 1083, 1, add_tail),
    api("CPtrList_RemoveAll", 5600, 0, remove_all),
    api("CStringList_ctor", 542, 1, string_list::construct),
    api("CStringList_dtor", 802, 0, string_list::destroy),
    api("CStringList_AddTail", 1085, 1, string_list::add_tail),
    api("CStringList_RemoveAll", 5601, 0, string_list::clear),
    api("CreateCStringList", 0, 0, string_list::create),
    api("DeleteCStringList", 0, 1, string_list::delete),
    api("CArchive_Write", 6383, 2, archive::write),
    api("CArchive_WriteCount", 6394, 1, archive::write_count),
    api("CArchive_Read", 5440, 2, disk::read),
    api("CArchive_ReadCount", 5450, 0, disk::read_count),
    api("CDC_DeleteDC", 2405, 0, dc_delete),
    api("CWnd_MessageBox", 4224, 3, exceptions::window_message_box),
    api("CListBox_Create", 2099, 4, checks::create_list_box),
    class_method::<58>("CriticalSectionClass", 3584),
    class_method::<59>("PenClass", 3693),
    class_method::<60>("RgnClass", 3706),
    class_api::<61>("StringListClass"),
];

// Between the dialog message maps and the graphics wrappers. The
// runtime class and its factory are shared by all CObArray objects.
// See fixtures/probe-mfc42-array for both constructor paths.
const ARRAY_TABLE: u32 = 0x8c0;
// Destruction leaves the same table identity for arrays, lists and CDC.
// The probe compares this address without dispatching through it.
const DROPPED_OBJECT_TABLE: u32 = 0x1250;

fn init_array(cpu: &mut Cpu, obj: u32) -> Option<u32> {
    let table = state() + ARRAY_TABLE;
    let runtime = address(cpu, "CObArrayClass");
    let delete = address(cpu, "DeleteCObArray");
    put(cpu, table, runtime);
    put(cpu, table + 4, delete);
    put(cpu, obj, table);
    cpu.bus.guest_fill(obj.wrapping_add(4), 16, 0);
    Some(obj)
}

// CUIntArray has its own runtime class and no factory. Its unsigned
// integers have the same size as CObArray's pointers on Win32. Growth
// matched for the successful allocations with nonnegative counts and
// steps of -1 or higher in fixtures/probe-mfc42-uint-array.
fn init_uint_array(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    let obj = cpu.ecx();
    let table = state() + ARRAY_TABLE + 8;
    let runtime = address(cpu, "CUIntArrayClass");
    let delete = address(cpu, "DeleteCUIntArray");
    put(cpu, table, runtime);
    put(cpu, table + 4, delete);
    put(cpu, obj, table);
    cpu.bus.guest_fill(obj.wrapping_add(4), 16, 0);
    Some(obj)
}

// fixtures/probe-mfc42-array-size: changing the growth step also
// works on an empty array. A zero size releases storage but never
// destroys the objects whose pointers the array held.
fn resize_array(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let obj = cpu.ecx();
    let size = args[0];
    let step = if args[1] == u32::MAX {
        get(cpu, obj.wrapping_add(16))
    } else {
        args[1]
    };
    let old = get(cpu, obj.wrapping_add(8));
    let mut buffer = get(cpu, obj.wrapping_add(4));
    let mut capacity = get(cpu, obj.wrapping_add(12));
    if size == 0 {
        if buffer != 0 {
            msvcrt::heap_free(cpu, buffer);
        }
        buffer = 0;
        capacity = 0;
    } else if size > capacity {
        let increment = if step == 0 {
            (old / 8).clamp(4, 1024)
        } else {
            step
        };
        capacity = if capacity == 0 {
            size
        } else {
            size.max(capacity.checked_add(increment)?)
        };
        let next = operator_new(cpu, &[capacity.checked_mul(4)?])?;
        if next == 0 {
            return Some(0);
        }
        for i in 0..old {
            let item = get(cpu, buffer.wrapping_add(i * 4));
            put(cpu, next.wrapping_add(i * 4), item);
        }
        if buffer != 0 {
            msvcrt::heap_free(cpu, buffer);
        }
        buffer = next;
    }
    if size > old {
        cpu.bus
            .guest_fill(buffer.wrapping_add(old * 4), (size - old) as usize * 4, 0);
    }
    put(cpu, obj.wrapping_add(4), buffer);
    put(cpu, obj.wrapping_add(8), size);
    put(cpu, obj.wrapping_add(12), capacity);
    put(cpu, obj.wrapping_add(16), step);
    Some(0)
}

// Even a null pointer extends the array. SetSize clears the gap and
// retains the growth step. See fixtures/probe-mfc42-array-grow.
fn set_at_grow(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let obj = cpu.ecx();
    let index = args[0];
    let size = obj.wrapping_add(8);
    if index >= get(cpu, size) {
        resize_array(cpu, &[index.checked_add(1)?, u32::MAX])?;
        if index >= get(cpu, size) {
            return Some(0);
        }
    }
    let data = get(cpu, obj.wrapping_add(4));
    put(cpu, data.wrapping_add(index.checked_mul(4)?), args[1]);
    Some(0)
}

// AfxIsValidAddress(address, size, writable). NULL is never valid, and
// no bytes always are elsewhere. See fixtures/probe-mfc42-exceptions.
fn valid_address(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    use disk::kernel;
    let range = [args[0], args[1]];
    let bad = args[0] == 0
        || kernel(cpu, "IsBadReadPtr", &range)? != 0
        || (args[2] != 0 && kernel(cpu, "IsBadWritePtr", &range)? != 0);
    Some(u32::from(!bad))
}

fn drop_array(cpu: &mut Cpu, delete: bool) -> Option<u32> {
    let obj = cpu.ecx();
    let data = get(cpu, obj.wrapping_add(4));
    if data != 0 {
        msvcrt::heap_free(cpu, data);
    }
    // Both runtimes replace just the table, leaving all four fields.
    put(cpu, obj, state() + DROPPED_OBJECT_TABLE);
    if delete {
        msvcrt::heap_free(cpu, obj);
    }
    Some(obj)
}

// The ANSI runtime shares allocations with MSVCRT. A caller can
// query the usable size with _msize and release the block with free.
fn operator_new(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let size = args[0]
        .max(1)
        .checked_next_multiple_of(8)
        .unwrap_or(u32::MAX);
    msvcrt::startup::malloc(cpu, &[size])
}

fn index() -> usize {
    stubs::find_dll(DLL.name).unwrap()
}
fn state() -> u32 {
    stubs::var_address(index(), 0)
}
fn address(cpu: &Cpu, name: &str) -> u32 {
    let i = APIS.iter().position(|a| a.name == name).unwrap();
    super::stub_tables::address(cpu, index(), i)
}
fn get(cpu: &mut Cpu, p: u32) -> u32 {
    cpu.bus.guest_read_32(p)
}
fn put(cpu: &mut Cpu, p: u32, v: u32) {
    cpu.bus.guest_write_32(p, v)
}

// The module points to the newest CRuntimeClass. The last field of
// each record links to the previous head. The receiver stays intact.
// See fixtures/probe-mfc42-registration on both Windows 98 runtimes.
fn register_runtime_class(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let head = state() + 32;
    let previous = get(cpu, head);
    put(cpu, args[0].wrapping_add(20), previous);
    put(cpu, head, args[0]);
    Some(cpu.ecx())
}

// AFX_MODULE_STATE holds a list head and the byte offset of the
// next pointer in each CDynLinkLibrary. The two intrusive lists
// inside a library similarly pair a head with a link offset.
const LIBRARY_HEAD: u32 = 4168;

fn library_table() -> u32 {
    stubs::var_address(index(), 29)
}

fn library_fields(
    module: u32,
    resource: u32,
    classes: u32,
    factories: u32,
    system: u32,
    next: u32,
) -> [u32; 16] {
    [
        library_table(),
        1,
        0,
        0,
        0,
        1,
        0,
        state(),
        module,
        resource,
        classes,
        20,
        factories,
        32,
        system,
        next,
    ]
}

fn construct_library(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let obj = cpu.ecx();
    let ext = args[0];
    let head = state() + LIBRARY_HEAD;
    let fields = library_fields(
        get(cpu, ext.wrapping_add(4)),
        get(cpu, ext.wrapping_add(8)),
        get(cpu, ext.wrapping_add(12)),
        get(cpu, ext.wrapping_add(16)),
        args[1],
        get(cpu, head),
    );
    for (i, word) in fields.into_iter().enumerate() {
        put(cpu, obj.wrapping_add(i as u32 * 4), word);
    }
    put(cpu, head, obj);
    Some(obj)
}

// AfxInitExtensionModule takes the runtime classes registered during
// startup. A second call keeps that list even after the module head
// has been cleared. The built-in runtime has no OLE factories.
// See fixtures/probe-mfc42-extension.
fn init_extension(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let ext = args[0];
    if get(cpu, ext) == 0 {
        let head = state() + 32;
        let classes = get(cpu, head);
        put(cpu, ext, 1);
        put(cpu, ext.wrapping_add(4), args[1]);
        put(cpu, ext.wrapping_add(8), args[1]);
        put(cpu, ext.wrapping_add(12), classes);
        put(cpu, ext.wrapping_add(16), 0);
        put(cpu, head, 0);
    }
    Some(1)
}

// The module owns the library nodes, not the extension record or its
// runtime classes. Unlink by instance even when the resources come
// from another module. See fixtures/probe-mfc42-dynlink.
fn term_extension(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let instance = get(cpu, args[0].wrapping_add(4));
    let all = args[1] != 0;
    let mut link = state() + LIBRARY_HEAD;
    let mut seen = std::collections::HashSet::new();
    loop {
        let node = get(cpu, link);
        if node == 0 || !seen.insert(node) {
            break;
        }
        let next = node.wrapping_add(60);
        if all || get(cpu, node.wrapping_add(32)) == instance {
            let successor = get(cpu, next);
            put(cpu, link, successor);
            // The built-in MFC node lives in static DLL storage.
            if node != library_table() + 64 {
                msvcrt::heap_free(cpu, node);
            }
        } else {
            link = next;
        }
    }
    super::set_last_error(cpu, 0);
    Some(0)
}

/// The module state's m_bDLL, a byte. It starts as 1, and with 0 the end
/// of the main window posts WM_QUIT (fixtures/probe-mfc42-window-slots).
const IN_DLL: u32 = 20;
fn module_state(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    let s = state();
    if get(cpu, s + 8) == 0 {
        let exe = process(cpu).image_base;
        // AfxWinMain supplies the resource handle later.
        put(cpu, s + 8, exe);
        put(cpu, s + IN_DLL, 1);
    }
    Some(s)
}
// The old CWnd table placed slot 21 on the module's manager field.
// Use the gap after the graphics tables for new processes. A restored
// process can still have windows pointing at the old populated table.
const WINDOW_TABLE: u32 = 0xe00;
fn window_table(cpu: &mut Cpu) -> u32 {
    let old = state() + 0x1000;
    let proc = get(cpu, old + 40 * 4);
    if proc != 0 && proc == address(cpu, "CWnd_WindowProc") {
        old
    } else {
        state() + WINDOW_TABLE
    }
}

// fixtures/probe-mfc42-container: NULL selects the same default even
// after a custom manager. Only its identity is needed at startup.
fn enable_container(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let manager = if args[0] == 0 {
        state() + 0x11b0
    } else {
        args[0]
    };
    put(cpu, state() + 0x1054, manager);
    Some(0)
}

// The application has priority. Among extensions the newest ordinary
// library wins, even over a newer system library. A miss returns the
// application resource handle. See fixtures/probe-mfc42-dynlink.
fn find_resource_handle(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    resource_lookup(cpu, args).map(|(module, _)| module)
}

// DoModal distinguishes a missing template from a template in the
// application even though AfxFindResourceHandle returns the same
// module for both.
fn resource_lookup(cpu: &mut Cpu, args: &[u32]) -> Option<(u32, bool)> {
    search_modules(cpu, |cpu, module| {
        let entry = super::kernel32::module::find_resource(cpu, &[module, args[0], args[1]])?;
        super::set_last_error(cpu, 0);
        Some(entry != 0)
    })
}

// The first module that `matches` accepts, or the application's.
fn search_modules(
    cpu: &mut Cpu,
    matches: impl Fn(&mut Cpu, u32) -> Option<bool>,
) -> Option<(u32, bool)> {
    let current = get(cpu, state() + 12);
    if matches(cpu, current)? {
        return Some((current, true));
    }
    let mut system = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let mut lib = get(cpu, state() + LIBRARY_HEAD);
    while lib != 0 && seen.insert(lib) {
        let handle = get(cpu, lib.wrapping_add(36));
        if handle != 0 {
            if get(cpu, lib.wrapping_add(56)) != 0 {
                system.push(handle);
            } else if matches(cpu, handle)? {
                return Some((handle, true));
            }
        }
        lib = get(cpu, lib.wrapping_add(60));
    }
    for handle in system {
        if matches(cpu, handle)? {
            return Some((handle, true));
        }
    }
    Some((current, false))
}

// The text of a string resource, in the ANSI code page, or an empty one
// where there is none. Each string is looked up on its own: a module whose
// block of 16 lacks this one is passed over, as for the other resources.
// See fixtures/probe-mfc42-load-string and probe-mfc42-file-table: Combat
// Flight Simulator's OPTIONS.DLL formats a string that only its own table
// has.
fn resource_text(cpu: &mut Cpu, id: u32) -> Option<Vec<u8>> {
    module_state(cpu, &[])?;
    let mut text = Vec::new();
    // No resource has a wider ID.
    if id <= 0xFFFF {
        let has_text = |units: Option<Vec<u16>>| units.is_some_and(|u| !u.is_empty());
        let (module, _) = search_modules(cpu, |cpu, module| {
            user32::resource::string_units(cpu, module, id).map(has_text)
        })?;
        let units = user32::resource::string_units(cpu, module, id)?.unwrap_or_default();
        text = super::nls::ansi(cpu).encode(&units);
    }
    super::set_last_error(cpu, 0);
    Some(text)
}
fn enable_controls(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    put(cpu, state() + 0x1114, 1);
    Some(1)
}
// fixtures/probe-mfc42-name: an explicit name is copied by the
// constructor. Otherwise AfxWinMain supplies the resource title
// or the executable stem before calling InitApplication.
const APP_NAME: u32 = 124;
const MODULE_NAME: u32 = 16;

fn copy_name(cpu: &mut Cpu, text: &[u8]) -> Option<u32> {
    let len = u32::try_from(text.len()).ok()?;
    let at = msvcrt::heap_alloc(cpu, len.checked_add(1)?)?;
    cpu.bus.guest_write_bytes(at, text);
    cpu.bus.guest_write_8(at + len, 0);
    Some(at)
}

/// The program's path without its extension, and where its name starts.
fn program_stem(cpu: &mut Cpu, instance: u32) -> Option<(Vec<u8>, usize)> {
    let module = process(cpu).modules.iter().find(|m| m.base == instance)?;
    let name = module.path.rfind('\\').map_or(0, |at| at + 1);
    let end = module.path[name..]
        .rfind('.')
        .map_or(module.path.len(), |at| name + at);
    let folder = crate::dosstr::to_bytes(&module.path[..name]);
    let path = crate::dosstr::to_bytes(&module.path[..end]);
    Some((path, folder.len()))
}

/// The names that AfxWinMain gives an application that has set none: the
/// program's, its help file's and its profile's.
/// See fixtures/probe-mfc42-application.
fn name_files(cpu: &mut Cpu, app: u32, instance: u32) -> Option<()> {
    let (path, name) = program_stem(cpu, instance)?;
    for (offset, from, extension) in [
        (thread::PROGRAM_NAME, name, ""),
        (thread::HELP_FILE, 0, ".HLP"),
        (thread::PROFILE_NAME, name, ".INI"),
    ] {
        let field = app.wrapping_add(offset);
        if get(cpu, field) == 0 {
            let text = copy_name(cpu, &[&path[from..], extension.as_bytes()].concat())?;
            put(cpu, field, text);
        }
    }
    Some(())
}

fn default_name(cpu: &mut Cpu, instance: u32) -> Option<u32> {
    let title = user32::resource::string_units(cpu, instance, 0xe000)?.unwrap_or_default();
    let text = if title.is_empty() {
        let (path, name) = program_stem(cpu, instance)?;
        path[name..].to_vec()
    } else {
        super::nls::ansi(cpu).encode(&title)
    };
    copy_name(cpu, &text)
}

fn app_ctor(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let this = cpu.ecx();
    let s = module_state(cpu, &[])?;
    let name = if args[0] == 0 {
        0
    } else {
        let text = msvcrt::cstr(cpu, args[0])?;
        copy_name(cpu, &text)?
    };
    put(cpu, this.wrapping_add(APP_NAME), name);
    // The executable may replace the vtable with its derived one.
    let table = state() + 0x1300;
    for (slot, name) in [
        (0, "AppClass"),
        (23, "CWinApp_Run"),
        (24, "CWinThread_PreTranslateMessage"),
        (25, "CWinThread_PumpMessage"),
        (26, "CWinApp_OnIdle"),
        (12, "CWinApp_GetMessageMap"),
        (35, "CWinApp_InitApplication"),
        (28, "CWinApp_ExitInstance"),
        (37, "CWinApp_DoMessageBox"),
    ]
    .into_iter()
    .chain(thread::THREAD_SLOTS)
    {
        let handler = address(cpu, name);
        put(cpu, table + slot * 4, handler);
    }
    targets::fill(cpu, table, targets::METHODS);
    put(cpu, this, table);
    put(cpu, s + 4, this);
    targets::init_fields(cpu, this);
    put(cpu, this.wrapping_add(32), 0);
    thread::construct(cpu, this);
    Some(this)
}

const WM_COMMAND: u32 = user32::message::WM_COMMAND;
const ID_APP_EXIT: u32 = 0xe141;
fn app_map() -> u32 {
    stubs::var_address(index(), 32)
}
fn on_app_exit(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    let main = get(cpu, cpu.ecx().wrapping_add(32));
    let window = hwnd(cpu, main);
    let vars = vec![APP_EXIT, window, user32::message::WM_CLOSE, 0, 0];
    task::start(cpu, task::MFC42, vars, 0)
}

fn app_dtor(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    if get(cpu, state() + 4) == cpu.ecx() {
        // The fields keep the addresses of the texts that this frees
        // (fixtures/probe-mfc42-profile-write).
        for field in [APP_NAME, thread::REGISTRY_KEY, thread::PROFILE_NAME] {
            let text = get(cpu, cpu.ecx().wrapping_add(field));
            if text != 0 {
                msvcrt::heap_free(cpu, text);
            }
        }
        put(cpu, state() + MODULE_NAME, 0);
        clear_temporaries(cpu);
        let key = state() + profile::OLD_KEY;
        release(cpu, key);
        put(cpu, key, 0);
        put(cpu, state() + 4, 0);
    }
    Some(0)
}
fn win_main(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let app = get(cpu, state() + 4);
    if app == 0 {
        return Some(u32::MAX);
    }
    let field = app.wrapping_add(APP_NAME);
    let mut name = get(cpu, field);
    if name == 0 {
        name = default_name(cpu, args[0])?;
        put(cpu, field, name);
    }
    name_files(cpu, app, args[0])?;
    put(cpu, state() + MODULE_NAME, name);
    // CWinApp exposes these fields before InitInstance.
    for (offset, value) in [(108, args[0]), (116, args[2]), (120, args[3])] {
        put(cpu, app.wrapping_add(offset), value);
    }
    put(cpu, state() + 12, args[0]);
    put(cpu, state() + 8, args[0]);
    thread::watch_messages(cpu);
    task::start(cpu, task::MFC42, vec![MAIN, app], 0)
}
fn init_application(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(1)
}
/// CWinApp::ExitInstance: m_msgCur's wParam, which a message loop of the
/// program's own may have put there (fixtures/probe-mfc42-application).
fn exit_instance(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    let thread = cpu.ecx();
    Some(get(cpu, thread.wrapping_add(LAST_MESSAGE + 8)))
}
/// CWinThread's m_msgCur, an MSG.
const LAST_MESSAGE: u32 = 52;
fn window_ctor(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    let this = cpu.ecx();
    init_window(cpu, this);
    Some(this)
}
fn init_window(cpu: &mut Cpu, this: u32) {
    cpu.bus.guest_fill(this, 64, 0);
    targets::init_fields(cpu, this);
    let table = window_table(cpu);
    let class = address(cpu, "CWnd_GetRuntimeClass");
    put(cpu, table, class);
    let map = address(cpu, "DialogParentMap");
    put(cpu, table + 12 * 4, map);
    let command = address(cpu, "CCmdTarget_OnCmdMsg");
    put(cpu, table + 5 * 4, command);
    let pre = address(cpu, "CWnd_PreTranslateMessage");
    put(cpu, table + 38 * 4, pre);
    let proc = address(cpu, "CWnd_WindowProc");
    put(cpu, table + 40 * 4, proc);
    // An older state's image got these stubs when it was loaded.
    for (slot, name) in [
        (23, "CWnd_Create"),
        (24, "CWnd_DestroyWindow"),
        (32, "CWnd_OnCommand"),
        (35, "DialogExchange"),
        (43, "CWnd_PostNcDestroy"),
        (44, "CWnd_OnChildNotify"),
    ]
    .into_iter()
    .chain(windows::CWND_SLOTS)
    {
        let method = address(cpu, name);
        if method != 0 {
            put(cpu, table + slot * 4, method);
        }
    }
    put(cpu, this, table);
}
// Both the resource identifier and template-name field are visible
// to derived dialog classes. The parent is a CWnd pointer.
fn dialog_ctor(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let this = window_ctor(cpu, &[])?;
    cpu.bus.guest_fill(this.wrapping_add(64), 32, 0);
    let table = state() + 0x1400;
    for (slot, name) in [
        (0, "DialogClass"),
        (5, "DialogOnCmdMsg"),
        (12, "DialogMap"),
        (23, "CWnd_Create"),
        (24, "CWnd_DestroyWindow"),
        (32, "CWnd_OnCommand"),
        (35, "DialogExchange"),
        (40, "CWnd_WindowProc"),
        (43, "CWnd_PostNcDestroy"),
        (44, "CWnd_OnChildNotify"),
        (48, "CDialog_DoModal"),
        (49, "CDialog_OnInitDialog"),
        (51, "CDialog_OnOK"),
        (52, "CDialog_OnCancel"),
    ]
    .into_iter()
    .chain(windows::CWND_SLOTS)
    .chain(windows::CDIALOG_SLOTS)
    {
        let handler = address(cpu, name);
        put(cpu, table + slot * 4, handler);
    }
    targets::fill(cpu, table, targets::METHODS);
    targets::fill(cpu, table, targets::WINDOW_METHODS);
    targets::fill(cpu, table, &[(47, "CDialog_SetOccDialogInfo")]);
    put(cpu, this, table);
    put(cpu, this.wrapping_add(64), args[0]);
    put(cpu, this.wrapping_add(68), args[0]);
    put(cpu, this.wrapping_add(84), args[1]);
    Some(this)
}
fn dialog_dtor(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    // A modeless dialog can outlive Create. Destruction bypasses
    // its derived WindowProc, just as for a CWnd.
    let window = hwnd(cpu, cpu.ecx());
    if window != 0 {
        if let Some(node) = created_node(cpu, window)
            && get(cpu, node + 4) == cpu.ecx()
        {
            return window_dtor(cpu, &[]);
        }
        super::fatal(cpu, "MFC42 destruction of an attached CDialog", None);
        return None;
    }
    Some(0)
}
fn window_dtor(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    let this = cpu.ecx();
    let window = hwnd(cpu, this);
    if window != 0 && user32::user(cpu).is_window(window) {
        // WM_NCDESTROY skips the derived WindowProc during base
        // destruction (fixtures/probe-mfc42-dialog).
        let table = window_table(cpu);
        put(cpu, this, table);
        return task::start(cpu, task::MFC42, vec![DESTROY, this, window], 0);
    }
    put(cpu, this.wrapping_add(32), 0);
    Some(0)
}
fn hwnd(cpu: &mut Cpu, obj: u32) -> u32 {
    if obj == 0 {
        0
    } else {
        get(cpu, obj.wrapping_add(32))
    }
}
// Create takes a template and parent for this window. It leaves the
// constructor's saved parent alone. See fixtures/probe-mfc42-modeless.
fn create_dialog(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let obj = cpu.ecx();
    let name = args[0];
    put(cpu, obj.wrapping_add(68), name);
    if name <= 0xffff && get(cpu, obj.wrapping_add(64)) == 0 {
        put(cpu, obj.wrapping_add(64), name);
    }
    let (module, found) = resource_lookup(cpu, &[name, 5])?;
    if !found {
        super::set_last_error(cpu, 0);
        return Some(0);
    }
    let owner = if args[1] == 0 {
        windows::main_window(cpu)
    } else {
        hwnd(cpu, args[1])
    };
    task::start(cpu, task::MFC42, vec![MODELESS, obj, module, name, owner, 1], 12)
}

fn button_notify(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let item = args[2];
    if args[0] != user32::message::WM_DRAWITEM {
        return messages::child_notify(cpu, args);
    }
    if item == 0 {
        return Some(0);
    }
    let obj = cpu.ecx();
    task::start(cpu, task::MFC42, vec![DRAW_BUTTON, obj, item], 0)
}

fn modeless_proc(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if args[1] != user32::message::WM_INITDIALOG {
        return Some(0);
    }
    // Link before OnInitDialog and keep routing messages through the
    // object's WindowProc after Create returns. The saved DefDlgProc
    // handles WM_CLOSE and posts the Cancel command.
    let own = created_node(cpu, args[0]).is_some_and(|node| get(cpu, node + 4) == args[3]);
    if !own && attach_window(cpu, args[3], args[0])? == 0 {
        return Some(0);
    }
    dialog_proc(cpu, args)
}

fn modal(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    task::start(cpu, task::MFC42, vec![MODAL, cpu.ecx(), 1], 16)
}
fn dialog_proc(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[window, msg, wp, lp] = args else {
        unreachable!()
    };
    if msg == 0x110 {
        // The dialog's creation is over.
        if let Some(record) = windows::pending_create(cpu)
            && get(cpu, record + 4) == 0
        {
            windows::end_creation(cpu, record);
        }
        // A modal dialog's object handles its messages from here on, as
        // a modeless one's does from ModelessProc.
        if created_node(cpu, window).is_none() {
            attach_window(cpu, lp, window)?;
        }
        put(cpu, lp.wrapping_add(32), window);
        let rect = user32::user(cpu).screen_rect(window);
        let at_origin = u32::from(rect.left == 0 && rect.top == 0);
        return task::start(cpu, task::MFC42, vec![INIT, lp, at_origin], 0);
    }
    // Leave WM_CLOSE to DefDlgProcA. It posts IDCANCEL after
    // pending commands, so the derived map can intercept it.
    if msg != 0x111 {
        return Some(0);
    }
    let Some(dlg) = modal_dialog(cpu, window) else {
        return Some(0);
    };
    // The object's WindowProc has already routed a command. Only a
    // dialog from an older state gets it here: one that was open, or
    // one whose table has no GetMessageMap.
    let table = get(cpu, dlg);
    if created_node(cpu, window).is_some() && get(cpu, table.wrapping_add(12 * 4)) != 0 {
        return Some(0);
    }
    keep_message(cpu, window);
    let id = wp & 0xffff;
    if wp >> 16 == 0 {
        return task::start(cpu, task::MFC42, vec![BUTTON, dlg, id], 0);
    }
    Some(0)
}
/// Keep the message that a modal dialog's loop pumped where MFC's own loop
/// has it, in the thread's m_msgCur: a program that ends after the dialog
/// exits with its wParam. A command that was sent while the dialog was made
/// leaves m_msgCur alone (fixtures/probe-mfc42-dialog).
fn keep_message(cpu: &mut Cpu, window: u32) {
    let thread = messages::thread_object(cpu);
    if thread == 0 {
        return;
    }
    if let Some(msg) = user32::dialog::pumped_message(cpu, window) {
        for (word, offset) in msg.into_iter().zip((LAST_MESSAGE..).step_by(4)) {
            put(cpu, thread.wrapping_add(offset), word);
        }
    }
}
/// CWnd::UpdateData(save). The mark in the last variable keeps the
/// dialog open, where OnOK's exchange ends it.
const ONLY_EXCHANGE: usize = 8;
fn update_data(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let vars = vec![EXCHANGE, cpu.ecx(), args[0], 0, 0, 0, 0, 0, 1];
    task::start(cpu, task::MFC42, vars, 16)
}
fn on_ok(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    task::start(cpu, task::MFC42, vec![EXCHANGE, cpu.ecx(), 1], 16)
}
// Two WM_NULL messages lead the dialog's queue on Windows 98 SE.
// Their senders cannot be distinguished. The handle is still live
// inside the callback and gone when DoModal returns.
// See fixtures/probe-mfc42-end-dialog.
const MODAL_LOOP: u32 = 0x08;
const CONTINUE_MODAL: u32 = 0x10;

fn finish_modal(cpu: &mut Cpu, obj: u32, result: u32) {
    let window = hwnd(cpu, obj);
    let at = obj.wrapping_add(40);
    let flags = get(cpu, at);
    put(cpu, obj.wrapping_add(48), result);
    if flags & CONTINUE_MODAL != 0 {
        put(cpu, at, flags & !CONTINUE_MODAL);
        user32::message::post_message(cpu, &[window, 0, 0, 0]);
    }
}

fn on_cancel(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    windows::end_dialog(cpu, &[2])
}
fn control(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let dlg = get(cpu, args[0].wrapping_add(4));
    let window = hwnd(cpu, dlg);
    let item = user32::dialog::get_dlg_item(cpu, &[window, args[1]])?;
    let obj = args[2];
    if hwnd(cpu, obj) == 0 {
        if item == 0 {
            return exchange::no_control(cpu, args[0]);
        }
        exchange::prepare(cpu, args[0], item, false);
        if created_node(cpu, window).is_some()
            && let Some(vars) = windows::subclass(cpu, obj, item, 0)
        {
            return task::start(cpu, task::MFC42, vars, 0);
        }
        // Track attachments on the modal call. Applications can
        // inspect all the fields of the CWnd and CDialog objects.
        let modal = task::current_scratch(cpu, task::MFC42, |_, v| {
            v.starts_with(&[MODAL, dlg])
        });
        let Some(head) = modal
        else {
            // A modeless control must stay mapped after Create returns.
            // Use the ordinary window subclass and its WM_NCDESTROY
            // cleanup. See fixtures/probe-mfc42-modeless.
            let parent = created_node(cpu, window)?;
            if get(cpu, parent + 4) == dlg {
                attach_window(cpu, obj, item)?;
            }
            return Some(0);
        };
        let node = msvcrt::heap_alloc(cpu, 12)?;
        let handler = address(cpu, "ControlProc");
        let old = user32::window::set_window_long(cpu, &[item, (-4i32) as u32, handler])?;
        // The saved procedure belongs to the CWnd. It survives the
        // first dialog and is used again when the object is reused.
        let saved = obj.wrapping_add(44);
        if get(cpu, saved) == 0 {
            put(cpu, saved, old);
        }
        let next = get(cpu, head);
        put(cpu, node, next);
        put(cpu, node + 4, obj);
        put(cpu, node + 8, item);
        put(cpu, head, node);
        put(cpu, obj.wrapping_add(32), item);
    }
    Some(0)
}
// A control belongs to the modal dialog whose DDX attached it.
fn attachment(cpu: &mut Cpu, window: u32) -> Option<u32> {
    let parent = user32::user(cpu).window(window)?.parent;
    let head = task::current_scratch(cpu, task::MFC42, |_, v| {
        v.first() == Some(&MODAL)
            && v.get(1)
                .is_some_and(|obj| super::peek_32(cpu, obj.wrapping_add(32)) == Some(parent))
    })?;
    let mut node = get(cpu, head);
    let mut seen = std::collections::HashSet::new();
    while node != 0 && seen.insert(node) {
        if get(cpu, node.wrapping_add(8)) == window {
            return Some(node);
        }
        node = get(cpu, node);
    }
    None
}

fn control_proc(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(node) = attachment(cpu, args[0]) else {
        return Some(0);
    };
    let obj = get(cpu, node.wrapping_add(4));
    let vars = vec![CONTROL, obj, args[1], args[2], args[3], 0, args[0]];
    task::start(cpu, task::MFC42, vars, 0)
}

fn window_proc(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let window = hwnd(cpu, cpu.ecx());
    let Some(node) = created_node(cpu, window).or_else(|| attachment(cpu, window)) else {
        return Some(0);
    };
    if let Some(vars) = windows::window_proc(cpu, args) {
        if args[0] == user32::message::WM_COMMAND && modal_dialog(cpu, window).is_some() {
            keep_message(cpu, window);
        }
        return task::start(cpu, task::MFC42, vars, 4);
    }
    let old = saved_proc(cpu, cpu.ecx());
    if args[0] == user32::message::WM_NCDESTROY {
        let vars = vec![NC_DESTROY, cpu.ecx(), node, old, window, args[1], args[2]];
        return task::start(cpu, task::MFC42, vars, 0);
    }
    let obj = cpu.ecx();
    let table = get(cpu, obj);
    if get(cpu, table.wrapping_add(12 * 4)) != 0 && created_node(cpu, window).is_some() {
        if args[0] == user32::message::WM_COMMAND {
            if modal_dialog(cpu, window).is_some() {
                keep_message(cpu, window);
            }
            if let Some(vars) = messages::command_proc(cpu, old, window, args) {
                return task::start(cpu, task::MFC42, vars, 0);
            }
        }
        if args[0] == 0x111 && args[1] & 0xffff != 0 && get(cpu, table.wrapping_add(5 * 4)) != 0 {
            let vars = vec![ROUTE, obj, args[1], args[2], old, window];
            let scratch = if args[2] == 0 { 40 } else { 0 };
            return task::start(cpu, task::MFC42, vars, scratch);
        }
        let vars = vec![MAP_MESSAGE, obj, args[0], args[1], args[2], old, window];
        return task::start(cpu, task::MFC42, vars, 0);
    }
    user32::message::call_window_proc(cpu, &[old, window, args[0], args[1], args[2]])
}

// Temporary menu objects have their own private descriptor, with
// the exported CMenu descriptor as their parent.
fn init_temp_menu(cpu: &mut Cpu, obj: u32, handle: u32) {
    let class = state() + 0x12c0;
    let table = class + 40;
    let getter = address(cpu, "TempMenuClass");
    let factory = address(cpu, "CreateTempMenu");
    let parent = address(cpu, "MenuClass");
    put(cpu, class, class + 24);
    put(cpu, class + 4, 8);
    put(cpu, class + 8, 0xffff);
    put(cpu, class + 12, factory);
    put(cpu, class + 16, parent);
    cpu.bus.guest_write_bytes(class + 24, b"CTempMenu\0");
    put(cpu, table, getter);
    put(cpu, obj, table);
    put(cpu, obj + 4, handle);
}

fn menu(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if args[0] == 0 {
        return Some(0);
    }
    let mut at = state() + 0x1500;
    while at < state() + 0x2000 {
        let handle = get(cpu, at + 4);
        if handle == args[0] {
            return Some(at);
        }
        if handle == 0 {
            init_temp_menu(cpu, at, args[0]);
            return Some(at);
        }
        at += 8;
    }
    Some(0)
}
fn list_text(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    task::start(cpu, task::MFC42, vec![LIST, cpu.ecx(), args[0], args[1]], 0)
}

fn combo_text(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let vars = vec![COMBO_TEXT, cpu.ecx(), args[0], args[1]];
    task::start(cpu, task::MFC42, vars, 0)
}

// CCommandLineInfo's ANSI fields and CWinApp::ParseCommandLine are
// exercised together in fixtures/probe-mfc42-controls. The four
// strings hold the file, printer, driver and port, in that order.
fn command_ctor(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    let info = cpu.ecx();
    let table = state() + 0x800;
    let class = address(cpu, "ObjectClass");
    put(cpu, table, class);
    let parse = address(cpu, "CCommandLineInfo_ParseParam");
    put(cpu, table + 5 * 4, parse);
    put(cpu, info, table);
    put(cpu, info.wrapping_add(4), 1);
    for offset in [8, 12, 16] {
        put(cpu, info.wrapping_add(offset), 0);
    }
    let nil = empty(cpu);
    for offset in [20, 24, 28, 32] {
        put(cpu, info.wrapping_add(offset), nil);
    }
    Some(info)
}

fn command_dtor(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    let info = cpu.ecx();
    for offset in [32, 28, 24, 20] {
        release(cpu, info.wrapping_add(offset));
    }
    Some(0)
}

fn parse_command(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let info = args[0];
    let argc = msvcrt::startup::p_argc(cpu, &[])?;
    let argv = msvcrt::startup::p_argv(cpu, &[])?;
    let count = get(cpu, argc) as i32;
    let vector = get(cpu, argv);
    if count <= 1 {
        return Some(0);
    }
    task::start(cpu, task::MFC42, vec![PARSE, info, 1, count as u32, vector], 0)
}

fn parse_param(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let info = cpu.ecx();
    let action = info.wrapping_add(16);
    let text = msvcrt::cstr(cpu, args[0])?;
    if args[1] != 0 {
        match &text[..] {
            b"p" => put(cpu, action, 2),
            b"pt" => put(cpu, action, 3),
            b"dde" => put(cpu, action, 4),
            f if f.eq_ignore_ascii_case(b"unregserver")
                || f.eq_ignore_ascii_case(b"unregister") =>
            {
                put(cpu, action, 5);
            }
            f if f.eq_ignore_ascii_case(b"embedding") => {
                put(cpu, info.wrapping_add(4), 0);
                put(cpu, info.wrapping_add(8), 1);
            }
            f if f.eq_ignore_ascii_case(b"automation") => {
                put(cpu, info.wrapping_add(4), 0);
                put(cpu, info.wrapping_add(12), 1);
            }
            _ => {}
        }
    } else {
        let last = if get(cpu, action) == 3 { 32 } else { 20 };
        for offset in (20..=last).step_by(4) {
            let field = info.wrapping_add(offset);
            let data = get(cpu, field);
            if get(cpu, data.wrapping_sub(8)) == 0 {
                assign(cpu, field, &text)?;
                break;
            }
        }
    }
    let file = get(cpu, info.wrapping_add(20));
    if args[2] != 0 && get(cpu, action) == 0 && get(cpu, file.wrapping_sub(8)) != 0 {
        put(cpu, action, 1);
    }
    Some(0)
}

// The CWnd methods delegate to USER32. GetDlgItem returns an
// existing wrapper if possible, otherwise a temporary one.
fn dialog_item(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let dlg = hwnd(cpu, cpu.ecx());
    let control = user32::dialog::get_dlg_item(cpu, &[dlg, args[0]])?;
    from_handle(cpu, control, WINDOWS)
}

// Ordinary HWND controls expose the current full ID, even after
// GWL_ID changes. See fixtures/probe-mfc42-ctrl-id.
fn dialog_control_id(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    let window = hwnd(cpu, cpu.ecx());
    user32::dialog::get_dlg_ctrl_id(cpu, &[window])
}

// SetFocus returns the wrapper for the window that lost focus.
// Both messages used to read a caption can call a guest WindowProc.
// See fixtures/probe-mfc42-focus.
const FOCUS: u32 = 50;
const CAPTION: u32 = 51;
const TEXT_BUFFER: u32 = 65;
const APP_EXIT: u32 = 67;
const UPDATE: u32 = 69;

fn set_focus(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    let window = hwnd(cpu, cpu.ecx());
    task::start(cpu, task::MFC42, vec![FOCUS, window], 0)
}
fn get_style(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    let window = hwnd(cpu, cpu.ecx());
    user32::window::get_window_long(cpu, &[window, user32::window::GWL_STYLE as u32])
}
fn window_text(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let window = hwnd(cpu, cpu.ecx());
    task::start(cpu, task::MFC42, vec![CAPTION, window, args[0]], 0)
}

fn window_text_buffer(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let window = hwnd(cpu, cpu.ecx());
    let vars = vec![TEXT_BUFFER, window, args[0], args[1]];
    task::start(cpu, task::MFC42, vars, 0)
}

fn is_window_enabled(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    let window = hwnd(cpu, cpu.ecx());
    user32::window::is_window_enabled(cpu, &[window])
}

fn enable_window(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let window = hwnd(cpu, cpu.ecx());
    // A detached wrapper leaves last error alone for both methods.
    if window == 0 {
        return Some(0);
    }
    user32::window::enable_window(cpu, &[window, args[0]])
}

fn set_window_text(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let window = hwnd(cpu, cpu.ecx());
    if window == 0 {
        return Some(0);
    }
    user32::window::set_window_text(cpu, &[window, args[0]])
}

fn check_button(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let dlg = hwnd(cpu, cpu.ecx());
    user32::dialog::check_dlg_button(cpu, &[dlg, args[0], args[1]])
}

fn check_radio(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let dlg = hwnd(cpu, cpu.ecx());
    user32::dialog::check_radio_button(cpu, &[dlg, args[0], args[1], args[2]])
}

fn button_checked(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let dlg = hwnd(cpu, cpu.ecx());
    user32::dialog::is_dlg_button_checked(cpu, &[dlg, args[0]])
}

// The stock map has two command entries, each an adapter for a
// virtual method. A derived map can intercept either button first.
// See fixtures/probe-mfc42-controls and fixtures/probe-mfc42-dialog.
fn dialog_entries(ok: u32, cancel: u32) -> [u32; 12] {
    [0x111, 0, 1, 1, 12, ok, 0x111, 0, 2, 2, 12, cancel]
}

fn dialog_map(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    let exported = get(cpu, state() + 0x838);
    if exported != 0 {
        return Some(exported);
    }
    // A restored image without the export still has room for a
    // private header before the shared array of command entries.
    let map = state() + 0x840;
    let parent = address(cpu, "DialogParentMap");
    let ok = address(cpu, "DialogOkCommand");
    let cancel = address(cpu, "DialogCancelCommand");
    put(cpu, map, parent);
    put(cpu, map + 4, map + 8);
    for (i, word) in dialog_entries(ok, cancel).into_iter().enumerate() {
        put(cpu, map + 8 + i as u32 * 4, word);
    }
    Some(map)
}

fn dialog_parent_map(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    // Neither ancestor handles code-zero commands or WM_CLOSE.
    // Share the terminator after the dialog entries. Other message
    // families are outside this modal command map.
    let exported = get(cpu, state() + 0x834);
    if exported != 0 {
        return Some(exported);
    }
    let parent = state() + 0x890;
    let base = address(cpu, "DialogTargetMap");
    put(cpu, parent, base);
    put(cpu, parent + 4, state() + 0x878);
    Some(parent)
}

fn dialog_target_map(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    let target = state() + 0x898;
    let base = address(cpu, "DialogEndMap");
    put(cpu, target, base);
    put(cpu, target + 4, state() + 0x878);
    Some(target)
}

fn dialog_ok_command(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    task::start(cpu, task::MFC42, vec![COMMAND, cpu.ecx(), 51], 0)
}

fn dialog_cancel_command(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    task::start(cpu, task::MFC42, vec![COMMAND, cpu.ecx(), 52], 0)
}

fn dialog_exchange(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(0)
}

const ROUTE: u32 = 52;
const TARGET: u32 = 53;
const IS_KIND: u32 = 54;

// Slot zero returns a CRuntimeClass. Its fifth field is the accessor
// for the base class in the shared runtime. Compare by identity and
// stop at the first match. See fixtures/probe-mfc42-types.
fn is_kind_of(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let vars = vec![IS_KIND, cpu.ecx(), args[0]];
    task::start(cpu, task::MFC42, vars, 0)
}

// CCmdTarget::OnCmdMsg accepts a notification code on its own or
// packed with WM_COMMAND. A handler query returns the target and
// method instead of calling the method. See probe-mfc42-command.
fn on_cmd_msg(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let code = args[1];
    let update = code == messages::UPDATE_CODE;
    let notify = matches!(
        code >> 16,
        user32::message::WM_NOTIFY | messages::REFLECTED_NOTIFY
    );
    if !update && !notify && !matches!(code >> 16, 0 | 0x111 | messages::REFLECTED_COMMAND) {
        return Some(0);
    }
    let obj = cpu.ecx();
    let table = get(cpu, obj);
    if get(cpu, table.wrapping_add(12 * 4)) == 0 {
        return Some(0);
    }
    if update || notify {
        let vars = vec![UPDATE, obj, args[0], code, args[3], args[2]];
        return task::start(cpu, task::MFC42, vars, 0);
    }
    let vars = vec![TARGET, obj, args[0], code, args[3]];
    task::start(cpu, task::MFC42, vars, 0)
}

// Signature 12 takes no arguments. Signatures 2 and 13 receive the
// command ID, and the result of 2 is the command's. An update's take the
// CCmdUI (44), and the ID too (45). The ranges include their endpoints.
// See fixtures/probe-mfc42-command, fixtures/probe-mfc42-controls and
// fixtures/probe-mfc42-commands.
fn button_command(cpu: &mut Cpu, t: &mut Task, map: u32) -> Next {
    let target = t.var(1);
    let id = t.var(2);
    let (code, info, first_map) = match t.var(0) {
        UPDATE => (t.var(3), t.var(4), 6),
        TARGET => (t.var(3), t.var(4), 5),
        _ => (0, 0, 3),
    };
    let update = t.var(0) == UPDATE && code == messages::UPDATE_CODE;
    let notify = t.var(0) == UPDATE && !update;
    let (msg, code) = match code >> 16 {
        _ if update => (0x111, code),
        0 => (0x111, code),
        msg => (msg, code & 0xffff),
    };
    if map == 0 || t.vars[first_map..].contains(&map) || t.vars.len() >= first_map + 256 {
        return Next::Done(0);
    }
    let mut entry = get(cpu, map.wrapping_add(4));
    for _ in 0..4096 {
        if entry == 0 || cpu.bus.guest_faulted() {
            break;
        }
        let signature = get(cpu, entry.wrapping_add(16));
        if signature == 0 {
            break;
        }
        let command = if update {
            matches!(signature, 44 | 45)
        } else if notify {
            matches!(signature, 38..=41)
        } else {
            matches!(signature, 2 | 12 | 13 | 35)
        };
        if command
            && get(cpu, entry) == msg
            && get(cpu, entry.wrapping_add(4)) == code
            && get(cpu, entry.wrapping_add(8)) <= id
            && get(cpu, entry.wrapping_add(12)) >= id
        {
            let handler = get(cpu, entry.wrapping_add(20));
            if info != 0 {
                put(cpu, info, target);
                put(cpu, info.wrapping_add(4), handler);
                return Next::Done(1);
            }
            // A notification's handler gets the header and where its
            // result goes, after the ID for a range. The _EX ones, 39 and
            // 41, say whether they took it.
            if notify {
                let extra = t.var(5);
                if extra == 0 {
                    return Next::Done(0);
                }
                let result = get(cpu, extra);
                let header = get(cpu, extra.wrapping_add(4));
                let args = [id, header, result];
                let first = usize::from(signature <= 39);
                let step = if matches!(signature, 39 | 41) { 5 } else { 2 };
                cpu.set_ecx(target);
                return Next::call(handler, &args[first..], step);
            }
            if update {
                let ui = t.var(5);
                if ui == 0 {
                    return Next::Done(0);
                }
                let args = [ui, id];
                let count = if signature == 45 { 2 } else { 1 };
                cpu.set_ecx(target);
                return Next::call(handler, &args[..count], 4);
            }
            cpu.set_ecx(target);
            // ON_COMMAND_EX: the method says whether it took the command.
            if signature == 2 {
                return Next::call(handler, &[id], 5);
            }
            if signature == 13 {
                return Next::call(handler, &[id], 2);
            }
            // ON_CONTROL_REFLECT_EX: the method says whether the parent
            // still gets the notification.
            if signature == 35 {
                return Next::call(handler, &[], 3);
            }
            return Next::call(handler, &[], 2);
        }
        entry = entry.wrapping_add(24);
    }
    let base = get(cpu, map);
    if base == 0 || cpu.bus.guest_faulted() {
        return Next::Done(0);
    }
    t.vars.push(map);
    Next::call(base, &[], 1)
}

// An empty CString points just past a shared, locked CStringData.
// The program reads the length inline eight bytes before the text.
fn empty(cpu: &mut Cpu) -> u32 {
    let header = state() + 0x1200;
    put(cpu, header, u32::MAX);
    header + 12
}
fn string_ctor(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    let obj = cpu.ecx();
    let data = empty(cpu);
    put(cpu, obj, data);
    Some(obj)
}
fn release(cpu: &mut Cpu, obj: u32) {
    let data = get(cpu, obj);
    if data == 0 || data == empty(cpu) {
        return;
    }
    let header = data.wrapping_sub(12);
    let count = get(cpu, header) as i32;
    if count <= 1 {
        msvcrt::heap_free(cpu, header);
    } else {
        put(cpu, header, count as u32 - 1);
    }
}
fn string_dtor(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    release(cpu, cpu.ecx());
    Some(0)
}
fn assign(cpu: &mut Cpu, obj: u32, text: &[u8]) -> Option<u32> {
    write_string(cpu, obj, text, 0)
}
fn write_string(cpu: &mut Cpu, obj: u32, text: &[u8], minimum: u32) -> Option<u32> {
    let n = u32::try_from(text.len()).ok()?;
    let needed = minimum.max(n);
    let old = get(cpu, obj);
    let unique = get(cpu, old.wrapping_sub(12)) == 1;
    if needed == 0 && !unique {
        release(cpu, obj);
        let nil = empty(cpu);
        put(cpu, obj, nil);
        return Some(obj);
    }
    let data = if unique && get(cpu, old.wrapping_sub(4)) >= needed {
        old
    } else {
        // The small blocks leave room for subsequent assignments.
        let capacity = match needed {
            0..=64 => 64,
            65..=128 => 128,
            129..=256 => 256,
            257..=512 => 512,
            _ => needed,
        };
        let header = msvcrt::heap_alloc(cpu, capacity.checked_add(13)?)?;
        put(cpu, header, 1);
        put(cpu, header + 8, capacity);
        release(cpu, obj);
        put(cpu, obj, header + 12);
        header + 12
    };
    put(cpu, data.wrapping_sub(8), n);
    cpu.bus.guest_write_bytes(data, text);
    cpu.bus.guest_write_8(data.wrapping_add(n), 0);
    Some(obj)
}
fn string_assign(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let bytes = if args[0] == 0 {
        Vec::new()
    } else {
        msvcrt::cstr(cpu, args[0])?
    };
    assign(cpu, cpu.ecx(), &bytes)
}
fn load_string(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let text = resource_text(cpu, args[0])?;
    assign(cpu, cpu.ecx(), &text)?;
    Some(u32::from(!text.is_empty()))
}

// The ANSI startup probe uses derived objects with their own vtables.
// The list stores its node block size just after the chain head.
fn ptr_list(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let obj = cpu.ecx();
    init_list(cpu, obj, args[0], false);
    Some(obj)
}
fn object_list(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let obj = cpu.ecx();
    init_list(cpu, obj, args[0], true);
    Some(obj)
}
fn create_list(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    let obj = msvcrt::heap_alloc(cpu, 28)?;
    init_list(cpu, obj, 10, true);
    Some(obj)
}
fn init_list(cpu: &mut Cpu, obj: u32, size: u32, objects: bool) {
    let (offset, method) = if objects {
        (0x1260, "ObListClass")
    } else {
        (0x1240, "PtrListClass")
    };
    let class = address(cpu, method);
    put(cpu, state() + offset, class);
    put(cpu, obj, state() + offset);
    cpu.bus.guest_fill(obj.wrapping_add(4), 20, 0);
    put(cpu, obj.wrapping_add(24), size);
}
// A block begins with the next CPlex pointer. CPtrList uses the
// remaining space for a free list of (next, previous, data) nodes.
fn plex(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let size = args[1].checked_mul(args[2])?.checked_add(4)?;
    let block = msvcrt::heap_alloc(cpu, size)?;
    let next = get(cpu, args[0]);
    put(cpu, block, next);
    put(cpu, args[0], block);
    Some(block)
}
fn free_chain(cpu: &mut Cpu, mut first: u32) {
    while first != 0 {
        let next = get(cpu, first);
        if !msvcrt::heap_free(cpu, first) {
            break;
        }
        first = next;
    }
}
fn drop_chain(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    free_chain(cpu, cpu.ecx());
    Some(0)
}
fn add_head(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let node = add_node(cpu, true)?;
    if node != 0 {
        put(cpu, node.wrapping_add(8), args[0]);
    }
    Some(node)
}
// See fixtures/probe-mfc42-string-list.
fn add_tail(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let node = add_node(cpu, false)?;
    if node != 0 {
        put(cpu, node.wrapping_add(8), args[0]);
    }
    Some(node)
}
// A node at the list's head or tail, whose data the caller sets.
fn add_node(cpu: &mut Cpu, at_head: bool) -> Option<u32> {
    let obj = cpu.ecx();
    let mut node = get(cpu, obj.wrapping_add(16));
    if node == 0 {
        let count = get(cpu, obj.wrapping_add(24));
        if count == 0 {
            return Some(0);
        }
        let block = plex(cpu, &[obj.wrapping_add(20), count, 12])?;
        for i in (0..count).rev() {
            let at = block + 4 + 12 * i;
            put(cpu, at, node);
            node = at;
        }
    }
    let next = get(cpu, node);
    put(cpu, obj.wrapping_add(16), next);
    // The fields of the end that it joins and of the other end, and the
    // links that lead from it to its neighbor and back.
    let (near, far, out, back) = if at_head { (4, 8, 0, 4) } else { (8, 4, 4, 0) };
    let neighbor = get(cpu, obj.wrapping_add(near));
    put(cpu, node.wrapping_add(out), neighbor);
    put(cpu, node.wrapping_add(back), 0);
    if neighbor == 0 {
        put(cpu, obj.wrapping_add(far), node);
    } else {
        put(cpu, neighbor.wrapping_add(back), node);
    }
    put(cpu, obj.wrapping_add(near), node);
    let count = get(cpu, obj.wrapping_add(12));
    put(cpu, obj.wrapping_add(12), count.wrapping_add(1));
    Some(node)
}
// Find starts after a supplied position, even for duplicate objects.
// See fixtures/probe-mfc42-remove-head.
fn find_object(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let list = cpu.ecx();
    let start = if args[1] == 0 {
        list.wrapping_add(4)
    } else {
        args[1]
    };
    let mut node = get(cpu, start);
    let count = get(cpu, list.wrapping_add(12));
    for _ in 0..count {
        if node == 0 || get(cpu, node.wrapping_add(8)) == args[0] {
            return Some(node);
        }
        node = get(cpu, node);
    }
    Some(0)
}

fn remove_head(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    let list = cpu.ecx();
    let node = get(cpu, list.wrapping_add(4));
    unlink_object(cpu, list, node)
}

fn remove_at(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    unlink_object(cpu, cpu.ecx(), args[0])?;
    Some(0)
}

// The last removal releases the block chain. While other nodes
// remain, AddHead reuses the position we just removed. See
// fixtures/probe-mfc42-remove-head.
fn unlink_object(cpu: &mut Cpu, list: u32, node: u32) -> Option<u32> {
    let count = get(cpu, list.wrapping_add(12));
    if node == 0 || count == 0 {
        super::fatal(cpu, "MFC42 removal without a list position", None);
        return None;
    }
    let item = get(cpu, node.wrapping_add(8));
    if count == 1 {
        remove_all(cpu, &[])?;
    } else {
        let next = get(cpu, node);
        let prev = get(cpu, node.wrapping_add(4));
        if prev == 0 {
            put(cpu, list.wrapping_add(4), next);
        } else {
            put(cpu, prev, next);
        }
        if next == 0 {
            put(cpu, list.wrapping_add(8), prev);
        } else {
            put(cpu, next.wrapping_add(4), prev);
        }
        let free = get(cpu, list.wrapping_add(16));
        put(cpu, node, free);
        put(cpu, list.wrapping_add(16), node);
        put(cpu, list.wrapping_add(12), count - 1);
    }
    Some(item)
}
// Removing the nodes preserves the object type and block size.
// See fixtures/probe-mfc42-hierarchy.
fn remove_all(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    let obj = cpu.ecx();
    let chain = get(cpu, obj.wrapping_add(20));
    free_chain(cpu, chain);
    cpu.bus.guest_fill(obj.wrapping_add(4), 20, 0);
    Some(0)
}
fn drop_list(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    remove_all(cpu, &[])?;
    // Both destructors leave the same nonzero table address, distinct
    // from either live list.
    // See fixtures/probe-mfc42-hierarchy.
    put(cpu, cpu.ecx(), state() + DROPPED_OBJECT_TABLE);
    Some(0)
}
fn sync_object(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    let obj = cpu.ecx();
    let class = address(cpu, "SyncObjectClass");
    put(cpu, state() + 0x1280, class);
    put(cpu, obj, state() + 0x1280);
    put(cpu, obj.wrapping_add(4), 0);
    Some(obj)
}
fn drop_sync(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    let obj = cpu.ecx();
    let handle = get(cpu, obj.wrapping_add(4));
    put(cpu, obj, state() + 0x1280);
    if handle != 0 {
        return task::start(cpu, task::MFC42, vec![CLOSE, obj, handle], 0);
    }
    Some(0)
}

const LOCK: u32 = 32;
const UNLOCK: u32 = 33;
const EVENT: u32 = 34;
const WAIT: u32 = 35;
const CLOSE: u32 = 36;
const BEGIN_THREAD: u32 = 37;
const THREAD_ENTRY: u32 = 38;

// CSingleLock dispatches through the synchronization object's
// vtable. A program can supply its own critical section wrapper
// with no kernel handle. Only a successful unlock clears ownership.
fn single_lock(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let obj = cpu.ecx();
    let handle = get(cpu, args[0].wrapping_add(4));
    put(cpu, obj, args[0]);
    put(cpu, obj.wrapping_add(4), handle);
    put(cpu, obj.wrapping_add(8), 0);
    if args[1] == 0 {
        return Some(obj);
    }
    task::start(cpu, task::MFC42, vec![LOCK, obj, u32::MAX, 1], 0)
}
fn lock(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    task::start(cpu, task::MFC42, vec![LOCK, cpu.ecx(), args[0], 0], 0)
}
fn unlock(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    let obj = cpu.ecx();
    if get(cpu, obj.wrapping_add(8)) == 0 {
        return Some(1);
    }
    task::start(cpu, task::MFC42, vec![UNLOCK, obj], 0)
}
fn event(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let obj = cpu.ecx();
    let table = state() + 0x12a0;
    for (slot, name) in [(0, "EventClass"), (5, "EventWait"), (7, "EventRelease")] {
        let callback = address(cpu, name);
        put(cpu, table + slot * 4, callback);
    }
    put(cpu, obj, table);
    let vars = vec![EVENT, obj, args[3], args[1], args[0], args[2]];
    task::start(cpu, task::MFC42, vars, 0)
}
fn event_wait(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let handle = get(cpu, cpu.ecx().wrapping_add(4));
    task::start(cpu, task::MFC42, vec![WAIT, handle, args[0]], 0)
}
fn event_release(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    // Unlock leaves the event in its current state.
    Some(1)
}

// We start the worker suspended to initialize the measured fields
// and set the priority before invoking the callback. The buffer
// holds the supported fields, not a complete CWinThread.
fn begin_thread(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let obj = msvcrt::heap_alloc(cpu, 108)?;
    cpu.bus.guest_fill(obj, 108, 0);
    targets::init_fields(cpu, obj);
    put(cpu, obj + 40, 1);
    put(cpu, obj + 80, args[1]);
    put(cpu, obj + 84, args[0]);
    let vars = vec![BEGIN_THREAD, obj, args[2], args[3], args[4], args[5]];
    task::start(cpu, task::MFC42, vars, 0)
}
fn thread_entry(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    task::start(cpu, task::MFC42, vec![THREAD_ENTRY, args[0], 0], 0)
}

fn string_bytes(cpu: &mut Cpu, obj: u32) -> Option<Vec<u8>> {
    let data = get(cpu, obj);
    let len = get(cpu, data.wrapping_sub(8));
    msvcrt::bytes(cpu, data, len)
}
fn string_from_text(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let obj = string_ctor(cpu, &[])?;
    if (1..=0xffff).contains(&args[0]) {
        load_string(cpu, args)?;
        return Some(obj);
    }
    string_assign(cpu, args)
}
fn share(cpu: &mut Cpu, dest: u32, src: u32) -> Option<u32> {
    let data = get(cpu, src);
    let old = get(cpu, dest);
    if data == old {
        return Some(dest);
    }
    let refs = get(cpu, data.wrapping_sub(12)) as i32;
    if refs < 0 || (old != empty(cpu) && (get(cpu, old.wrapping_sub(12)) as i32) < 0) {
        let bytes = string_bytes(cpu, src)?;
        return assign(cpu, dest, &bytes);
    }
    put(cpu, data.wrapping_sub(12), refs as u32 + 1);
    release(cpu, dest);
    put(cpu, dest, data);
    Some(dest)
}
fn string_copy(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let obj = string_ctor(cpu, &[])?;
    share(cpu, obj, args[0])
}
fn string_share(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    share(cpu, cpu.ecx(), args[0])
}
fn string_lower(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    let obj = cpu.ecx();
    let bytes = string_bytes(cpu, obj)?;
    let len = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    assign(cpu, obj, &bytes)?;
    let data = get(cpu, obj);
    user32::text::char_lower_buff(cpu, &[data, len as u32])?;
    Some(obj)
}
// Find(char) skips double-byte characters but returns a byte offset.
// On Windows 98 SE even NUL is absent from an empty CString.
// See fixtures/probe-mfc42-find-char for the two runtime versions.
fn string_find_char(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let data = get(cpu, cpu.ecx());
    if get(cpu, data.wrapping_sub(8)) == 0 {
        return Some(u32::MAX);
    }
    let needle = args[0] & 0xff;
    let found = msvcrt::mbschr(cpu, &[data, needle])?;
    // The CRT helper stops before a trailing lead byte. Both MFC
    // versions reject that position when looking for NUL.
    if found == 0 || (needle == 0 && cpu.bus.guest_read_8(found) != 0) {
        return Some(u32::MAX);
    }
    Some(found - data)
}

fn string_find(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let data = get(cpu, cpu.ecx());
    let bytes = msvcrt::cstr(cpu, data)?;
    let needle = msvcrt::cstr(cpu, args[0])?;
    if needle.is_empty() {
        return Some(0);
    }
    Some(
        bytes
            .windows(needle.len())
            .position(|w| w == needle)
            .map_or(u32::MAX, |n| n as u32),
    )
}

// A CString returned by value has a hidden first argument pointing
// to the result object. Whole slices in the Windows 98 SE runtime
// share the source buffer. The earlier 4.21 runtime copied them.
fn slice(cpu: &mut Cpu, args: &[u32], left: bool) -> Option<u32> {
    let dest = args[0];
    let src = cpu.ecx();
    let bytes = string_bytes(cpu, src)?;
    let n = ((args[1] as i32).max(0) as usize).min(bytes.len());
    let out = if left { &bytes[..n] } else { &bytes[n..] };
    let nil = empty(cpu);
    put(cpu, dest, nil);
    if out.len() == bytes.len() {
        share(cpu, dest, src)
    } else {
        assign(cpu, dest, out)
    }
}
fn string_left(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    slice(cpu, args, true)
}
fn string_mid(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    slice(cpu, args, false)
}
// Preserve the stored length, including any embedded NUL. The
// non-member operators take the result pointer before both operands.
enum Part {
    Char,
    String,
}
impl Part {
    fn bytes(self, cpu: &mut Cpu, value: u32) -> Option<Vec<u8>> {
        match self {
            Self::Char => Some(vec![value as u8]),
            Self::String => string_bytes(cpu, value),
        }
    }
}
fn join(cpu: &mut Cpu, args: &[u32], first: Part, second: Part) -> Option<u32> {
    let mut bytes = first.bytes(cpu, args[1])?;
    bytes.extend(second.bytes(cpu, args[2])?);
    let nil = empty(cpu);
    put(cpu, args[0], nil);
    assign(cpu, args[0], &bytes)
}
// A variable-argument member takes this on the stack, before the
// format string. See fixtures/probe-mfc42-hierarchy.
fn string_format(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let format = msvcrt::cstr(cpu, args[1])?;
    format_bytes(cpu, args[0], &format)
}
fn format_bytes(cpu: &mut Cpu, dest: u32, format: &[u8]) -> Option<u32> {
    let at = msvcrt::varargs(cpu, 2);
    let fmt: Vec<_> = format.iter().copied().map(u16::from).collect();
    let mut list = msvcrt::format::Args { at };
    let text = msvcrt::format::printf(cpu, &fmt, &mut list, false)?;
    let bytes: Vec<_> = text
        .into_iter()
        .map(|c| c as u8)
        .take_while(|&b| b != 0)
        .collect();
    assign(cpu, dest, &bytes)
}
fn append_string(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let suffix = string_bytes(cpu, args[0])?;
    append_bytes(cpu, suffix)
}
fn append_text(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if args[0] == 0 {
        return Some(cpu.ecx());
    }
    let suffix = msvcrt::cstr(cpu, args[0])?;
    append_bytes(cpu, suffix)
}
fn append_bytes(cpu: &mut Cpu, suffix: Vec<u8>) -> Option<u32> {
    let obj = cpu.ecx();
    let mut bytes = string_bytes(cpu, obj)?;
    if suffix.is_empty() {
        return Some(obj);
    }
    bytes.extend(suffix);
    assign(cpu, obj, &bytes)
}
fn string_repeat(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let obj = string_ctor(cpu, &[])?;
    let len = (args[1] as i32).max(0) as u32;
    write_string(cpu, obj, &[], len)?;
    if len != 0 {
        let data = get(cpu, obj);
        cpu.bus.guest_fill(data, len as usize, args[0] as u8);
        cpu.bus.guest_write_8(data + len, 0);
        put(cpu, data - 8, len);
    }
    Some(obj)
}
fn string_concat(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let mut bytes = string_bytes(cpu, args[1])?;
    if args[2] != 0 {
        bytes.extend(msvcrt::cstr(cpu, args[2])?);
    }
    let nil = empty(cpu);
    put(cpu, args[0], nil);
    assign(cpu, args[0], &bytes)
}
fn string_prefix(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let mut bytes = if args[1] == 0 {
        Vec::new()
    } else {
        msvcrt::cstr(cpu, args[1])?
    };
    bytes.extend(string_bytes(cpu, args[2])?);
    let nil = empty(cpu);
    put(cpu, args[0], nil);
    assign(cpu, args[0], &bytes)
}
fn append_char(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let obj = cpu.ecx();
    let mut bytes = string_bytes(cpu, obj)?;
    bytes.push(args[0] as u8);
    assign(cpu, obj, &bytes)
}
fn string_buffer(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let obj = cpu.ecx();
    let text = string_bytes(cpu, obj)?;
    write_string(cpu, obj, &text, args[0])?;
    Some(get(cpu, obj))
}
fn release_buffer(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let data = get(cpu, cpu.ecx());
    let capacity = get(cpu, data.wrapping_sub(4));
    let count = if args[0] == u32::MAX {
        msvcrt::cstr_n(cpu, data, capacity as usize)?.len() as u32
    } else {
        args[0].min(capacity)
    };
    put(cpu, data.wrapping_sub(8), count);
    cpu.bus.guest_write_8(data.wrapping_add(count), 0);
    Some(0)
}
fn current_time(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    msvcrt::time(cpu, args)?;
    Some(args[0])
}
fn format_time(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let tm = msvcrt::localtime(cpu, &[cpu.ecx()])?;
    let nil = empty(cpu);
    put(cpu, args[0], nil);
    if tm == 0 {
        return Some(args[0]);
    }
    let buf = msvcrt::heap_alloc(cpu, 128)?;
    let text =
        msvcrt::strftime(cpu, &[buf, 128, args[1], tm]).and_then(|n| msvcrt::bytes(cpu, buf, n));
    msvcrt::heap_free(cpu, buf);
    assign(cpu, args[0], &text?)
}

// Each margin is independent. A rectangle can remain inverted.
// See fixtures/probe-mfc42-rect.
fn deflate_rect(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let rect = cpu.ecx();
    for (i, &margin) in args.iter().enumerate() {
        let p = rect.wrapping_add(i as u32 * 4);
        let edge = get(cpu, p);
        let delta = if i < 2 { margin } else { margin.wrapping_neg() };
        put(cpu, p, edge.wrapping_add(delta));
    }
    Some(0)
}

// AfxRegisterWndClass reuses one buffer for the generated name.
// Register the class once, then return the same name on later calls.
fn register_class(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[style, cursor, background, icon] = args else {
        unreachable!()
    };
    let module = module_state(cpu, &[])?;
    let instance = get(cpu, module + 8);
    let mut name = format!("Afx:{instance:x}:{style:x}");
    if cursor | background | icon != 0 {
        name.push_str(&format!(":{cursor:x}:{background:x}:{icon:x}"));
    }
    ensure_class(
        cpu,
        state() + 0x1120,
        name,
        instance,
        [style, icon, cursor, background],
    )
}

fn ensure_class(
    cpu: &mut Cpu,
    at: u32,
    name: String,
    instance: u32,
    [style, icon, cursor, background]: [u32; 4],
) -> Option<u32> {
    cpu.bus.guest_write_bytes(at, name.as_bytes());
    cpu.bus.guest_write_8(at + name.len() as u32, 0);
    let pid = process(cpu).id;
    let class = user32::Name::Text(name);
    if user32::class::find(user32::user(cpu), &class, instance, pid, false).is_none() {
        let wc = state() + 0x1160;
        let proc = user32::address_of(cpu, "DefWindowProcA");
        let fields = [style, proc, 0, 0, instance, icon, cursor, background, 0, at];
        for (i, value) in fields.into_iter().enumerate() {
            put(cpu, wc + i as u32 * 4, value);
        }
        if user32::class::register_class(cpu, &[wc])? == 0 {
            return Some(0);
        }
    }
    Some(at)
}

// The rectangle overload takes a CWnd parent. The coordinate
// overload takes the underlying HWND and HMENU (or child ID).
fn create_rect(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let rect = args[4];
    let x = get(cpu, rect);
    let y = get(cpu, rect.wrapping_add(4));
    let width = get(cpu, rect.wrapping_add(8)).wrapping_sub(x);
    let height = get(cpu, rect.wrapping_add(12)).wrapping_sub(y);
    let parent = hwnd(cpu, args[5]);
    create_window(
        cpu,
        &[
            args[0], args[1], args[2], args[3], x, y, width, height, parent, args[6], args[7],
        ],
    )
}
fn create_window(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let mut vars = vec![CREATE, cpu.ecx()];
    vars.extend_from_slice(&args[..10]);
    let module = module_state(cpu, &[])?;
    let instance = get(cpu, module + 8);
    vars.extend([instance, args[10]]);
    // A child created without an explicit class uses the stock MFC
    // window class.
    // See fixtures/probe-mfc42-child.
    let table = get(cpu, cpu.ecx());
    let asks = get(cpu, table.wrapping_add(25 * 4)) != 0;
    if !asks && args[1] == 0 && args[3] & WS_CHILD != 0 {
        vars[3] = windows::child_class(cpu)?;
        if vars[3] == 0 {
            return Some(0);
        }
    }
    task::start(cpu, task::MFC42, vars, 60)
}

fn attach_window(cpu: &mut Cpu, obj: u32, window: u32) -> Option<u32> {
    if !user32::user(cpu).is_window(window)
        || hwnd(cpu, obj) != 0
        || created_node(cpu, window).is_some()
    {
        return Some(0);
    }
    let node = msvcrt::heap_alloc(cpu, 12)?;
    let handler = address(cpu, "AttachedProc");
    let old = user32::window::set_window_long(cpu, &[window, (-4i32) as u32, handler])?;
    if old == 0 {
        msvcrt::heap_free(cpu, node);
        return Some(0);
    }
    link(cpu, WINDOWS, node, obj, window);
    put(cpu, obj.wrapping_add(32), window);
    put(cpu, obj.wrapping_add(44), old);
    Some(1)
}
// fixtures/probe-mfc42-attach: Attach only associates the handle.
// Unlike SubclassWindow it leaves the window procedure alone, so
// even destruction by USER does not automatically detach the CWnd.
fn wnd_attach(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let obj = cpu.ecx();
    let window = args[0];
    if window == 0 {
        return Some(0);
    }
    if let Some(node) = created_node(cpu, window) {
        put(cpu, node.wrapping_add(4), obj);
    } else {
        let node = msvcrt::heap_alloc(cpu, 12)?;
        link(cpu, WINDOWS, node, obj, window);
    }
    put(cpu, obj.wrapping_add(32), window);
    Some(1)
}

fn wnd_detach(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    let obj = cpu.ecx();
    let window = hwnd(cpu, obj);
    // Removing an older wrapper drops the current mapping as well.
    if window != 0 {
        if let Some(node) = created_node(cpu, window) {
            forget_node(cpu, WINDOWS, node);
        }
        put(cpu, obj.wrapping_add(32), 0);
    }
    Some(window)
}

fn subclass(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let obj = cpu.ecx();
    if let Some(vars) = windows::subclass(cpu, obj, args[0], 1) {
        return task::start(cpu, task::MFC42, vars, 0);
    }
    attach_window(cpu, obj, args[0])
}
fn unsubclass(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    let obj = cpu.ecx();
    let window = hwnd(cpu, obj);
    let Some(node) = created_node(cpu, window) else {
        return Some(0);
    };
    let old = get(cpu, obj.wrapping_add(44));
    user32::window::set_window_long(cpu, &[window, (-4i32) as u32, old])?;
    forget_node(cpu, WINDOWS, node);
    put(cpu, obj.wrapping_add(32), 0);
    put(cpu, obj.wrapping_add(44), 0);
    Some(window)
}
fn destroy_window(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    let window = hwnd(cpu, cpu.ecx());
    user32::window::destroy_window(cpu, &[window])
}
fn create_child(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let mut extended = [0; 8];
    extended[1..].copy_from_slice(args);
    create_rect(cpu, &extended)
}
fn modify_style_ex(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    change_style(cpu, args, user32::window::GWL_EXSTYLE as u32)
}
fn modify_style(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    change_style(cpu, args, user32::window::GWL_STYLE as u32)
}
fn change_style(cpu: &mut Cpu, args: &[u32], index: u32) -> Option<u32> {
    let window = hwnd(cpu, cpu.ecx());
    let old = user32::window::get_window_long(cpu, &[window, index])?;
    let new = (old & !args[0]) | args[1];
    if old == new {
        return Some(0);
    }
    // SetWindowLong sends style notifications before returning its old
    // value. Resume here to report the change, even for an old zero.
    let vars = vec![STYLE, window, index, new, args[2]];
    task::start(cpu, task::MFC42, vars, 0)
}
fn show_window(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let window = hwnd(cpu, cpu.ecx());
    user32::window::show_window(cpu, &[window, args[0]])
}
fn center(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let window = hwnd(cpu, cpu.ecx());
    let over = hwnd(cpu, args[0]);
    let args = centered(cpu, window, over);
    user32::window::set_window_pos(cpu, &args)
}

/// SetWindowPos's arguments that center a window over another, or without
/// one over its owner, or the parent of a child.
fn centered(cpu: &mut Cpu, window: u32, over: u32) -> [u32; 7] {
    let work = user32::sysparams::work_area(cpu);
    let user = user32::user(cpu);
    let rect = user.screen_rect(window);
    // Child placement is relative to the parent client area. Clamp
    // in screen coordinates first, then convert for SetWindowPos.
    let (work, bounds, left, top) = if user.is_child_window(window) {
        let work = user.screen_client(user.parent(window));
        let bounds = if over == 0 { work } else { user.screen_client(over) };
        (work, bounds, work.left, work.top)
    } else {
        // A hidden or minimized window doesn't count.
        let owner = user.window(window).map_or(0, |w| w.owner);
        let over = if over == 0 { owner } else { over };
        let shown = user
            .window(over)
            .is_some_and(|w| w.style & (WS_VISIBLE | WS_MINIMIZE) == WS_VISIBLE);
        let bounds = if shown { user.screen_rect(over) } else { work };
        (work, bounds, 0, 0)
    };
    let x = bounds.left + bounds.width() / 2 - rect.width() / 2;
    let y = bounds.top + bounds.height() / 2 - rect.height() / 2;
    let x = x.min(work.right - rect.width()).max(work.left) - left;
    let y = y.min(work.bottom - rect.height()).max(work.top) - top;
    let flags = SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE;
    [window, 0, x as u32, y as u32, 0, 0, flags]
}
fn create_object(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    let factory = get(cpu, cpu.ecx().wrapping_add(12));
    if factory == 0 {
        return Some(0);
    }
    task::start(cpu, task::MFC42, vec![FACTORY, factory], 0)
}
const FACTORY: u32 = 12;
const WINDOWS: u32 = 0x1190;
const DCS: u32 = 0x1194;
const TEMP_WINDOWS: u32 = 0x1198;
const TEMP_DCS: u32 = 0x119c;
const GDI_OBJECTS: u32 = 0x11a0;
const TEMP_GDI: u32 = 0x11a4;
fn link(cpu: &mut Cpu, map: u32, node: u32, obj: u32, handle: u32) {
    let head = state() + map;
    let next = get(cpu, head);
    put(cpu, node, next);
    put(cpu, node + 4, obj);
    put(cpu, node + 8, handle);
    put(cpu, head, node);
}
fn created_node(cpu: &mut Cpu, window: u32) -> Option<u32> {
    find_node(cpu, WINDOWS, window)
}

// FromHandle never owns a borrowed HWND or HDC. Permanent wrappers
// take precedence, even if a temporary wrapper already exists.
fn from_handle(cpu: &mut Cpu, handle: u32, map: u32) -> Option<u32> {
    if handle == 0 {
        return Some(0);
    }
    let temp = match map {
        WINDOWS => TEMP_WINDOWS,
        DCS => TEMP_DCS,
        _ => TEMP_GDI,
    };
    if let Some(node) = find_node(cpu, map, handle)
        .or_else(|| (map == WINDOWS).then(|| attachment(cpu, handle)).flatten())
    {
        return Some(get(cpu, node + 4));
    }
    if let Some(node) = find_node(cpu, temp, handle) {
        // Detach clears the handle fields. A subsequent
        // lookup returns the same wrapper with its handles restored.
        let obj = get(cpu, node + 4);
        if map == WINDOWS {
            put(cpu, obj + 32, handle);
        } else if map == DCS {
            put(cpu, obj + 4, handle);
            put(cpu, obj + 8, handle);
        } else if map == GDI_OBJECTS && get(cpu, obj + 4) == 0 {
            put(cpu, obj + 4, handle);
        }
        return Some(obj);
    }
    let node = msvcrt::heap_alloc(cpu, 12 + 64)?;
    let obj = node + 12;
    cpu.bus.guest_fill(obj, 64, 0);
    if map != WINDOWS {
        let class = if map == DCS { TEMP_DC } else { TEMP_OBJECT };
        class.init(cpu, obj);
        put(cpu, obj + 4, handle);
        if map == DCS {
            put(cpu, obj + 8, handle);
        }
    } else {
        targets::init_fields(cpu, obj);
        let table = window_table(cpu);
        put(cpu, obj, table);
        put(cpu, obj + 32, handle);
    }
    link(cpu, temp, node, obj, handle);
    Some(obj)
}
fn dc_from_handle(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    from_handle(cpu, args[0], DCS)
}
fn window_from_handle(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    from_handle(cpu, args[0], WINDOWS)
}
fn gdi_from_handle(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    from_handle(cpu, args[0], GDI_OBJECTS)
}
// Virtual slot zero reports the dynamic class. Keep one stable table
// and CRuntimeClass per measured wrapper, including the two temporary
// types. The record's first four fields are name, size, schema and
// creation function. Client and paint DCs require an owner.
struct GraphicsClass(u32, &'static [u8], u32, Option<&'static str>);

const DC: GraphicsClass = GraphicsClass(0, b"CDC\0", 16, Some("CreateCDC"));
const TEMP_DC: GraphicsClass = GraphicsClass(1, b"CTempDC\0", 16, Some("CreateTempDC"));
const TEMP_OBJECT: GraphicsClass = GraphicsClass(2, b"CTempGdiObject\0", 8, Some("CreateTempGDI"));
const CLIENT_DC: GraphicsClass = GraphicsClass(3, b"CClientDC\0", 20, None);
const PAINT_DC: GraphicsClass = GraphicsClass(4, b"CPaintDC\0", 84, None);

impl GraphicsClass {
    fn init(&self, cpu: &mut Cpu, obj: u32) {
        let table = state() + 0x900 + self.0 * 0x100;
        let class = table + 0xc0;
        let name = class + 0x20;
        // The three public DC types share their exported descriptors
        // with callers. Temporary wrappers have private descriptors.
        let method = address(
            cpu,
            match self.0 {
                0 => "DCClass",
                3 => "ClientDCClass",
                4 => "PaintDCClass",
                _ => "GraphicsRuntimeClass",
            },
        );
        let factory = self.3.map_or(0, |f| address(cpu, f));
        put(cpu, table, method);
        if self.0 != TEMP_OBJECT.0 {
            for (slot, name) in [
                (9, "CDC_SaveDC"),
                (10, "CDC_RestoreDC"),
                (11, "CDC_SelectStockObject"),
                (12, "CDC_SelectFont"),
                (13, "CDC_SetBkColor"),
                (14, "CDC_SetTextColor"),
                (25, "CDC_TextOut"),
                (28, "CDC_DrawText"),
            ] {
                let callback = address(cpu, name);
                put(cpu, table + slot * 4, callback);
            }
        }
        if self.0 == DC.0 {
            let destroy = address(cpu, "DeleteCDC");
            put(cpu, table + 4, destroy);
        }
        if self.0 == TEMP_DC.0 || self.0 == TEMP_OBJECT.0 {
            let parent = if self.0 == TEMP_DC.0 {
                "DCClass"
            } else {
                "GdiClass"
            };
            let base = address(cpu, parent);
            put(cpu, class, name);
            put(cpu, class + 4, self.2);
            put(cpu, class + 8, 0xffff);
            put(cpu, class + 12, factory);
            put(cpu, class + 16, base);
            cpu.bus.guest_write_bytes(name, self.1);
        }
        put(cpu, obj, table);
    }

    fn create(&self, cpu: &mut Cpu) -> Option<u32> {
        let obj = msvcrt::heap_alloc(cpu, self.2)?;
        cpu.bus.guest_fill(obj, self.2 as usize, 0);
        self.init(cpu, obj);
        Some(obj)
    }
}

fn create_gdi(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    let obj = msvcrt::heap_alloc(cpu, 8)?;
    let table = state() + 0x11e0;
    let class = address(cpu, "GdiClass");
    put(cpu, table, class);
    put(cpu, obj, table);
    put(cpu, obj + 4, 0);
    Some(obj)
}

fn graphics_class(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(get(cpu, cpu.ecx()).wrapping_add(0xc0))
}
fn dc_ctor(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    let obj = cpu.ecx();
    DC.init(cpu, obj);
    cpu.bus.guest_fill(obj.wrapping_add(4), 12, 0);
    Some(obj)
}
// A CDC owns its memory DC until Detach.
fn release_dc_handle(cpu: &mut Cpu) -> Option<()> {
    let dc = detach_graphics(cpu, DCS);
    if dc != 0 {
        super::gdi32::dc::delete_dc(cpu, &[dc])?;
    }
    Some(())
}

// Only the attached cases clear last error. The final table matches
// a destroyed CUIntArray. See fixtures/probe-mfc42-dc-dtor.
fn dc_dtor(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    let obj = cpu.ecx();
    if get(cpu, obj.wrapping_add(4)) != 0 {
        release_dc_handle(cpu)?;
        super::set_last_error(cpu, 0);
    }
    put(cpu, obj, state() + DROPPED_OBJECT_TABLE);
    Some(0)
}

fn delete_dc_wrapper(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let obj = cpu.ecx();
    release_dc_handle(cpu)?;
    if args[0] & 1 != 0 {
        msvcrt::heap_free(cpu, obj);
    }
    Some(obj)
}
fn attach_graphics(cpu: &mut Cpu, handle: u32, map: u32) -> Option<u32> {
    let obj = cpu.ecx();
    // An object takes another handle than the one it holds, which stays
    // mapped to it and isn't deleted (fixtures/probe-mfc42-file-table).
    if handle == 0 {
        return Some(0);
    }
    if let Some(node) = find_node(cpu, map, handle) {
        // A second wrapper replaces the permanent mapping.
        put(cpu, node.wrapping_add(4), obj);
    } else {
        let node = msvcrt::heap_alloc(cpu, 12)?;
        link(cpu, map, node, obj, handle);
    }
    put(cpu, obj.wrapping_add(4), handle);
    if map == DCS {
        put(cpu, obj.wrapping_add(8), handle);
    }
    Some(1)
}
fn dc_attach(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    attach_graphics(cpu, args[0], DCS)
}
fn gdi_attach(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    attach_graphics(cpu, args[0], GDI_OBJECTS)
}
fn detach_graphics(cpu: &mut Cpu, map: u32) -> u32 {
    let obj = cpu.ecx();
    let handle = get(cpu, obj.wrapping_add(4));
    // Removing the older of two wrappers also clears the handle
    // mapping. The newer object keeps its fields until detached.
    if let Some(node) = find_node(cpu, map, handle) {
        forget_node(cpu, map, node);
    }
    put(cpu, obj.wrapping_add(4), 0);
    if map == DCS {
        put(cpu, obj.wrapping_add(8), 0);
    }
    handle
}
fn dc_detach(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(detach_graphics(cpu, DCS))
}
// DeleteDC deletes the DC and lets go of it. Without one it does nothing,
// not even to the last error. See fixtures/probe-mfc42-string-list.
fn dc_delete(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    if get(cpu, cpu.ecx().wrapping_add(4)) == 0 {
        return Some(0);
    }
    let dc = detach_graphics(cpu, DCS);
    let deleted = super::gdi32::dc::delete_dc(cpu, &[dc])?;
    super::set_last_error(cpu, 0);
    Some(deleted)
}
fn gdi_detach(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    let handle = detach_graphics(cpu, GDI_OBJECTS);
    // An empty wrapper retains the caller's last error.
    if handle != 0 {
        super::set_last_error(cpu, 0);
    }
    Some(handle)
}
fn gdi_delete(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    let handle = detach_graphics(cpu, GDI_OBJECTS);
    if handle == 0 {
        return Some(0);
    }
    super::gdi32::record::delete(cpu, &[handle])
}
// A CDC can measure with a different context from the one it draws
// into. Both get the new attribute. The old value comes from the
// attribute context if present, otherwise from the drawing DC.
fn change_attribute(cpu: &mut Cpu, value: u32, apply: Handler) -> Option<u32> {
    let obj = cpu.ecx();
    let draw = get(cpu, obj.wrapping_add(4));
    let attr = get(cpu, obj.wrapping_add(8));
    if attr == 0 {
        return apply(cpu, &[draw, value]);
    }
    if draw != attr {
        apply(cpu, &[draw, value])?;
    }
    apply(cpu, &[attr, value])
}
// See fixtures/probe-mfc42-intro-draw for signed, independent axes.
fn normalize_rect(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    let rect = cpu.ecx();
    for start in [rect, rect.wrapping_add(4)] {
        let end = start.wrapping_add(8);
        let a = get(cpu, start) as i32;
        let b = get(cpu, end) as i32;
        if a > b {
            put(cpu, start, b as u32);
            put(cpu, end, a as u32);
        }
    }
    Some(0)
}

fn brush_ctor(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let obj = cpu.ecx();
    let table = state() + 0x11e8;
    let delete = address(cpu, "DeleteBrush");
    put(cpu, table + 4, delete);
    let class = address(cpu, "BrushClass");
    put(cpu, table, class);
    put(cpu, obj, table);
    put(cpu, obj.wrapping_add(4), 0);
    let handle = super::gdi32::create_solid_brush(cpu, args)?;
    if gdi_attach(cpu, &[handle])? != 0 {
        super::set_last_error(cpu, 0);
    }
    Some(obj)
}

fn delete_brush(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let obj = cpu.ecx();
    let handle = get(cpu, obj.wrapping_add(4));
    if handle != 0 {
        // Detach the wrapper even when a current or saved selection
        // keeps the solid brush alive after deselection.
        let gdi = &cpu.bus.win32.gdi;
        let solid = gdi.brush(handle).is_some_and(|b| b.style == super::gdi32::BS_SOLID);
        if solid && super::gdi32::dc::selected_anywhere(gdi, handle)
        {
            detach_graphics(cpu, GDI_OBJECTS);
        } else {
            gdi_delete(cpu, &[])?;
        }
        super::set_last_error(cpu, 0);
    }
    put(cpu, obj, state() + DROPPED_OBJECT_TABLE);
    if args[0] & 1 != 0 {
        msvcrt::heap_free(cpu, obj);
    }
    Some(obj)
}

// CPen(style, width, color).
const PEN_TABLE: u32 = 0xec0;
fn pen_ctor(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let obj = cpu.ecx();
    let table = state() + PEN_TABLE;
    let class = address(cpu, "PenClass");
    let delete = address(cpu, "DeletePen");
    put(cpu, table, class);
    put(cpu, table + 4, delete);
    put(cpu, obj, table);
    put(cpu, obj.wrapping_add(4), 0);
    let handle = super::gdi32::create_pen(cpu, args)?;
    if gdi_attach(cpu, &[handle])? != 0 {
        super::set_last_error(cpu, 0);
    }
    Some(obj)
}

// A closed handle contributes no level and leaves last error alone.
// A fresh CDC returns zero on the Windows 98 SE system runtime.
fn save_level(cpu: &mut Cpu, handle: u32) -> Option<u32> {
    if cpu.bus.win32.gdi.dc(handle).is_none() {
        return Some(0);
    }
    super::gdi32::dc::save_dc(cpu, &[handle])
}

fn save_dc(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    let obj = cpu.ecx();
    let draw = get(cpu, obj.wrapping_add(4));
    let attr = get(cpu, obj.wrapping_add(8));
    let level = save_level(cpu, attr)?;
    if draw != attr && save_level(cpu, draw)? != 0 {
        return Some(u32::MAX);
    }
    Some(level)
}

// Windows 98 SE returns the restored level for an output-only CDC.
// Zero, absolute or resolved, restores the first state. Keep this
// policy local to MFC, away from metafile playback's private stacks.
fn restore_level(cpu: &mut Cpu, handle: u32, request: i32) -> Option<u32> {
    use super::gdi32::dc;
    let Some(context) = cpu.bus.win32.gdi.dc(handle) else {
        return Some(0);
    };
    if !matches!(context.kind, dc::MEMORY | dc::DISPLAY | dc::WINDOW | dc::INFO) {
        return dc::restore_dc(cpu, &[handle, request as u32]);
    }
    let depth = context.saved.len() as i32;
    let index = if request < 0 {
        depth + request + 1
    } else {
        request
    };
    let level = if index == 0 { 1 } else { index };
    if level <= 0 || level > depth {
        return Some(0);
    }
    let restored = dc::restore_dc(cpu, &[handle, level as u32])?;
    Some(if restored == 0 { 0 } else { level as u32 })
}

fn restore_dc(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let obj = cpu.ecx();
    let draw = get(cpu, obj.wrapping_add(4));
    let attr = get(cpu, obj.wrapping_add(8));
    if draw == 0 {
        return Some(u32::from(attr == 0));
    }
    let result = restore_level(cpu, draw, args[0] as i32)?;
    if attr == 0 || result == 0 {
        return Some(result);
    }
    let restored = attr == draw || restore_level(cpu, attr, args[0] as i32)? != 0;
    Some(u32::from(restored))
}

fn background_mode(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    change_attribute(cpu, args[0], super::gdi32::dc::set_bk_mode)
}
// Unlike SelectPen, ordinal 5785 takes a raw DC and object handle.
// See fixtures/probe-mfc42-select-object for the previous wrapper
// and last error on successful bitmap and pen selections.
fn select_object(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let old = super::gdi32::dc::select_object(cpu, args)?;
    let wrapper = from_handle(cpu, old, GDI_OBJECTS)?;
    if wrapper != 0 {
        super::set_last_error(cpu, 0);
    }
    Some(wrapper)
}

// MFC selects a palette on the output DC only, even when the CDC
// has a separate attribute DC. See fixtures/probe-mfc42-gdi-lifetime.
fn select_palette(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let obj = cpu.ecx();
    let draw = get(cpu, obj.wrapping_add(4));
    // An empty wrapper or deleted palette must not mark the window
    // for a palette notification when minimized on an 8-bit display.
    let handle = if args[0] == 0 {
        0
    } else {
        get(cpu, args[0].wrapping_add(4))
    };
    if draw == 0 || cpu.bus.win32.gdi.palette(handle).is_none() {
        super::set_last_error(cpu, 0);
        return Some(0);
    }
    let old = super::gdi32::palette::select_palette(cpu, &[draw, handle, args[1]])?;
    let wrapper = from_handle(cpu, old, GDI_OBJECTS)?;
    super::set_last_error(cpu, 0);
    Some(wrapper)
}

// Each selection clears last error, even one that selects nothing. See
// fixtures/probe-mfc42-members.
fn select_both(cpu: &mut Cpu, handle: u32) -> Option<u32> {
    let old = change_attribute(cpu, handle, super::gdi32::dc::select_object)?;
    let wrapper = from_handle(cpu, old, GDI_OBJECTS)?;
    super::set_last_error(cpu, 0);
    Some(wrapper)
}

fn select_stock_object(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let handle = super::gdi32::get_stock_object(cpu, args)?;
    select_both(cpu, handle)
}

fn select_graphics_object(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if args[0] == 0 {
        super::set_last_error(cpu, 0);
        return Some(0);
    }
    let handle = get(cpu, args[0].wrapping_add(4));
    select_both(cpu, handle)
}
// A CDC draws on its output context. When a separate attribute
// context is present, positions stay in step but pixels do not.
// See fixtures/probe-mfc42-drawing.
fn text_out(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let output = get(cpu, cpu.ecx().wrapping_add(4));
    let &[x, y, text, count] = args else {
        unreachable!()
    };
    super::gdi32::font::text_out(cpu, &[output, x, y, text, count])
}
fn draw_text(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let output = get(cpu, cpu.ecx().wrapping_add(4));
    let &[text, count, rect, flags] = args else {
        unreachable!()
    };
    user32::text::draw_text(cpu, &[output, text, count, rect, flags])
}
fn move_to(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let obj = cpu.ecx();
    let output = get(cpu, obj.wrapping_add(4));
    let attr = get(cpu, obj.wrapping_add(8));
    let &[old, x, y] = args else { unreachable!() };
    super::gdi32::draw::move_to_ex(cpu, &[output, x, y, old])?;
    if attr != 0 && attr != output {
        super::gdi32::draw::move_to_ex(cpu, &[attr, x, y, old])?;
    }
    Some(old)
}
fn line_to(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let obj = cpu.ecx();
    let output = get(cpu, obj.wrapping_add(4));
    let attr = get(cpu, obj.wrapping_add(8));
    let success = super::gdi32::draw::line_to(cpu, &[output, args[0], args[1]])?;
    if attr != 0 && attr != output {
        super::gdi32::draw::move_to_ex(cpu, &[attr, args[0], args[1], 0])?;
    }
    Some(success)
}
// Unlike pen selection, alignment in the 6.00 runtime returns the
// GDI error value if there is no attribute context.
fn set_text_align(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let obj = cpu.ecx();
    let output = get(cpu, obj.wrapping_add(4));
    let attr = get(cpu, obj.wrapping_add(8));
    if attr != output {
        super::gdi32::dc::set_text_align(cpu, &[output, args[0]])?;
    }
    super::gdi32::dc::set_text_align(cpu, &[attr, args[0]])
}
fn clear_temporaries(cpu: &mut Cpu) {
    lists::clear_temporaries(cpu);
    for map in [TEMP_WINDOWS, TEMP_DCS, TEMP_GDI] {
        let head = state() + map;
        let mut node = get(cpu, head);
        put(cpu, head, 0);
        let mut seen = std::collections::HashSet::new();
        while node != 0 && seen.insert(node) {
            let next = get(cpu, node);
            msvcrt::heap_free(cpu, node);
            node = next;
        }
    }
}

// CClientDC and CPaintDC acquire the DC and return it at destruction.
// BeginPaint can call the window procedure before it returns.
const ACQUIRE_DC: u32 = 13;
fn acquire(cpu: &mut Cpu, window: u32, paint: bool) -> Option<u32> {
    let obj = cpu.ecx();
    let owner = hwnd(cpu, window);
    let class = if paint { PAINT_DC } else { CLIENT_DC };
    class.init(cpu, obj);
    cpu.bus.guest_fill(obj.wrapping_add(4), 12, 0);
    put(cpu, obj.wrapping_add(16), owner);
    task::start(
        cpu,
        task::MFC42,
        vec![ACQUIRE_DC, obj, owner, u32::from(paint)],
        0,
    )
}
fn client_dc(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    acquire(cpu, args[0], false)
}
fn paint_dc(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    acquire(cpu, args[0], true)
}
fn release_dc(cpu: &mut Cpu, paint: bool) -> Option<u32> {
    let obj = cpu.ecx();
    let dc = detach_graphics(cpu, DCS);
    let owner = get(cpu, obj.wrapping_add(16));
    if paint {
        user32::paint::end_paint(cpu, &[owner, obj.wrapping_add(20)])
    } else {
        user32::paint::release_dc(cpu, &[owner, dc])
    }
}
fn drop_client_dc(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    release_dc(cpu, false)
}
fn drop_paint_dc(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    release_dc(cpu, true)
}

fn find_node(cpu: &mut Cpu, map: u32, window: u32) -> Option<u32> {
    let mut node = get(cpu, state() + map);
    let mut seen = std::collections::HashSet::new();
    while node != 0 && seen.insert(node) {
        if get(cpu, node.wrapping_add(8)) == window {
            return Some(node);
        }
        node = get(cpu, node);
    }
    None
}

fn forget_node(cpu: &mut Cpu, map: u32, node: u32) {
    let mut link = state() + map;
    let mut seen = std::collections::HashSet::new();
    loop {
        let p = get(cpu, link);
        if p == 0 || !seen.insert(p) {
            break;
        }
        if p == node {
            let next = get(cpu, p);
            put(cpu, link, next);
            msvcrt::heap_free(cpu, node);
            break;
        }
        link = p;
    }
}

fn attached_proc(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let node = created_node(cpu, args[0])?;
    let obj = get(cpu, node + 4);
    // Last error is 0 when a handler starts, and after a message that no
    // map has. See fixtures/probe-mfc42-signatures.
    super::set_last_error(cpu, 0);
    let vars = vec![ATTACHED, obj, args[1], args[2], args[3], node, args[0]];
    task::start(cpu, task::MFC42, vars, 12)
}

// The same MSG is visible throughout a nested SendMessage. Restore
// the enclosing callback before returning to guest code, even when it
// keeps the pointer and never calls GetCurrentMessage a second time.
// See fixtures/probe-mfc42-current.
const MESSAGES: u32 = 0x11a8;

// Thread teardown may run in another process. Use the owning process's
// memory for both the list and the allocation, as for Winsock buffers.
pub(super) fn drop_message(bus: &mut crate::bus::Bus, p: usize, tid: u32) {
    let process = &bus.win32.processes[p];
    if !process
        .modules
        .iter()
        .any(|m| m.base == DLL.base && m.flags & super::loader::BUILTIN != 0)
    {
        return;
    }
    let mut link = state() + MESSAGES;
    let mut seen = std::collections::HashSet::new();
    while let Some(node) = process.memory.read_32(bus, link) {
        if node == 0 || !seen.insert(node) {
            break;
        }
        if process.memory.read_32(bus, node.wrapping_add(8)) == Some(tid) {
            let Some(next) = process.memory.read_32(bus, node) else {
                break;
            };
            let mut owner = std::mem::take(&mut bus.win32.processes[p]);
            if owner.memory.write_32(bus, link, next).is_some() {
                owner.heap.free(&owner.memory, bus, node);
            }
            bus.win32.processes[p] = owner;
            break;
        }
        link = node;
    }
}

fn message_slot(cpu: &mut Cpu) -> Option<u32> {
    let tid = user32::current_tid(cpu);
    find_node(cpu, MESSAGES, tid).map(|p| p + 12)
}

fn set_message(cpu: &mut Cpu, msg: u32, args: &[u32]) {
    // A nested call can detach the CWnd. Older callbacks saved only
    // the object, so only those need to look the handle up again.
    let window = args.get(6).copied().unwrap_or_else(|| hwnd(cpu, args[1]));
    put(cpu, msg, window);
    for i in 0..3 {
        put(cpu, msg + 4 + i * 4, args[2 + i as usize]);
    }
}

fn restore_message(cpu: &mut Cpu, msg: u32) {
    let vars = task::current_vars(cpu, task::MFC42, |v| {
        v.len() >= 5 && matches!(v[0], ATTACHED | CONTROL)
    });
    if let Some(args) = vars {
        set_message(cpu, msg, &args);
    } else {
        cpu.bus.guest_fill(msg, 28, 0);
    }
}

fn current_message(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    // Allocate a record only on threads that ask for one.
    let msg = if let Some(msg) = message_slot(cpu) {
        msg
    } else {
        let tid = user32::current_tid(cpu);
        let node = super::with_process(cpu, |p, bus| p.heap.alloc(&mut p.memory, bus, 40))?;
        link(cpu, MESSAGES, node, node + 12, tid);
        node + 12
    };
    // A handler may have unwound without returning through step.
    restore_message(cpu, msg);
    let time = user32::message::get_message_time(cpu, &[])?;
    let pos = user32::message::get_message_pos(cpu, &[])?;
    put(cpu, msg + 16, time);
    put(cpu, msg + 20, pos as i16 as u32);
    put(cpu, msg + 24, (pos >> 16) as i16 as u32);
    Some(msg)
}

/// CWnd::Default: the message that the thread is handling, whichever
/// object got it, goes to this object's window. Outside one it is a
/// message of zeros. fixtures/probe-mfc42-commands shows this for the
/// messages that WindowProc offers to a control.
fn default_message(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    let obj = cpu.ecx();
    let window = hwnd(cpu, obj);
    let [msg, wp, lp] = messages::last_message(cpu);
    if let Some(vars) = windows::default(cpu, obj, [msg, wp, lp]) {
        return task::start(cpu, task::MFC42, vars, 0);
    }
    let old = saved_proc(cpu, obj);
    user32::message::call_window_proc(cpu, &[old, window, msg, wp, lp])
}

/// The procedure that a window had before its object. An object that
/// only has the handle, by CWnd::Attach, saved none.
fn saved_proc(cpu: &mut Cpu, obj: u32) -> u32 {
    match get(cpu, obj.wrapping_add(44)) {
        0 => user32::address_of(cpu, "DefWindowProcA"),
        old => old,
    }
}

const CREATE: u32 = 10;
const ATTACHED: u32 = 11;
fn position_window(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let window = hwnd(cpu, cpu.ecx());
    let after = hwnd(cpu, args[0]);
    user32::window::set_window_pos(
        cpu,
        &[window, after, args[1], args[2], args[3], args[4], args[5]],
    )
}
fn move_window(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let window = hwnd(cpu, cpu.ecx());
    user32::window::move_window(cpu, &[window, args[0], args[1], args[2], args[3], args[4]])
}

fn on_idle(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if args[0] == 0 {
        return Some(1);
    }
    clear_temporaries(cpu);
    Some(0)
}

const RUN: u32 = 14;
const PUMP: u32 = 15;
const PRE_TRANSLATE: u32 = 16;
const MAP_MESSAGE: u32 = 17;
const BUTTON: u32 = 18;
const PARSE: u32 = 19;
const STYLE: u32 = 31;

fn run(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    task::start(cpu, task::MFC42, vec![RUN, cpu.ecx()], 0)
}
/// Whether the thread's object has a virtual IsIdleMessage. One from an
/// older state doesn't.
fn asks_idle(cpu: &mut Cpu, obj: u32) -> bool {
    let table = get(cpu, obj);
    get(cpu, table.wrapping_add(thread::IS_IDLE_MESSAGE * 4)) != 0
}
fn pump(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    task::start(cpu, task::MFC42, vec![PUMP, cpu.ecx()], 0)
}
fn pre_translate(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let target = get(cpu, args[0]);
    task::start(
        cpu,
        task::MFC42,
        vec![PRE_TRANSLATE, cpu.ecx(), args[0], target],
        0,
    )
}
// The base window in the pump probe leaves ordinary messages
// for TranslateMessage and DispatchMessage. Tooltips are not modeled.
fn pre_translate_window(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(0)
}

fn modal_dialog(cpu: &Cpu, window: u32) -> Option<u32> {
    let vars = task::running_vars(cpu, task::MFC42, |v| {
        v.first() == Some(&MODAL)
            && v.get(1)
                .is_some_and(|obj| super::peek_32(cpu, obj.wrapping_add(32)) == Some(window))
    })?;
    Some(vars[1])
}

// A modal CDialog handles the draw at its window procedure, before
// DefDlgProc clears DWL_MSGRESULT. Keep the two results distinct.
// See the seeded result in fixtures/probe-mfc42-owner-button.
pub(super) fn modal_draw(cpu: &mut Cpu, proc: u32, args: &[u32]) -> Option<Option<u32>> {
    let &[window, msg, wp, lp] = args else {
        return None;
    };
    if proc == 0 || proc != address(cpu, "DialogProc") || !control_draw(cpu, msg, lp) {
        return None;
    }
    // The object's WindowProc has seen the request already.
    if created_node(cpu, window).is_some() {
        return None;
    }
    let dlg = modal_dialog(cpu, window)?;
    let vars = vec![MODAL_DRAW, dlg, msg, wp, lp, 0, window];
    Some(task::start(cpu, task::MFC42, vars, 0))
}

// DRAWITEMSTRUCT starts with CtlType. A menu's request carries an
// HMENU in place of a control's HWND. See fixtures/probe-mfc42-routing.
fn control_draw(cpu: &mut Cpu, msg: u32, lp: u32) -> bool {
    msg == user32::message::WM_DRAWITEM && lp != 0 && get(cpu, lp) != messages::ODT_MENU
}

fn mapped_message(cpu: &mut Cpu, t: &mut Task, map: u32) -> Next {
    let obj = t.var(1);
    let msg = t.var(2);
    let wp = t.var(3);
    let lp = t.var(4);
    let draw = msg == user32::message::WM_DRAWITEM && lp != 0;
    // Keep the original seven task words in place for saved callbacks.
    // As in button_command, remember the maps already searched.
    const FIRST_MAP: usize = 7;
    // ON_MESSAGE names one of the seven Win32 color messages, and
    // ON_WM_CTLCOLOR names WM_CTLCOLOR for all of them. All the maps are
    // searched for the message itself first, then for WM_CTLCOLOR. A zero
    // among the maps marks the start of the second search.
    let color = messages::is_ctl_color(msg);
    let again = t.vars[FIRST_MAP..].iter().position(|&m| m == 0);
    let first = again.map_or(FIRST_MAP, |at| FIRST_MAP + at + 1);
    let search = map != 0 && !t.vars[first..].contains(&map) && t.vars.len() < first + 256;
    let key = if again.is_some() {
        user32::message::WM_CTLCOLOR
    } else {
        msg
    };
    let mut entry = if search {
        get(cpu, map.wrapping_add(4))
    } else {
        0
    };
    // Each entry contains message, notification code, ID range,
    // signature and method pointer. A zero signature ends the table.
    for _ in 0..4096 {
        if entry == 0 {
            break;
        }
        let sig = get(cpu, entry.wrapping_add(16));
        if sig == 0 || cpu.bus.guest_faulted() {
            break;
        }
        if get(cpu, entry) == key
            && get(cpu, entry.wrapping_add(4)) == 0
            && get(cpu, entry.wrapping_add(8)) == 0
        {
            let handler = get(cpu, entry.wrapping_add(20));
            let x = lp as i16 as i32 as u32;
            let y = (lp as i32 >> 16) as u32;
            let (wp_lo, wp_hi) = (wp & 0xffff, wp >> 16);
            let (lp_lo, lp_hi) = (lp & 0xffff, lp >> 16);
            let signed = |v: u32| v as u16 as i16 as u32;
            let window = |cpu: &mut Cpu, h| from_handle(cpu, h, WINDOWS).unwrap_or(0);
            // See fixtures/probe-mfc42-signatures.
            let args = match sig {
                1 | 20 => vec![from_handle(cpu, wp, DCS).unwrap_or(0)],
                2 | 13 => vec![wp],
                3 | 8 => vec![window(cpu, wp), signed(lp_lo), lp_hi],
                // OnCtlColor: a CDC, a CWnd and the kind of control.
                4 if color => vec![
                    from_handle(cpu, wp, DCS).unwrap_or(0),
                    window(cpu, lp),
                    msg - user32::message::WM_CTLCOLORMSGBOX,
                ],
                6 | 28 => vec![wp_lo, window(cpu, lp), wp_hi],
                7 => vec![wp_lo, wp_hi],
                9 | 31 | 36 | 42 => vec![lp],
                // 32 and 33: an ID and an owner-draw structure.
                10 | 14 | 18 | 32 | 33 | 37 | 43 => vec![wp, lp],
                11 => vec![wp_lo, wp_hi, menu(cpu, &[lp]).unwrap_or(0)],
                12 | 35 => vec![],
                // WM_NCHITTEST (34) returns its hit code.
                15 | 34 => vec![x, y],
                16 | 17 => vec![wp, lp_lo, lp_hi],
                19 => vec![
                    u32::from(hwnd(cpu, obj) == lp),
                    window(cpu, lp),
                    window(cpu, wp),
                ],
                21 => vec![menu(cpu, &[wp]).unwrap_or(0)],
                22 => vec![menu(cpu, &[wp]).unwrap_or(0), lp_lo, lp_hi],
                // WM_SETFOCUS and WM_KILLFOCUS pass a CWnd pointer.
                // See fixtures/probe-mfc42-focus-map.
                23 => vec![window(cpu, wp)],
                24 => vec![window(cpu, wp), lp_lo, lp_hi],
                25 => vec![window(cpu, wp), x, y],
                26 => vec![window(cpu, wp), lp],
                27 => vec![wp, window(cpu, lp)],
                29 => vec![signed(wp_lo), signed(wp_hi), window(cpu, lp)],
                30 => vec![signed(wp_lo), signed(wp_hi)],
                48 => vec![wp_lo, wp_hi, lp],
                44 => vec![window(cpu, lp)],
                45 => vec![window(cpu, wp), lp],
                46 => vec![wp_lo, wp_hi, lp_lo, lp_hi],
                47 => vec![wp, lp],
                49 => vec![wp, x, y],
                // The notifications' signatures, 38 to 41, and those past
                // the last end the message without a call.
                _ => return handled(cpu, t, 0),
            };
            if draw {
                super::set_last_error(cpu, 0);
            }
            cpu.set_ecx(obj);
            let step = match sig {
                1..=11 | 33..=35 | 42 | 45 | 46 => 2,
                32 | 43 => 5,
                _ => 3,
            };
            return Next::call(handler, &args, step);
        }
        entry = entry.wrapping_add(24);
    }
    // A linked MFC map names a getter for the parent. Call it only
    // after a miss so the derived class wins. WM_COMMAND keeps its
    // separate routing rules. See fixtures/probe-mfc42-inherited.
    if search && msg != user32::message::WM_COMMAND && !cpu.bus.guest_faulted() {
        let base = get(cpu, map);
        if base != 0 && !cpu.bus.guest_faulted() {
            t.vars.push(map);
            return Next::call(base, &[], 1);
        }
    }
    if t.var(0) == REFLECTED {
        return Next::Done(0);
    }
    if t.var(0) == WND_MSG && !color {
        let maps = t.vars[FIRST_MAP..].to_vec();
        if let Some(next) = windows::unmapped(cpu, t, &maps) {
            return next;
        }
    }
    if color && again.is_none() && !cpu.bus.guest_faulted() {
        t.vars.push(0);
        return member(cpu, obj, 12, &[], 1);
    }
    // CWnd's own handlers of these offer them to the control first.
    if color && address(cpu, "CWnd_OnCtlColor") != 0 {
        let dc = from_handle(cpu, wp, DCS).unwrap_or(0);
        let child = from_handle(cpu, lp, WINDOWS).unwrap_or(0);
        let kind = msg - user32::message::WM_CTLCOLORMSGBOX;
        let target = address(cpu, "CWnd_OnCtlColor");
        cpu.set_ecx(obj);
        return Next::call(target, &[dc, child, kind], 2);
    }
    let item_method = match msg {
        user32::message::WM_MEASUREITEM => Some(("CWnd_OnMeasureItem", 5)),
        user32::message::WM_DELETEITEM => Some(("CWnd_OnDeleteItem", 5)),
        user32::message::WM_COMPAREITEM => Some(("CWnd_OnCompareItem", 2)),
        _ => None,
    };
    if let Some((name, step)) = item_method
        && lp != 0
        && address(cpu, name) != 0
    {
        let target = address(cpu, name);
        cpu.set_ecx(obj);
        return Next::call(target, &[wp, lp], step);
    }
    if messages::offers_to_child(msg) && address(cpu, "CWnd_OnChildMessage") != 0 {
        let target = address(cpu, "CWnd_OnChildMessage");
        cpu.set_ecx(obj);
        let child = messages::offered_child(msg, wp, lp);
        return Next::call(target, &[child, msg], 2);
    }
    // The parent reflects the request to the child wrapper. The
    // LRESULT pointer is null. See fixtures/probe-mfc42-owner-button.
    // The control gets the thread's message, which differs only in a
    // direct call. See fixtures/probe-mfc42-commands.
    if draw {
        super::set_last_error(cpu, 0);
        let child = if control_draw(cpu, msg, lp) {
            get(cpu, lp.wrapping_add(20))
        } else {
            0
        };
        // NC_DESTROY clears the HWND before removing the map node.
        if child != 0
            && let Some(node) = created_node(cpu, child).or_else(|| attachment(cpu, child))
        {
            let control = get(cpu, node + 4);
            let table = get(cpu, control);
            if get(cpu, table.wrapping_add(44 * 4)) != 0 {
                let [msg, wp, lp] = messages::last_message(cpu);
                return member(cpu, control, 44, &[msg, wp, lp, 0], 4);
            }
        }
        return unclaimed_draw(cpu, t);
    }
    if t.var(0) == WND_MSG {
        return Next::Done(0);
    }
    Next::call(
        user32::address_of(cpu, "CallWindowProcA"),
        &[t.var(5), t.var(6), msg, wp, lp],
        2,
    )
}

// The end of a message that a map has. A reflected one's result goes to
// the caller's variable, and the control says that it took the message.
fn handled(cpu: &mut Cpu, t: &Task, value: u32) -> Next {
    if !matches!(t.var(0), REFLECTED | WND_MSG) {
        return Next::Done(value);
    }
    if t.var(5) != 0 {
        put(cpu, t.var(5), value);
    }
    Next::Done(1)
}

// Give a replacement DWL_DLGPROC its normal side effects. MFC
// returns TRUE even if that procedure sets a different result.
fn unclaimed_draw(cpu: &mut Cpu, t: &Task) -> Next {
    super::set_last_error(cpu, 0);
    if t.var(0) == WND_MSG {
        let message = messages::last_message(cpu);
        return member(cpu, t.var(1), 42, &message, 5);
    }
    if t.var(0) == MODAL_DRAW {
        // The default modal procedure leaves a cleared message
        // result on a miss. Calling DefDlgProc here would reenter.
        let index = user32::window::DWL_MSGRESULT as u32;
        let _ = user32::window::set_window_long(cpu, &[t.var(6), index, 0]);
        return Next::Done(1);
    }
    Next::call(
        user32::address_of(cpu, "CallWindowProcA"),
        &[t.var(5), t.var(6), t.var(2), t.var(3), t.var(4)],
        5,
    )
}

const MAIN: u32 = 1;
const MODAL: u32 = 2;
const INIT: u32 = 3;
const COMMAND: u32 = 4;
const EXCHANGE: u32 = 5;
const LIST: u32 = 6;
const COMBO_TEXT: u32 = 66;
const CONTROL: u32 = 7;
const DESTROY: u32 = 8;
const NC_DESTROY: u32 = 9;
const MODELESS: u32 = 55;
const DRAW_BUTTON: u32 = 56;
const MODAL_DRAW: u32 = 57;
const REFLECTED: u32 = 68;
const WND_MSG: u32 = 90;

/// The last variable of the ATTACHED task of WM_INITDIALOG: whether MFC
/// may center the dialog, and then the message's result. The dialog's
/// place comes before it.
fn place(t: &mut Task) -> &mut u32 {
    t.vars.last_mut().unwrap()
}

/// Where a dialog is that MFC may still center: a hidden top-level one.
fn unplaced(cpu: &mut Cpu, obj: u32) -> Option<[u32; 2]> {
    let window = hwnd(cpu, obj);
    let w = user32::user(cpu).window(window)?;
    (w.style & (WS_VISIBLE | WS_CHILD) == 0)
        .then_some([w.rect.left as u32, w.rect.top as u32])
}

/// Whether the end of WM_INITDIALOG may center the dialog: it is where it
/// was before, and has no owner or a disabled one, as DoModal leaves it.
fn may_center(cpu: &mut Cpu, t: &Task) -> bool {
    let at = t.vars.len() - 3;
    if !unplaced(cpu, t.var(1)).is_some_and(|now| t.vars[at..].starts_with(&now)) {
        return false;
    }
    let window = hwnd(cpu, t.var(1));
    let user = user32::user(cpu);
    let owner = user.window(window).map_or(0, |w| w.owner);
    user.window(owner).is_none_or(|o| o.style & WS_DISABLED != 0)
}

/// DoModal's end: the window that it disabled itself is enabled again.
fn end_modal(cpu: &mut Cpu, t: &mut Task, result: u32) -> Next {
    let Some(&top) = t.vars.get(4) else {
        return Next::Done(result);
    };
    t.vars.push(result);
    Next::call(user32::address_of(cpu, "EnableWindow"), &[top, 1], 3)
}

fn center_dialog(cpu: &mut Cpu, obj: u32, step: u16) -> Option<Next> {
    let window = hwnd(cpu, obj);
    user32::user(cpu).window(window)?;
    let args = centered(cpu, window, 0);
    Some(Next::call(user32::address_of(cpu, "SetWindowPos"), &args, step))
}

fn create(cpu: &mut Cpu, t: &Task) -> Next {
    if !windows::watch_creation(cpu, t.scratch, t.var(1)) {
        return Next::Done(0);
    }
    let target = user32::address_of(cpu, "CreateWindowExA");
    Next::call(target, &t.vars[2..14], 1)
}

// Derived classes put their own entry points in these vtable slots.
fn member(cpu: &mut Cpu, obj: u32, slot: u32, args: &[u32], step: u16) -> Next {
    let table = get(cpu, obj);
    let target = get(cpu, table.wrapping_add(4 * slot));
    cpu.set_ecx(obj);
    Next::call(target, args, step)
}
pub fn step(cpu: &mut Cpu, t: &mut Task, value: u32) -> Next {
    let obj = t.var(1);
    if matches!(t.var(0), ATTACHED | CONTROL)
        && get(cpu, state() + MESSAGES) != 0
        && let Some(msg) = message_slot(cpu)
    {
        if t.step == 0 {
            // The retained MSG goes back to the outer queue sample.
            // Only a fresh GetCurrentMessage queries USER32 again.
            for i in 0..3 {
                t.set(7 + i, get(cpu, msg + 16 + i as u32 * 4));
            }
            set_message(cpu, msg, &t.vars);
        } else {
            restore_message(cpu, msg);
            if t.vars.len() >= 10 {
                for i in 0..3 {
                    put(cpu, msg + 16 + i as u32 * 4, t.var(7 + i));
                }
            }
        }
    }
    match (t.var(0), t.step) {
        (58..=64 | messages::CHILD_MESSAGE | messages::CHILD_HEADER, _) => {
            messages::step(cpu, t, value)
        }
        (kind, _) if windows::KINDS.contains(&kind) => {
            windows::step(cpu, t, value)
        }
        (APP_EXIT, 0) => Next::call(user32::address_of(cpu, "SendMessageA"), &t.vars[1..5], 1),
        (TEXT_BUFFER, 0) => Next::call(
            user32::address_of(cpu, "GetWindowTextA"),
            &t.vars[1..4],
            1,
        ),
        (kind, _) if thread::KINDS.contains(&kind) => thread::step(cpu, t, value),
        (kind, _) if checks::KINDS.contains(&kind) => checks::step(cpu, t, value),
        (kind, _) if dialog_init::KINDS.contains(&kind) => dialog_init::step(cpu, t, value),
        (exceptions::REPORT, _) => exceptions::report_step(cpu, t, value),
        (targets::FINAL, _) => targets::final_step(cpu, t),
        (exceptions::BOX, _) => exceptions::box_step(cpu, t, value),
        (lists::SEND | lists::TEARDOWN | lists::DROP, _) => lists::step(cpu, t, value),
        (exchange::DDX, _) => exchange::text_step(cpu, t, value),
        (exchange::REFUSE, _) => exchange::refuse_step(cpu, t),
        (exchange::MESSAGE, _) => exchange::message_step(cpu, t, value),
        (exchange::RICH, _) => exchange::rich_step(cpu, t, value),
        (STYLE, 0) => Next::call(user32::address_of(cpu, "SetWindowLongA"), &t.vars[1..4], 1),
        (STYLE, 1) if t.var(4) != 0 => {
            let flags = t.var(4) | SWP_NOACTIVATE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOMOVE;
            Next::call(
                user32::address_of(cpu, "SetWindowPos"),
                &[obj, 0, 0, 0, 0, 0, flags],
                2,
            )
        }
        (STYLE, _) => Next::Done(1),
        (FOCUS, 0) => Next::call(user32::address_of(cpu, "SetFocus"), &[obj], 1),
        (FOCUS, 1) => Next::Done(from_handle(cpu, value, WINDOWS).unwrap_or(0)),
        (CAPTION, 0) => Next::call(user32::address_of(cpu, "GetWindowTextLengthA"), &[obj], 1),
        (CAPTION, 1) => {
            let Some(size) = value.checked_add(1) else {
                return Next::Done(0);
            };
            let Some(p) = msvcrt::heap_alloc(cpu, size) else {
                return Next::Done(0);
            };
            cpu.bus.guest_write_8(p, 0);
            t.set(3, p);
            t.set(4, value);
            Next::call(
                user32::address_of(cpu, "GetWindowTextA"),
                &[obj, p, size],
                2,
            )
        }
        (CAPTION, 2) => {
            let p = t.var(3);
            if let Some(bytes) = msvcrt::cstr_n(cpu, p, value.min(t.var(4)) as usize) {
                assign(cpu, t.var(2), &bytes);
            }
            msvcrt::heap_free(cpu, p);
            Next::Done(0)
        }
        (LOCK, 0) => {
            let sync = get(cpu, obj);
            member(cpu, sync, 5, &[t.var(2)], 1)
        }
        (LOCK, 1) => {
            put(cpu, obj.wrapping_add(8), value);
            Next::Done(if t.var(3) != 0 { obj } else { value })
        }
        (UNLOCK, 0) => {
            let sync = get(cpu, obj);
            member(cpu, sync, 7, &[], 1)
        }
        (UNLOCK, 1) => {
            if value != 0 {
                put(cpu, obj.wrapping_add(8), 0);
            }
            Next::Done(u32::from(value != 0))
        }
        (EVENT, 0) => Next::call(
            super::kernel32::address_of(cpu, "CreateEventA"),
            &t.vars[2..],
            1,
        ),
        (EVENT, 1) => {
            put(cpu, obj.wrapping_add(4), value);
            Next::Done(obj)
        }
        (WAIT, 0) => Next::call(
            super::kernel32::address_of(cpu, "WaitForSingleObject"),
            &[obj, t.var(2)],
            1,
        ),
        (WAIT, 1) => Next::Done(u32::from(value == 0)),
        (CLOSE, 0) => Next::call(
            super::kernel32::address_of(cpu, "CloseHandle"),
            &[t.var(2)],
            1,
        ),
        (CLOSE, 1) => {
            put(cpu, obj.wrapping_add(4), 0);
            Next::Done(value)
        }
        (BEGIN_THREAD, 0) => Next::call(
            super::kernel32::address_of(cpu, "CreateThread"),
            &[
                t.var(5),
                t.var(3),
                address(cpu, "ThreadEntry"),
                obj,
                4,
                obj + 48,
            ],
            1,
        ),
        (BEGIN_THREAD, 1) if value == 0 => {
            msvcrt::heap_free(cpu, obj);
            Next::Done(0)
        }
        (BEGIN_THREAD, 1) => {
            put(cpu, obj + 44, value);
            Next::call(
                super::kernel32::address_of(cpu, "SetThreadPriority"),
                &[value, t.var(2)],
                2,
            )
        }
        (BEGIN_THREAD, 2) if t.var(4) & 4 == 0 => {
            let handle = get(cpu, obj + 44);
            Next::call(
                super::kernel32::address_of(cpu, "ResumeThread"),
                &[handle],
                3,
            )
        }
        (BEGIN_THREAD, _) => Next::Done(obj),
        (THREAD_ENTRY, 0) => {
            let target = get(cpu, obj + 84);
            let param = get(cpu, obj + 80);
            Next::call(target, &[param], 1)
        }
        (THREAD_ENTRY, 1) if get(cpu, obj + 40) == 0 => Next::Done(value),
        (THREAD_ENTRY, 1) => {
            t.set(2, value);
            let handle = get(cpu, obj + 44);
            Next::call(
                super::kernel32::address_of(cpu, "CloseHandle"),
                &[handle],
                2,
            )
        }
        (THREAD_ENTRY, 2) => {
            msvcrt::heap_free(cpu, obj);
            Next::Done(t.var(2))
        }
        (RUN, 0) => {
            t.set(2, 0);
            Next::call(
                user32::address_of(cpu, "PeekMessageA"),
                &[obj.wrapping_add(52), 0, 0, 0, 0],
                1,
            )
        }
        // Variable 3 is set once OnIdle has nothing left to do.
        (RUN, 1) if value == 0 && t.vars.get(3).is_none_or(|&done| done == 0) => {
            member(cpu, obj, 26, &[t.var(2)], 2)
        }
        (RUN, 2) if value != 0 => {
            t.set(2, t.var(2).wrapping_add(1));
            Next::call(
                user32::address_of(cpu, "PeekMessageA"),
                &[obj.wrapping_add(52), 0, 0, 0, 0],
                1,
            )
        }
        (RUN, 1 | 2) => {
            if t.step == 2 {
                t.set(3, 1);
            }
            member(cpu, obj, 25, &[], 3)
        }
        (RUN, 3) if value != 0 && asks_idle(cpu, obj) => {
            let msg = obj.wrapping_add(52);
            member(cpu, obj, thread::IS_IDLE_MESSAGE, &[msg], 5)
        }
        // A pumped message, and whether OnIdle runs again after it.
        (RUN, 3 | 5) if value != 0 || t.step == 5 => {
            if value != 0 {
                t.set(2, 0);
                t.set(3, 0);
            }
            Next::call(
                user32::address_of(cpu, "PeekMessageA"),
                &[obj.wrapping_add(52), 0, 0, 0, 0],
                1,
            )
        }
        (RUN, 3) => member(cpu, obj, 28, &[], 4),
        (PUMP, 0) => Next::call(
            user32::address_of(cpu, "GetMessageA"),
            &[obj.wrapping_add(52), 0, 0, 0],
            1,
        ),
        (PUMP, 1) if value == 0 => Next::Done(0),
        (PUMP, 1) => member(cpu, obj, 24, &[obj.wrapping_add(52)], 2),
        (PUMP, 2) if value != 0 => Next::Done(1),
        (PUMP, 2) => Next::call(
            user32::address_of(cpu, "TranslateMessage"),
            &[obj.wrapping_add(52)],
            3,
        ),
        (PUMP, 3) => Next::call(
            user32::address_of(cpu, "DispatchMessageA"),
            &[obj.wrapping_add(52)],
            4,
        ),
        (PUMP, 4) => Next::Done(1),
        (PRE_TRANSLATE, 1) if value != 0 => Next::Done(1),
        (PRE_TRANSLATE, _) => {
            let mut window = t.var(3);
            while window != 0 && window != user32::DESKTOP {
                let parent = user32::user(cpu).window(window).map_or(0, |w| w.parent);
                if let Some(node) = created_node(cpu, window) {
                    let target = get(cpu, node + 4);
                    let table = get(cpu, target);
                    let hook = get(cpu, table.wrapping_add(38 * 4));
                    if hook != 0 {
                        t.set(3, parent);
                        cpu.set_ecx(target);
                        return Next::call(hook, &[t.var(2)], 1);
                    }
                }
                window = parent;
            }
            Next::Done(0)
        }
        (REFLECTED | WND_MSG, 0) => member(cpu, obj, 12, &[], 1),
        (REFLECTED | WND_MSG, 1) => mapped_message(cpu, t, value),
        (REFLECTED | WND_MSG, 2) => handled(cpu, t, value),
        (REFLECTED | WND_MSG, 3) => handled(cpu, t, 0),
        (WND_MSG, 4) if value == 0 => unclaimed_draw(cpu, t),
        // CDialog's OnSetFont or PreInitDialog has run.
        (WND_MSG, 6) => windows::call_default(cpu, t, 2),
        (REFLECTED | WND_MSG, _) => handled(cpu, t, 1),
        (MAP_MESSAGE | MODAL_DRAW, 0) => member(cpu, obj, 12, &[], 1),
        (MAP_MESSAGE | MODAL_DRAW, 1) => mapped_message(cpu, t, value),
        (MAP_MESSAGE | MODAL_DRAW, 3) => Next::Done(0),
        (MAP_MESSAGE | MODAL_DRAW, 4) if value == 0 => unclaimed_draw(cpu, t),
        (MAP_MESSAGE | MODAL_DRAW, 4 | 5) => Next::Done(1),
        (DRAW_BUTTON, 0) => member(cpu, obj, 48, &[t.var(2)], 1),
        (DRAW_BUTTON, 1) => Next::Done(1),
        (FACTORY, 0) => Next::call(obj, &[], 1),
        (ACQUIRE_DC, 0) if t.var(3) != 0 => Next::call(
            user32::address_of(cpu, "BeginPaint"),
            &[t.var(2), obj.wrapping_add(20)],
            1,
        ),
        (ACQUIRE_DC, 0) => Next::call(user32::address_of(cpu, "GetDC"), &[t.var(2)], 1),
        (ACQUIRE_DC, 1) => {
            put(cpu, obj.wrapping_add(4), value);
            put(cpu, obj.wrapping_add(8), value);
            if value != 0
                && let Some(node) = msvcrt::heap_alloc(cpu, 12)
            {
                link(cpu, DCS, node, obj, value);
            }
            Next::Done(obj)
        }
        (CREATE, 0) => match windows::ask_pre_create(cpu, t, t.scratch + 12) {
            Some(next) => next,
            None => create(cpu, t),
        },
        (CREATE, 3) if value == 0 => {
            windows::post_nc_destroy(cpu, obj, 4).unwrap_or(Next::Done(0))
        }
        (CREATE, 3) => {
            windows::take_create_struct(cpu, t, t.scratch + 12);
            create(cpu, t)
        }
        (CREATE, 4) => Next::Done(0),
        (CREATE, 1) => {
            // CreateWindowEx leaves the last error of a window that it
            // couldn't make as it was, and CWnd::Create leaves 0
            // (fixtures/probe-mfc42-string-list).
            if value == 0 {
                super::set_last_error(cpu, 0);
            }
            if windows::end_creation(cpu, t.scratch)
                && value == 0
                && let Some(next) = windows::post_nc_destroy(cpu, obj, 4)
            {
                return next;
            }
            let window = hwnd(cpu, obj);
            if value == 0 {
                windows::drop_lost_window(cpu, obj);
            }
            Next::Done(u32::from(value != 0 && window == value))
        }
        (ATTACHED, 0) => {
            for i in 0..3 {
                put(cpu, t.scratch + i * 4, t.var(i as usize + 2));
            }
            if t.var(2) == user32::message::WM_INITDIALOG {
                let at = unplaced(cpu, obj);
                t.vars.extend(at.unwrap_or_default());
                t.vars.push(u32::from(at.is_some()));
            }
            member(cpu, obj, 40, &[t.var(2), t.var(3), t.var(4)], 1)
        }
        (ATTACHED, 1) if t.var(2) == user32::message::WM_NCDESTROY => {
            forget_node(cpu, WINDOWS, t.var(5));
            Next::Done(value)
        }
        // The end of a dialog's WM_INITDIALOG. A dialog that it didn't
        // move can go to the center, before its first queued command.
        (ATTACHED, 1)
            if t.var(2) == user32::message::WM_INITDIALOG
                && *place(t) != 0
                && windows::asks_auto_center(cpu, obj)
                && may_center(cpu, t) =>
        {
            *place(t) = value;
            member(cpu, obj, windows::CHECK_AUTO_CENTER, &[], 2)
        }
        (ATTACHED, 2) if value != 0 => {
            center_dialog(cpu, obj, 3).unwrap_or(Next::Done(*place(t)))
        }
        (ATTACHED, 2 | 3) => Next::Done(*place(t)),
        (MAIN, 0) => member(cpu, obj, 35, &[], 1),
        (MAIN, 1) if value != 0 => member(cpu, obj, 22, &[], 2),
        (MAIN, 1) => Next::Done(u32::MAX),
        (MAIN, 2) if value == 0 => member(cpu, obj, 28, &[], 3),
        (MAIN, 2) => member(cpu, obj, 23, &[], 3),
        (CONTROL, 0) => member(cpu, obj, 40, &[t.var(2), t.var(3), t.var(4)], 1),
        (NC_DESTROY, 0) => Next::call(
            user32::address_of(cpu, "CallWindowProcA"),
            &[
                t.var(3),
                t.var(4),
                user32::message::WM_NCDESTROY,
                t.var(5),
                t.var(6),
            ],
            1,
        ),
        (NC_DESTROY, 1) => {
            // The override sees a detached CWnd as soon as its base
            // call returns, before the override itself returns.
            put(cpu, obj.wrapping_add(32), 0);
            put(cpu, t.var(2).wrapping_add(8), 0);
            // PostNcDestroy comes last and often deletes the object.
            let table = get(cpu, obj);
            if address(cpu, "CWnd_PostNcDestroy") == 0
                || get(cpu, table.wrapping_add(43 * 4)) == 0
            {
                return Next::Done(value);
            }
            t.set(5, value);
            member(cpu, obj, 43, &[], 2)
        }
        (NC_DESTROY, 2) => Next::Done(t.var(5)),
        (DESTROY, 0) => Next::call(user32::address_of(cpu, "DestroyWindow"), &[t.var(2)], 1),
        (DESTROY, 1) => {
            put(cpu, obj.wrapping_add(32), 0);
            super::set_last_error(cpu, 0);
            Next::Done(0)
        }
        (MODELESS, 0) => {
            // CDialog sets the flag for a modeless dialog too.
            let flags = get(cpu, obj.wrapping_add(40));
            put(cpu, obj.wrapping_add(40), flags | CONTINUE_MODAL);
            put(cpu, obj.wrapping_add(48), u32::MAX);
            windows::watch_creation(cpu, t.scratch, obj);
            let proc = address(cpu, "ModelessProc");
            Next::call(
                user32::address_of(cpu, "CreateDialogParamA"),
                &[t.var(2), t.var(3), t.var(4), proc, obj],
                1,
            )
        }
        (MODELESS, 1) => {
            // A task of an older state neither set the flag nor hooked.
            let new = t.vars.len() == 6;
            let never_came = new && windows::end_creation(cpu, t.scratch);
            super::set_last_error(cpu, 0);
            if value == 0 {
                windows::drop_lost_window(cpu, obj);
                if never_came && let Some(next) = windows::post_nc_destroy(cpu, obj, 2) {
                    return next;
                }
            } else if new && get(cpu, obj.wrapping_add(40)) & CONTINUE_MODAL == 0 {
                // OnInitDialog has ended the dialog
                // (fixtures/probe-mfc42-exchange).
                return Next::call(user32::address_of(cpu, "DestroyWindow"), &[value], 2);
            }
            Next::Done(u32::from(value != 0))
        }
        (MODELESS, _) => Next::Done(0),
        (MODAL, 0) => {
            put(cpu, t.scratch, 0);
            let name = get(cpu, obj.wrapping_add(64));
            // Look up RT_DIALOG in registered extension libraries too.
            // See fixtures/probe-mfc42-modal.
            let module = match resource_lookup(cpu, &[name, 5]) {
                Some((module, true)) => module,
                Some((_, false)) => return Next::Done(u32::MAX),
                None => return Next::Stop,
            };
            // USER32 disables the owner. MFC also disables the window that
            // owns the popup which became the owner.
            let owner = match t.vars.get(3) {
                Some(&owner) => owner,
                None => {
                    let parent = get(cpu, obj.wrapping_add(84));
                    let [owner, top] = windows::modal_owner(cpu, parent);
                    let enabled = |w: &user32::window::Window| w.style & WS_DISABLED == 0;
                    if top != owner && user32::user(cpu).window(top).is_some_and(enabled) {
                        t.vars.extend([owner, top]);
                        return Next::call(user32::address_of(cpu, "EnableWindow"), &[top, 0], 0);
                    }
                    owner
                }
            };
            let flags = get(cpu, obj.wrapping_add(40));
            put(cpu, obj.wrapping_add(40), flags | CONTINUE_MODAL);
            put(cpu, obj.wrapping_add(48), u32::MAX);
            let proc = address(cpu, "DialogProc");
            windows::watch_creation(cpu, t.scratch + 4, obj);
            Next::call(
                user32::address_of(cpu, "DialogBoxParamA"),
                &[module, name, owner, proc, obj],
                1,
            )
        }
        (MODAL, 1) => {
            let never_came = t.vars.len() >= 3 && windows::end_creation(cpu, t.scratch + 4);
            let flags = get(cpu, obj.wrapping_add(40));
            // Its window didn't come, or went again before the loop. The
            // result is -1 either way.
            let failed = matches!(value, 0 | u32::MAX)
                && flags & (MODAL_LOOP | CONTINUE_MODAL) == CONTINUE_MODAL;
            if !failed {
                put(cpu, obj.wrapping_add(40), flags & !(MODAL_LOOP | CONTINUE_MODAL));
            }
            windows::drop_lost_window(cpu, obj);
            put(cpu, obj.wrapping_add(32), 0);
            let mut node = get(cpu, t.scratch);
            let mut visited = std::collections::HashSet::new();
            while node != 0 && visited.insert(node) {
                // Only the base WM_NCDESTROY handler detaches the
                // object. An override may have consumed the message.
                let next = get(cpu, node);
                msvcrt::heap_free(cpu, node);
                node = next;
            }
            super::set_last_error(cpu, 0);
            if failed && never_came
                && let Some(next) = windows::post_nc_destroy(cpu, obj, 2)
            {
                return next;
            }
            end_modal(cpu, t, if failed { u32::MAX } else { value })
        }
        (MODAL, 2) => {
            super::set_last_error(cpu, 0);
            end_modal(cpu, t, u32::MAX)
        }
        (MODAL, _) => {
            super::set_last_error(cpu, 0);
            Next::Done(t.var(5))
        }
        (INIT, 0) => member(cpu, obj, 49, &[], 1),
        (INIT, 1) => {
            let flags = get(cpu, obj.wrapping_add(40));
            if flags & CONTINUE_MODAL != 0 && windows::is_modal(cpu, obj) {
                put(cpu, obj.wrapping_add(40), flags | MODAL_LOOP);
                let window = hwnd(cpu, obj);
                user32::dialog::end_with_loop(cpu, window);
            }
            // The end of the message centers the dialog, or this does for
            // one from an older state.
            let later = messages::last_message(cpu)[0] == user32::message::WM_INITDIALOG
                && windows::asks_auto_center(cpu, obj);
            if t.var(2) == 0 || later || unplaced(cpu, obj) != Some([0, 0]) {
                return Next::Done(value);
            }
            t.set(3, value);
            center_dialog(cpu, obj, 2).unwrap_or(Next::Done(value))
        }
        // A state of an older build keeps the result in variable 2.
        (INIT, 2) if t.vars.len() == 3 => Next::Done(t.var(2)),
        (INIT, 2) => Next::Done(t.var(3)),
        (COMMAND, 0) => member(cpu, obj, t.var(2), &[], 1),
        (COMMAND, 1) => Next::Done(1),
        (PARSE, _) => {
            let i = t.var(2);
            if i >= t.var(3) {
                return Next::Done(0);
            }
            let arg = get(cpu, t.var(4).wrapping_add(i.wrapping_mul(4)));
            let flag = u32::from(matches!(cpu.bus.guest_read_8(arg), b'/' | b'-'));
            let last = u32::from(i + 1 == t.var(3));
            t.set(2, i + 1);
            member(cpu, obj, 5, &[arg.wrapping_add(flag), flag, last], 1)
        }
        // Control notifications keep their code. A menu command
        // first asks for an update with a temporary CCmdUI. Only
        // its ID and empty menu fields are supported here.
        (ROUTE, 0) if t.var(3) == 0 => {
            let id = t.var(2) & 0xffff;
            put(cpu, t.scratch + 4, id);
            member(cpu, obj, 5, &[id, u32::MAX, t.scratch, 0], 1)
        }
        (ROUTE, 0 | 1) => {
            let wp = t.var(2);
            let code = if t.var(3) == 0 { 0 } else { wp >> 16 };
            member(cpu, obj, 5, &[wp & 0xffff, code, 0, 0], 2)
        }
        (ROUTE, 2) if value != 0 => Next::Done(1),
        (ROUTE, 2) => Next::call(
            user32::address_of(cpu, "CallWindowProcA"),
            &[t.var(4), t.var(5), 0x111, t.var(2), t.var(3)],
            3,
        ),
        (IS_KIND, 0) => member(cpu, obj, 0, &[], 1),
        (IS_KIND, 1) => {
            if value == 0 || t.vars[3..].contains(&value) || t.vars.len() >= 259 {
                return Next::Done(0);
            }
            if value == t.var(2) {
                return Next::Done(1);
            }
            let base = get(cpu, value.wrapping_add(16));
            if base == 0 {
                return Next::Done(0);
            }
            t.vars.push(value);
            Next::call(base, &[], 1)
        }
        (BUTTON | TARGET | UPDATE, 0) => member(cpu, obj, 12, &[], 1),
        // Dialogs already constructed in older images had no
        // GetMessageMap slot. Keep their virtual OK and Cancel.
        (BUTTON, 1) if value == 0 && t.vars.len() == 3 && matches!(t.var(2), 1 | 2) => {
            member(cpu, obj, 50 + t.var(2), &[], 2)
        }
        (BUTTON | TARGET | UPDATE, 1) => button_command(cpu, t, value),
        (UPDATE, 4) => {
            // The handler asks with m_bContinueRouting for another one.
            let at = t.var(5).wrapping_add(messages::CONTINUE_ROUTING);
            let more = get(cpu, at);
            put(cpu, at, 0);
            Next::Done(u32::from(more == 0))
        }
        (BUTTON | TARGET | UPDATE, 2) => Next::Done(1),
        (BUTTON | TARGET, 3) => Next::Done(u32::from(value != 0)),
        (EXCHANGE, 0) => {
            let tib = process(cpu).current_thread().unwrap().tib;
            t.set(3, cpu.ebx());
            t.set(4, cpu.esi());
            t.set(5, cpu.edi());
            t.set(6, cpu.ebp());
            t.set(7, get(cpu, tib));
            put(cpu, t.scratch, t.var(2));
            put(cpu, t.scratch + 4, obj);
            super::set_last_error(cpu, 0);
            member(cpu, obj, 35, &[t.scratch], 1)
        }
        (EXCHANGE, 1) if t.var(ONLY_EXCHANGE) != 0 => Next::Done(1),
        (EXCHANGE, 1) if t.var(2) != 0 => {
            let target = address(cpu, "CDialog_EndDialog");
            cpu.set_ecx(obj);
            Next::call(target, &[1], 2)
        }
        // OnInitDialog's exchange in a state from before dialog_init.rs:
        // a dialog whose first exchange fails closes with -1.
        (EXCHANGE, exchange::FAILED) if t.var(2) == 0 && t.var(ONLY_EXCHANGE) == 0 => {
            let target = address(cpu, "CDialog_EndDialog");
            cpu.set_ecx(obj);
            Next::call(target, &[u32::MAX], exchange::FAILED + 1)
        }
        (EXCHANGE, exchange::FAILED..) => Next::Done(0),
        (EXCHANGE, _) => Next::Done(1),
        (LIST | COMBO_TEXT, 0) => {
            let window = hwnd(cpu, obj);
            let length = if t.var(0) == LIST { 0x18a } else { 0x149 };
            Next::call(
                user32::address_of(cpu, "SendMessageA"),
                &[window, length, t.var(2), 0],
                1,
            )
        }
        (LIST | COMBO_TEXT, 1) => {
            let Some(size) = value.checked_add(1) else {
                return Next::Done(u32::MAX);
            };
            let Some(p) = msvcrt::heap_alloc(cpu, size) else {
                return Next::Done(u32::MAX);
            };
            t.set(4, p);
            t.set(5, value);
            let window = hwnd(cpu, obj);
            let text = if t.var(0) == LIST { 0x189 } else { 0x148 };
            Next::call(
                user32::address_of(cpu, "SendMessageA"),
                &[window, text, t.var(2), p],
                2,
            )
        }
        (LIST | COMBO_TEXT, 2) => {
            // An owner-drawn list without strings returns a DWORD.
            // Stop at an embedded NUL or the end of the returned item.
            if value <= t.var(5)
                && let Some(text) = msvcrt::cstr_n(cpu, t.var(4), value as usize)
            {
                assign(cpu, t.var(3), &text);
            }
            msvcrt::heap_free(cpu, t.var(4));
            Next::Done(value)
        }
        _ => Next::Done(value),
    }
}
