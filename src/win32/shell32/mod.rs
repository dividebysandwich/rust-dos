//! SHELL32.DLL: the shell of Windows 95 (4.00) as setup programs and
//! games use it. The special folders are on drive C: where Windows 95
//! keeps them (folders.rs), named by item ID lists (pidl.rs, il.rs).
//! There is no Explorer: dropped files there are none. The icons of
//! programs and icon files are made into USER's icons (extract.rs).

pub(crate) mod browse;
pub(crate) mod desk;
pub mod clips;
mod exec;
pub(super) use exec::start;
mod extract;
pub mod installed;
mod fileop;
mod folder;
pub(in crate::win32) use folder::pretty;
mod folders;
mod il;
mod info;
mod link;
pub(crate) use link::SHORTCUT_SAVED;
mod pidl;
pub(crate) mod progman;
mod shortcut;

use super::com;
use super::stubs::{Api, Conv, Dll, Vtable};
use crate::cpu::Cpu;

pub static DLL: Dll = Dll {
    name: "SHELL32.DLL",
    base: 0xBFC0_0000,
    apis: APIS,
    vars: &[],
    init: None,
    term: None,
    vtables: VTABLES,
    resources: Some(clips::shell32),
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

/// The functions. Append only (see `stubs`). Those Windows 95 exports
/// by number alone (ILClone is 18, ILFree 155) have their numbers; the
/// others have numbers past Windows 95's, as programs import them by
/// name.
static APIS: &[Api] = &[
    stdcall("ShellExecuteA", 322, 6, exec::shell_execute),
    stdcall("ShellExecuteW", 326, 6, not_found),
    stdcall("Shell_NotifyIconA", 329, 2, true_),
    stdcall("Shell_NotifyIconW", 330, 2, true_),
    stdcall(
        "SHGetSpecialFolderLocation",
        291,
        3,
        il::sh_get_special_folder_location,
    ),
    stdcall(
        "SHGetPathFromIDListA",
        288,
        2,
        il::sh_get_path_from_id_list,
    ),
    stdcall("SHGetPathFromIDList", 287, 2, il::sh_get_path_from_id_list),
    stdcall(
        "SHGetSpecialFolderPathA",
        292,
        4,
        il::sh_get_special_folder_path,
    ),
    stdcall("SHGetMalloc", 285, 1, sh_get_malloc),
    stdcall("SHBrowseForFolderA", 266, 1, browse::sh_browse_for_folder),
    stdcall("SHBrowseForFolder", 265, 1, browse::sh_browse_for_folder),
    stdcall("DragAcceptFiles", 205, 2, nothing),
    stdcall("DragQueryFileA", 208, 4, null),
    stdcall("DragQueryFile", 207, 4, null),
    stdcall("DragFinish", 206, 1, nothing),
    stdcall("DragQueryPoint", 211, 2, null),
    stdcall("ExtractIconA", 229, 3, extract::extract_icon_a),
    stdcall("ExtractIcon", 712, 3, extract::extract_icon_a),
    stdcall("SHFileOperationA", 272, 1, fileop::sh_file_operation),
    stdcall("SHFileOperation", 271, 1, fileop::sh_file_operation),
    stdcall("SHGetFileInfoA", 282, 5, info::sh_get_file_info),
    stdcall("SHGetFileInfo", 281, 5, info::sh_get_file_info),
    stdcall("ShellAboutA", 320, 4, true_),
    stdcall("SHAddToRecentDocs", 263, 2, nothing),
    stdcall("SHChangeNotify", 268, 4, nothing),
    stdcall("FindExecutableA", 238, 3, exec::find_executable),
    stdcall("ILFindLastID", 16, 1, il::il_find_last_id),
    stdcall("ILRemoveLastID", 17, 1, il::il_remove_last_id),
    stdcall("ILClone", 18, 1, il::il_clone),
    stdcall("ILCloneFirst", 19, 1, il::il_clone_first),
    stdcall("ILIsEqual", 21, 2, il::il_is_equal),
    stdcall("ILIsParent", 23, 3, il::il_is_parent),
    stdcall("ILFindChild", 24, 2, il::il_find_child),
    stdcall("ILCombine", 25, 2, il::il_combine),
    stdcall("SHILCreateFromPath", 28, 3, il::sh_il_create_from_path),
    stdcall("StrRetToStrN", 96, 4, il::str_ret_to_str_n),
    stdcall("ILGetSize", 152, 1, il::il_get_size),
    stdcall("ILGetNext", 153, 1, il::il_get_next),
    stdcall("ILAppendID", 154, 3, il::il_append_id),
    stdcall("ILFree", 155, 1, il::sh_free),
    stdcall("ILCreateFromPath", 157, 1, il::il_create_from_path),
    stdcall(
        "SHSimpleIDListFromPath",
        162,
        1,
        il::sh_simple_id_list_from_path,
    ),
    stdcall(
        "SHGetSpecialFolderPath",
        175,
        4,
        il::sh_get_special_folder_path,
    ),
    stdcall("SHFree", 195, 1, il::sh_free),
    stdcall("SHAlloc", 196, 1, il::sh_alloc),
    stdcall("DllGetClassObject", 200, 3, dll_get_class_object),
    stdcall("IShellLinkA_QueryInterface", 0, 3, link::query_interface),
    stdcall("IShellLinkA_AddRef", 0, 1, link::add_ref),
    stdcall("IShellLinkA_Release", 0, 1, link::release),
    stdcall("IShellLinkA_GetPath", 0, 5, link::get_path),
    stdcall("IShellLinkA_GetIDList", 0, 2, link::get_id_list),
    stdcall("IShellLinkA_SetIDList", 0, 2, link::set_id_list),
    stdcall("IShellLinkA_GetDescription", 0, 3, link::get_description),
    stdcall("IShellLinkA_SetDescription", 0, 2, link::set_description),
    stdcall(
        "IShellLinkA_GetWorkingDirectory",
        0,
        3,
        link::get_working_directory,
    ),
    stdcall(
        "IShellLinkA_SetWorkingDirectory",
        0,
        2,
        link::set_working_directory,
    ),
    stdcall("IShellLinkA_GetArguments", 0, 3, link::get_arguments),
    stdcall("IShellLinkA_SetArguments", 0, 2, link::set_arguments),
    stdcall("IShellLinkA_GetHotkey", 0, 2, link::get_hotkey),
    stdcall("IShellLinkA_SetHotkey", 0, 2, link::set_hotkey),
    stdcall("IShellLinkA_GetShowCmd", 0, 2, link::get_show_cmd),
    stdcall("IShellLinkA_SetShowCmd", 0, 2, link::set_show_cmd),
    stdcall("IShellLinkA_GetIconLocation", 0, 4, link::get_icon_location),
    stdcall("IShellLinkA_SetIconLocation", 0, 3, link::set_icon_location),
    stdcall("IShellLinkA_SetRelativePath", 0, 3, link::set_relative_path),
    stdcall("IShellLinkA_Resolve", 0, 3, link::resolve),
    stdcall("IShellLinkA_SetPath", 0, 2, link::set_path),
    stdcall("IPersistFile_GetClassID", 0, 2, link::get_class_id),
    stdcall("IPersistFile_IsDirty", 0, 1, link::is_dirty),
    stdcall("IPersistFile_Load", 0, 3, link::load),
    stdcall("IPersistFile_Save", 0, 3, link::save),
    stdcall("IPersistFile_SaveCompleted", 0, 2, link::save_completed),
    stdcall("IPersistFile_GetCurFile", 0, 2, link::get_cur_file),
    stdcall("SHCreateDirectory", 165, 2, fileop::sh_create_directory),
    stdcall("Shell_MergeMenus", 67, 6, info::shell_merge_menus),
    stdcall("ShellExecuteExA", 324, 1, exec::shell_execute_ex),
    stdcall("ShellExecuteEx", 323, 1, exec::shell_execute_ex),
    stdcall("SHGetNewLinkInfoA", 179, 5, info::sh_get_new_link_info),
    stdcall("SHGetNewLinkInfo", 286, 5, info::sh_get_new_link_info),
    stdcall("BrowseDialogProc", 0, 4, browse::dialog_proc),
    stdcall("CommandLineToArgvW", 125, 2, exec::command_line_to_argv),
    stdcall("SHAppBarMessage", 264, 2, sh_app_bar_message),
    stdcall("SHGetDesktopFolder", 278, 1, folder::sh_get_desktop_folder),
    stdcall("IShellFolder_QueryInterface", 0, 3, folder::query_interface),
    stdcall("IShellFolder_AddRef", 0, 1, folder::add_ref),
    stdcall("IShellFolder_Release", 0, 1, folder::release),
    stdcall(
        "IShellFolder_ParseDisplayName",
        0,
        7,
        folder::parse_display_name,
    ),
    stdcall("IShellFolder_EnumObjects", 0, 4, folder::enum_objects),
    stdcall("IShellFolder_BindToObject", 0, 5, folder::bind_to_object),
    stdcall("IShellFolder_BindToStorage", 0, 5, folder::not_implemented),
    stdcall("IShellFolder_CompareIDs", 0, 4, folder::compare_ids),
    stdcall(
        "IShellFolder_CreateViewObject",
        0,
        4,
        folder::not_implemented,
    ),
    stdcall(
        "IShellFolder_GetAttributesOf",
        0,
        4,
        folder::get_attributes_of,
    ),
    stdcall("IShellFolder_GetUIObjectOf", 0, 7, folder::not_implemented),
    stdcall(
        "IShellFolder_GetDisplayNameOf",
        0,
        4,
        folder::get_display_name_of,
    ),
    stdcall("IShellFolder_SetNameOf", 0, 6, folder::not_implemented),
    stdcall(
        "IEnumIDList_QueryInterface",
        0,
        3,
        folder::enum_query_interface,
    ),
    stdcall("IEnumIDList_Next", 0, 4, folder::enum_next),
    stdcall("IEnumIDList_Skip", 0, 2, folder::enum_skip),
    stdcall("IEnumIDList_Reset", 0, 1, folder::enum_reset),
    stdcall("IEnumIDList_Clone", 0, 2, folder::enum_clone),
    stdcall("ExtractIconExA", 231, 5, extract::extract_icon_ex_a),
    stdcall("ExtractIconEx", 230, 5, extract::extract_icon_ex_a),
    stdcall("ExtractIconExW", 232, 5, extract::extract_icon_ex_w),
    stdcall("Control_RunDLL", 148, 4, desk::control_run_dll),
    stdcall("DisplayDialogProc", 0, 4, desk::dialog_proc),
    stdcall("IUniformResourceLocatorA_SetURL", 0, 3, shortcut::set_url),
    stdcall("IUniformResourceLocatorA_GetURL", 0, 2, shortcut::get_url),
    stdcall(
        "IUniformResourceLocator_InvokeCommand",
        0,
        2,
        shortcut::invoke_command,
    ),
    stdcall("IUniformResourceLocatorW_SetURL", 0, 3, shortcut::set_url_w),
    stdcall("IUniformResourceLocatorW_GetURL", 0, 2, shortcut::get_url_w),
];

/// The vtables, by their places in this list (link.rs's and folder.rs's
/// constants), which only grows at its end.
static VTABLES: &[Vtable] = &[
    Vtable {
        name: "IShellLinkA",
        methods: &[
            "IShellLinkA_QueryInterface",
            "IShellLinkA_AddRef",
            "IShellLinkA_Release",
            "IShellLinkA_GetPath",
            "IShellLinkA_GetIDList",
            "IShellLinkA_SetIDList",
            "IShellLinkA_GetDescription",
            "IShellLinkA_SetDescription",
            "IShellLinkA_GetWorkingDirectory",
            "IShellLinkA_SetWorkingDirectory",
            "IShellLinkA_GetArguments",
            "IShellLinkA_SetArguments",
            "IShellLinkA_GetHotkey",
            "IShellLinkA_SetHotkey",
            "IShellLinkA_GetShowCmd",
            "IShellLinkA_SetShowCmd",
            "IShellLinkA_GetIconLocation",
            "IShellLinkA_SetIconLocation",
            "IShellLinkA_SetRelativePath",
            "IShellLinkA_Resolve",
            "IShellLinkA_SetPath",
        ],
    },
    Vtable {
        name: "IPersistFile",
        methods: &[
            "IShellLinkA_QueryInterface",
            "IShellLinkA_AddRef",
            "IShellLinkA_Release",
            "IPersistFile_GetClassID",
            "IPersistFile_IsDirty",
            "IPersistFile_Load",
            "IPersistFile_Save",
            "IPersistFile_SaveCompleted",
            "IPersistFile_GetCurFile",
        ],
    },
    Vtable {
        name: "IShellFolder",
        methods: &[
            "IShellFolder_QueryInterface",
            "IShellFolder_AddRef",
            "IShellFolder_Release",
            "IShellFolder_ParseDisplayName",
            "IShellFolder_EnumObjects",
            "IShellFolder_BindToObject",
            "IShellFolder_BindToStorage",
            "IShellFolder_CompareIDs",
            "IShellFolder_CreateViewObject",
            "IShellFolder_GetAttributesOf",
            "IShellFolder_GetUIObjectOf",
            "IShellFolder_GetDisplayNameOf",
            "IShellFolder_SetNameOf",
        ],
    },
    Vtable {
        name: "IEnumIDList",
        methods: &[
            "IEnumIDList_QueryInterface",
            "IShellFolder_AddRef",
            "IShellFolder_Release",
            "IEnumIDList_Next",
            "IEnumIDList_Skip",
            "IEnumIDList_Reset",
            "IEnumIDList_Clone",
        ],
    },
    Vtable {
        name: "IUniformResourceLocatorA",
        methods: &[
            "IShellLinkA_QueryInterface",
            "IShellLinkA_AddRef",
            "IShellLinkA_Release",
            "IUniformResourceLocatorA_SetURL",
            "IUniformResourceLocatorA_GetURL",
            "IUniformResourceLocator_InvokeCommand",
        ],
    },
    Vtable {
        name: "IUniformResourceLocatorW",
        methods: &[
            "IShellLinkA_QueryInterface",
            "IShellLinkA_AddRef",
            "IShellLinkA_Release",
            "IUniformResourceLocatorW_SetURL",
            "IUniformResourceLocatorW_GetURL",
            "IUniformResourceLocator_InvokeCommand",
        ],
    },
];

/// The classes CoCreateInstance makes of SHELL32's (com.rs).
pub static CLASSES: &[com::Class] = &[com::Class {
    clsid: link::CLSID_SHELL_LINK,
    dll: "SHELL32.DLL",
    name: "ShellLink",
    create: link::create,
}];

/// The InternetShortcut class (shortcut.rs). A list of its own at the end
/// of `com::CLASSES`, so the places of the classes before it, which class
/// factories in saved states hold, stay as they were.
pub static URL_CLASSES: &[com::Class] = &[com::Class {
    clsid: shortcut::CLSID_INTERNET_SHORTCUT,
    dll: "SHELL32.DLL",
    name: "InternetShortcut",
    create: shortcut::create,
}];

/// SHELL32's state: the system's.
#[derive(Clone, Debug, Default)]
pub struct State {
    /// The shell links, by their ids.
    links: Vec<Option<link::Link>>,
    /// The folder of Program Manager's group that its commands work in.
    group: Option<String>,
}

crate::state_fields!(State { links, group });

/// Program Manager's execute string `text` (progman.rs): the titles of
/// the windows to open, or None if it failed.
pub fn progman_execute(cpu: &mut Cpu, text: &str) -> Option<Vec<String>> {
    as_shell(cpu, |cpu| progman::execute(cpu, text))
}

/// Program Manager's answer to a request for `item` (progman.rs).
pub fn progman_request(cpu: &mut Cpu, item: &str) -> Option<String> {
    as_shell(cpu, |cpu| progman::request(cpu, item))
}

/// Run `work` of Program Manager's DDE server as a long-name call
/// (`DiskController::long_name_call`). On Windows 9x the 32-bit shell
/// serves it, which names files by their long names, also for a 16-bit
/// setup's DDE, which comes from no Win32 function: its group folders
/// under "Start Menu" are found by their long names on a disk image too.
fn as_shell<R>(cpu: &mut Cpu, work: impl FnOnce(&mut Cpu) -> R) -> R {
    let was = cpu.bus.disk.set_long_name_call(true);
    let result = work(cpu);
    cpu.bus.disk.set_long_name_call(was);
    result
}

/// The path of the special folder `csidl` on disk, as
/// SHGetSpecialFolderPathA gives it, made if it isn't there; None for a
/// folder that isn't on disk or isn't known (folders.rs).
pub fn special_folder_path(cpu: &mut Cpu, csidl: u32) -> Option<String> {
    folders::path(cpu, csidl)
}

/// The path of the special folder `csidl` as `special_folder_path` gives
/// it, without making anything (folders.rs).
pub fn found_folder_path(cpu: &Cpu, csidl: u32) -> Option<String> {
    folders::found_path(cpu, csidl)
}

/// Make the directory `path` and those it is in, where they aren't
/// (folders.rs).
pub fn make_directories(cpu: &mut Cpu, path: &str) {
    folders::make_directories(cpu, path);
}

/// Make the special folder at `path`, read from the Shell Folders key
/// `key`, and the special folders inside it (`folders::make_folder`).
pub fn make_folder(cpu: &mut Cpu, key: u32, path: &str) {
    folders::make_folder(cpu, Some(key), path);
}

/// The process `pid` ended.
pub fn process_ended(cpu: &mut Cpu, pid: u32) {
    link::process_ended(cpu, pid);
}

/// The address of SHELL32's function `name`.
fn address_of(name: &str) -> u32 {
    let index = APIS
        .iter()
        .position(|a| a.name == name)
        .unwrap_or_else(|| panic!("SHELL32 has no {}", name));
    super::stubs::stub_address(dll_index(), index)
}

fn dll_index() -> usize {
    super::stubs::DLLS
        .iter()
        .position(|d| d.name == DLL.name)
        .expect("SHELL32 is a built-in DLL")
}

/// DllGetClassObject(clsid, iid, out): SHELL32's classes' factories.
fn dll_get_class_object(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if super::loader::map_builtin_named(cpu, "OLE32.DLL").is_none() {
        return Some(E_OUTOFMEMORY);
    }
    Some(super::ole32::dll_get_class_object(cpu, DLL.name, args))
}

const TRUE: u32 = 1;
const E_OUTOFMEMORY: u32 = 0x8007_000E;

fn true_(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(TRUE)
}

fn null(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(0)
}

fn nothing(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(0)
}

/// SHAppBarMessage(message, data): SHELL32 passes the message to the
/// taskbar's window, and answers 0 to every message when there is none,
/// as on a Windows 95 whose shell isn't Explorer; Wine's SHELL32 does
/// the same when it finds no appbar window. There is no taskbar here,
/// and the work area is the whole screen (SPI_GETWORKAREA), so:
///
/// - ABM_NEW fails: no window becomes an application bar, and a program
///   that wanted one stays an ordinary window, which the documented
///   failure tells it. Taking the bar and ignoring it would leave the
///   work area the whole screen, under a bar the program thinks it
///   reserved.
/// - ABM_REMOVE, ABM_QUERYPOS, ABM_SETPOS, ABM_ACTIVATE and
///   ABM_WINDOWPOSCHANGED, which a program sends for the bar it
///   registered, have none to act on. The rectangle of ABM_QUERYPOS
///   stays the program's.
/// - ABM_GETSTATE: neither auto-hide nor always on top.
/// - ABM_GETTASKBARPOS fails: there is no taskbar to give the place of,
///   and the APPBARDATA stays as the program gave it.
/// - ABM_GETAUTOHIDEBAR is NULL at every edge (Myth II asks for each
///   edge before it takes the screen), and ABM_SETAUTOHIDEBAR fails.
///
/// The data is never read, so a short cbSize changes nothing.
fn sh_app_bar_message(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(0)
}

/// ShellExecuteW: Windows 95 has no Unicode shell, and the result says
/// the file wasn't found (SE_ERR_FNF).
fn not_found(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(2)
}

/// SHGetMalloc(out): the process's task allocator, as CoGetMalloc's.
/// Its methods are OLE32's, mapped if the program doesn't import it.
fn sh_get_malloc(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if super::loader::map_builtin_named(cpu, "OLE32.DLL").is_none() {
        return Some(E_OUTOFMEMORY);
    }
    super::ole32::co_get_malloc(cpu, &[1, args[0]])
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Program Manager's DDE server finds the group folders it makes by
    /// their long names on a disk image C:, also when no Win32 function
    /// runs, as for a 16-bit setup's DDE: to DOS, "Start Menu" is
    /// STARTM~1, and ShowGroup and the request for a group's items found
    /// no folder.
    #[test]
    fn program_managers_groups_have_long_names_on_a_disk_image() {
        let dir = crate::test_dir::path("progman_image");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let image = dir.join("c.img");
        crate::diskimage::DiskImage::blank_hard_disk("c.img", 8 << 20, Some("WIN"))
            .unwrap()
            .copy_to(&image)
            .unwrap();
        let mut cpu = Cpu::new(dir.clone());
        cpu.bus
            .disk
            .mount(2, &image, crate::disk::MountOptions::default(), true)
            .unwrap();
        let shown = progman_execute(
            &mut cpu,
            "[CreateGroup(My Game)][ShowGroup(My Game,1)][AddItem(C:\\GAME.EXE,Play)]",
        );
        assert!(shown.is_some());
        assert_eq!(
            progman_request(&mut cpu, "My Game").as_deref(),
            Some("Play\r\n")
        );
        let volume = cpu.bus.disk.fat_volume(2).unwrap();
        let link = ["WINDOWS", "STARTM~1", "PROGRAMS", "MYGAME~1", "PLAY.LNK"];
        assert!(volume.find(&link).is_ok());

        // The group deleted in the same transaction must not open.
        let shown = progman_execute(&mut cpu, "[CreateGroup(Test)][DeleteGroup(Test)]");
        assert_eq!(shown, Some(Vec::new()));
        let shown = progman_execute(&mut cpu, "[DeleteGroup(My Game)][CreateGroup(My Game)]");
        assert_eq!(shown, Some(vec!["My Game".to_string()]));
        assert!(progman::exists(&mut cpu, "My Game"));
    }
}
