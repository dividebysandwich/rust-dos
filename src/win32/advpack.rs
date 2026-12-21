//! ADVPACK.DLL: the advanced INF installer of Internet Explorer's time.
//! Setup programs ask it what kind of Windows they run on (IsNTAdmin is
//! FALSE, as Windows 9x has no administrators), and IExpress packages,
//! Windows Media Player 6.4's and DirectX Media's among them, install
//! their INF files with it: `rundll32 advpack.dll,LaunchINFSection
//! file.inf,section,flags,reboot`, or LaunchINFSectionEx.
//!
//! An install of a section does what Windows 98's ADVPACK does, in its
//! order:
//!
//! 1. CustomDestination: the LDIDs the section names (49000 and up) get
//!    their folders, from a registry value, or the default the line
//!    gives when the value isn't there. "SourceDir" is the INF's folder.
//! 2. RunPreSetupCommands: each command line of the sections it lists
//!    runs, and ADVPACK waits for it to end.
//! 3. UnRegisterOCXs: each DLL listed is loaded and its
//!    DllUnregisterServer called.
//! 4. The files (CopyFiles, DelFiles, RenFiles) are copied, deleted and
//!    renamed, then the registry (DelReg, AddReg) and the INI files
//!    (UpdateInis) are changed: inf.rs's engine, as SETUPX runs it.
//!    PerUserInstall writes its Active Setup key.
//! 5. RegisterOCXs: each DLL is loaded and its DllRegisterServer called,
//!    in the program's own process, as on Windows, between
//!    OleInitialize and OleUninitialize.
//! 6. RunPostSetupCommands, as the pre-setup ones.
//! 7. DelDirs: the folders listed go, if they are empty.
//!
//! DelNode deletes a file, or a folder with what is in it, and
//! DelNodeRunDLL32 is the same for RUNDLL32: Windows Installer's own
//! setup (INSTMSI.EXE, which Soldiers of Anarchy's setup runs) leaves
//! `rundll32 advpack.dll,DelNodeRunDLL32 "folder"` in RunOnce, to delete
//! its temporary folder after the restart.
//!
//! RegInstall installs a section of the INF that a module carries as its
//! REGINST resource, as COM DLLs such as MSXML 3 register themselves. It
//! writes the INF, with the strings it defines, to a file in the
//! temporary folder, installs it as LaunchINFSection does, and deletes
//! the file at the end.
//!
//! The folder of the INF, which the source files are in, is its path's,
//! or else the current folder if the INF is there, or else Windows' INF
//! folder. A failure stops the install where Wine's ADVPACK stops it:
//! after the commands of a list that one of them failed in, at a DLL
//! that doesn't load or has no registration function, or when the files
//! can't be copied. The function then returns 1 (ADV_FAILURE), else 0;
//! RegInstall returns E_FAIL or S_OK.
//! Windows' ADVPACK says what failed in a message box unless the install
//! is quiet; here the log says it.
//!
//! The commands and the registrations call into the program, so the
//! install is a task (task.rs). Its plan, the steps to take, is made at
//! its start and written to the task's scratch space on the thread's
//! stack, and each step reads the next one from there, so a state saved
//! while a command runs goes on from it. A command is started with
//! CreateProcessA and waited for with MsgWaitForMultipleObjects, the
//! messages that come in meanwhile dispatched, as Windows' ADVPACK does:
//! a program that sends a message to every window doesn't wait on the
//! installer's. Windows' ADVPACK imports USER32 for that, so the task
//! loads USER32 before the first command, for a caller that hasn't.
//!
//! Not done, and written to the log: the keys of a section that aren't
//! above (BeginPrompt and EndPrompt, the prompts of an install that isn't
//! quiet, among them); the prompt for a folder that a CustomDestination's
//! flag 4 asks for, whose default is taken; the backup that
//! LaunchINFSectionEx's ALINF_BKINSTALL asks for; a CAB it names (the
//! files are looked for in its folder, as Wine's ADVPACK does); the
//! DllInstall flags of RegisterOCXs; and a restart the command line asks
//! for.

use super::inf::{self, Inf, Install};
use super::kernel32;
use super::registry;
use super::stubs::{Api, Conv, Dll};
use super::task::{self, Next, Task};
use crate::cpu::Cpu;

pub static DLL: Dll = Dll {
    name: "ADVPACK.DLL",
    base: 0xBFE8_0000,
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
    stdcall("IsNTAdmin", 15, 2, is_nt_admin),
    stdcall("NeedReboot", 18, 1, false_),
    stdcall("NeedRebootInit", 19, 0, false_),
    stdcall("LaunchINFSection", 16, 4, launch_inf_section),
    stdcall("LaunchINFSectionEx", 17, 4, launch_inf_section_ex),
    stdcall("DelNode", 4, 2, del_node),
    stdcall("DelNodeRunDLL32", 5, 4, del_node_run_dll32),
    stdcall("RegInstall", 22, 3, reg_install),
];

/// IsNTAdmin(reserved, reserved): FALSE, as on Windows 9x.
fn is_nt_admin(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(0)
}

fn false_(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(0)
}

/// What LaunchINFSection and LaunchINFSectionEx return: ADV_SUCCESS,
/// ADV_FAILURE, and E_INVALIDARG for an Ex that names neither the INF
/// nor the CAB by its full path.
const ADV_SUCCESS: u32 = 0;
const ADV_FAILURE: u32 = 1;
const E_INVALIDARG: u32 = 0x8007_0057;

/// LaunchINFSectionEx's flags that ask for what isn't done: the backup
/// of what the install replaces, a rollback from it, and a check of it.
const ALINF_BKINSTALL: u32 = 0x20;
const ALINF_ROLLBACK: u32 = 0x40;
const ALINF_CHECKBKDATA: u32 = 0x80;

/// A CustomDestination's flag that asks the user for the folder.
const CUSTOM_PROMPT: u32 = 0x04;

/// LoadLibraryExA's flag: a DLL named by its path finds the DLLs it
/// imports in its own folder.
const LOAD_WITH_ALTERED_SEARCH_PATH: u32 = 8;
const INFINITE: u32 = 0xFFFF_FFFF;
/// MsgWaitForMultipleObjects' QS_ALLINPUT, and what it returns when the
/// process ended and when a message came.
const QS_ALLINPUT: u32 = 0x04FF;
const WAIT_OBJECT_0: u32 = 0;
const WAIT_MESSAGE: u32 = 1;
const PM_REMOVE: u32 = 1;

/// The longest command line LaunchINFSection reads.
const MAX_LINE: usize = 4096;

/// What DelNode returns: S_OK, or E_FAIL when anything it was to
/// delete is still there, or it refuses the path.
const S_OK: u32 = 0;
const E_FAIL: u32 = 0x8000_4005;

/// DelNode's flags: delete the folder only if it is empty; keep its
/// subfolders, and what is in them; keep the folder itself.
const ADN_DEL_IF_EMPTY: u32 = 1;
const ADN_DONT_DEL_SUBDIRS: u32 = 2;
const ADN_DONT_DEL_DIR: u32 = 4;
/// A flag that Windows 98's DelNode reads and Microsoft's documentation
/// leaves out: delete Windows' own folders too (`windows_folder`).
const DEL_WINDOWS_FOLDERS: u32 = 0x4000_0000;

const FILE_ATTRIBUTE_DIRECTORY: u32 = 0x10;

/// DelNode(path, flags): delete the file `path`, or the folder with its
/// files and subfolders, as `flags` allow. Read-only files and folders
/// go too.
fn del_node(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let path = read_line(cpu, args[0]).unwrap_or_default();
    Some(delete_node(cpu, &path, args[1]))
}

/// DelNodeRunDLL32(hwnd, instance, command line, show): DelNode for
/// "path,flags", the flags a decimal number as atoi reads it, 0 when
/// there are none. It returns what DelNode returns.
fn del_node_run_dll32(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let line = read_line(cpu, args[2]).unwrap_or_default();
    let params = parameters(&line);
    let param = |i: usize| params.get(i).cloned().flatten().unwrap_or_default();
    let flags = atoi(&param(1));
    Some(delete_node(cpu, &param(0), flags))
}

/// DelNode, with what it did in the log.
fn delete_node(cpu: &mut Cpu, path: &str, flags: u32) -> u32 {
    let result = node(cpu, path, flags);
    cpu.bus.log_string(&format!(
        "[W32] ADVPACK.DelNode {path} (flags {flags:#x}): {}",
        if result == S_OK { "deleted" } else { "failed" }
    ));
    result
}

/// Delete `path` as Windows 98's DelNode does with `flags`. It takes
/// only a path on a drive ("C:..."), three characters long at least. It
/// clears the attributes of each file and folder before it deletes it,
/// and it deletes what is in a folder with the flags 0, whatever `flags`
/// are, and stops at the first that stays. ADN_DONT_DEL_SUBDIRS keeps
/// the subfolders, and then a folder that stays isn't a failure.
fn node(cpu: &mut Cpu, path: &str, flags: u32) -> u32 {
    let b = path.as_bytes();
    if b.len() < 3 || b[1] != b':' {
        return E_FAIL;
    }
    // A path that isn't there is a folder to Windows 98's DelNode, as
    // GetFileAttributesA's 0xFFFFFFFF has the folder's bit, and fails
    // as one, whatever the flags.
    let Ok(attributes) = kernel32::files::attributes(cpu, path) else {
        return E_FAIL;
    };
    if attributes & FILE_ATTRIBUTE_DIRECTORY == 0 {
        let _ = kernel32::files::set_attributes(cpu, path, 0);
        return hresult(kernel32::files::delete_file(cpu, path).is_ok());
    }
    if flags & ADN_DEL_IF_EMPTY != 0 {
        let _ = kernel32::files::set_attributes(cpu, path, 0);
        return hresult(kernel32::files::remove_directory(cpu, path).is_ok());
    }
    if flags & DEL_WINDOWS_FOLDERS == 0 && windows_folder(cpu, path) {
        cpu.bus.log_string(&format!(
            "[W32] ADVPACK.DelNode: {path} is Windows' own folder, which stays"
        ));
        return E_FAIL;
    }
    let Ok(entries) = kernel32::files::find(cpu, path, "*.*") else {
        return E_FAIL;
    };
    for entry in entries {
        let folder = entry.attributes & FILE_ATTRIBUTE_DIRECTORY != 0;
        let dots = entry.name == "." || entry.name == "..";
        if folder && (dots || flags & ADN_DONT_DEL_SUBDIRS != 0) {
            continue;
        }
        if node(cpu, &join(path, &entry.name), 0) != S_OK {
            return E_FAIL;
        }
    }
    if flags & ADN_DONT_DEL_DIR != 0 {
        return S_OK;
    }
    let removed = node(cpu, path, ADN_DEL_IF_EMPTY) == S_OK;
    hresult(removed || flags & ADN_DONT_DEL_SUBDIRS != 0)
}

fn hresult(done: bool) -> u32 {
    if done { S_OK } else { E_FAIL }
}

/// Whether DelNode refuses the folder `path` as Windows' own: Windows'
/// folder, the root of its drive, the System folder, or the Program
/// Files folder by its long or its short name. As in Windows 98, the
/// names are compared as they are written, case aside, with a backslash
/// at the end.
fn windows_folder(cpu: &mut Cpu, path: &str) -> bool {
    let with_slash = |p: &str| {
        if p.ends_with('\\') {
            p.to_string()
        } else {
            format!("{p}\\")
        }
    };
    let windows = kernel32::path::WINDOWS;
    let mut folders = vec![
        windows.to_string(),
        windows[..3].to_string(),
        kernel32::path::SYSTEM.to_string(),
    ];
    let program_files = registry::string_value(
        cpu,
        registry::HKEY_LOCAL_MACHINE,
        r"Software\Microsoft\Windows\CurrentVersion",
        "ProgramFilesDir",
    )
    .filter(|p| !p.is_empty());
    if let Some(program_files) = program_files {
        folders.push(kernel32::path::short_path(cpu, &program_files));
        folders.push(program_files);
    }
    let path = with_slash(path);
    folders
        .iter()
        .any(|folder| with_slash(folder).eq_ignore_ascii_case(&path))
}

/// The number at the start of `text` as the C library's atoi reads it:
/// spaces and tabs, a sign, then decimal digits up to the first that
/// isn't one; 0 for none.
fn atoi(text: &str) -> u32 {
    let text = text.trim_start_matches([' ', '\t']);
    let (negative, digits) = match text.as_bytes().first() {
        Some(b'-') => (true, &text[1..]),
        Some(b'+') => (false, &text[1..]),
        _ => (false, text),
    };
    let value = digits
        .bytes()
        .take_while(u8::is_ascii_digit)
        .fold(0u32, |n, d| n.wrapping_mul(10).wrapping_add(u32::from(d - b'0')));
    if negative { value.wrapping_neg() } else { value }
}

/// LaunchINFSection(hwnd, instance, command line, show): install the
/// section of the INF file the command line names, as
/// "file,section,flags,reboot". No section is DefaultInstall.
fn launch_inf_section(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(line) = read_line(cpu, args[2]) else {
        return Some(ADV_FAILURE);
    };
    cpu.bus
        .log_string(&format!("[W32] ADVPACK.LaunchINFSection: {line}"));
    let params = parameters(&line);
    let param = |i: usize| params.get(i).cloned().flatten().unwrap_or_default();
    log_reboot(cpu, &param(3));
    begin(cpu, &param(0), &param(1), None, None)
}

/// LaunchINFSectionEx(hwnd, instance, command line, show): the same for
/// "file,section,cab,flags,reboot", where the file or the CAB is named
/// by its full path.
fn launch_inf_section_ex(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(line) = read_line(cpu, args[2]) else {
        return Some(ADV_FAILURE);
    };
    cpu.bus
        .log_string(&format!("[W32] ADVPACK.LaunchINFSectionEx: {line}"));
    let params = parameters(&line);
    let param = |i: usize| params.get(i).cloned().flatten().unwrap_or_default();
    let (file, section, cab) = (param(0), param(1), param(2));
    if !is_full_path(&cab) && !is_full_path(&file) {
        return Some(E_INVALIDARG);
    }
    let flags = inf::number(&param(3));
    if flags & (ALINF_BKINSTALL | ALINF_ROLLBACK | ALINF_CHECKBKDATA) != 0 {
        cpu.bus.log_string(&format!(
            "[W32] ADVPACK: the backup or rollback of the flags {flags:#x} isn't done"
        ));
    }
    let mut source = None;
    if !cab.is_empty() {
        cpu.bus.log_string(&format!(
            "[W32] ADVPACK: {cab} isn't unpacked: the files are looked for in its folder"
        ));
        let from = if is_full_path(&cab) { &cab } else { &file };
        source = from.rsplit_once('\\').map(|(dir, _)| dir.to_string());
    }
    log_reboot(cpu, &param(4));
    begin(cpu, &file, &section, source.as_deref(), None)
}

/// RegInstall(module, section, table): install the section `section` of
/// the INF that is the module's resource of the type and the name
/// "REGINST", as LaunchINFSection does a file's, with its result as an
/// HRESULT: S_OK, or E_FAIL when the module has no such resource or the
/// install fails. A section the INF doesn't have installs nothing, and
/// gives S_OK. COM DLLs register themselves this way: MSXML 3's
/// DllRegisterServer does, which Etherlords II's setup calls.
///
/// The INF is written to a file in the temporary folder for the
/// install, and deleted after it. Its `%name%` strings are, the first
/// definition of a name winning, those that RegInstall defines with the
/// module's path, then the table's, a STRTABLEA (a count, and the
/// address of that many pairs of addresses of a name and a value), then
/// those of the INF's [Strings]. What Windows 98 SE's defines
/// (`fixtures/probe-reginstall`): `_MOD_PATH` and `_SYS_MOD_PATH`
/// without a table; `_MOD_PATH` alone with a table that names
/// `_SYS_MOD_PATH`, whose own `_MOD_PATH` then goes unused; and
/// `_SYS_MOD_PATH` alone with a table that doesn't, which leaves
/// `%_MOD_PATH%` as it is. MSXML 3 passes a table of the last kind, and
/// its INF needs `_SYS_MOD_PATH`. One of three runs of the probe left
/// `%_SYS_MOD_PATH%` as it was in one case of that kind; the others,
/// and every run for a DLL in the system folder, put the path in.
fn reg_install(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[module, section, table] = args else {
        unreachable!()
    };
    let section = read_line(cpu, section).unwrap_or_default();
    if cpu.bus.guest_faulted() {
        return None;
    }
    let Ok((at, size)) = kernel32::resource_named(cpu, module, "REGINST", "REGINST") else {
        cpu.bus
            .log_string(&format!("[W32] ADVPACK.RegInstall: {module:08X} has no REGINST"));
        return Some(E_FAIL);
    };
    let mut resource = vec![0; size as usize];
    cpu.bus.guest_read_bytes(at, &mut resource);
    let given = table_strings(cpu, table)?;
    // The module's path as GetModuleFileNameA gives it: NULL is the
    // program, as it is for the resource above.
    let process = super::process(cpu);
    let base = if module == 0 {
        process.image_base
    } else {
        module
    };
    let path = process
        .modules
        .iter()
        .find(|m| m.base == base)
        .map(|m| m.path.clone())
        .unwrap_or_default();
    let names_sys = given
        .iter()
        .any(|(name, _)| name.eq_ignore_ascii_case("_SYS_MOD_PATH"));
    let mut strings = Vec::new();
    if table == 0 || names_sys {
        strings.push(("_MOD_PATH".to_string(), path.clone()));
    }
    if table == 0 || !names_sys {
        strings.push(("_SYS_MOD_PATH".to_string(), path.clone()));
    }
    strings.extend_from_slice(&given);
    let mut text = b"[Strings]\r\n".to_vec();
    for (name, value) in &strings {
        let line = format!("{}=\"{}\"\r\n", name, value.replace('"', "\"\""));
        text.extend_from_slice(&crate::dosstr::to_bytes(&line));
    }
    text.extend_from_slice(&resource);
    cpu.bus.log_string(&format!(
        "[W32] ADVPACK.RegInstall: [{section}] of {path}'s REGINST, {} strings of a table",
        given.len()
    ));
    if !Inf::parse(&text).has_section(&section) {
        return Some(S_OK);
    }
    let dir = kernel32::files::temp_dir(cpu);
    let Some(file) = (0..0x1_0000u32)
        .map(|n| format!("{dir}RGI{n:04X}.INF"))
        .find(|f| !kernel32::files::name_taken(cpu, f))
    else {
        return Some(E_FAIL);
    };
    if kernel32::files::write_whole(cpu, &file, &text).is_err() {
        cpu.bus
            .log_string(&format!("[W32] ADVPACK.RegInstall: {file} can't be written"));
        return Some(E_FAIL);
    }
    begin(cpu, &file, &section, None, Some(&file))
}

/// The strings of RegInstall's table at `at`: its names and values, in
/// its order. None if a page isn't there; no strings for a null
/// pointer.
fn table_strings(cpu: &mut Cpu, at: u32) -> Option<Vec<(String, String)>> {
    let mut strings = Vec::new();
    if at == 0 {
        return Some(strings);
    }
    let count = cpu.bus.guest_read_32(at);
    let entries = cpu.bus.guest_read_32(at + 4);
    if cpu.bus.guest_faulted() {
        return None;
    }
    for i in 0..count.min(0x1_0000) {
        let entry = entries.wrapping_add(i * 8);
        let (name, value) = (cpu.bus.guest_read_32(entry), cpu.bus.guest_read_32(entry + 4));
        let name = cpu.bus.guest_read_asciiz(name, MAX_LINE);
        let value = cpu.bus.guest_read_asciiz(value, MAX_LINE);
        if cpu.bus.guest_faulted() {
            return None;
        }
        strings.push((
            crate::dosstr::from_bytes(&name),
            crate::dosstr::from_bytes(&value),
        ));
    }
    Some(strings)
}

/// The command line at `at`, None for a null pointer.
fn read_line(cpu: &mut Cpu, at: u32) -> Option<String> {
    if at == 0 {
        return None;
    }
    let bytes = cpu.bus.guest_read_asciiz(at, MAX_LINE);
    Some(crate::dosstr::from_bytes(&bytes))
}

fn log_reboot(cpu: &mut Cpu, reboot: &str) {
    if reboot.eq_ignore_ascii_case("A") {
        cpu.bus
            .log_string("[W32] ADVPACK: the restart the command line asks for isn't done");
    }
}

/// The parameters of a command line separated by commas, as Windows 98's
/// ADVPACK reads them for LaunchINFSection and DelNodeRunDLL32: a quote
/// anywhere in one starts or ends a quoted part, whose commas it keeps,
/// and goes, while two quotes in a quoted part are one. The spaces and
/// tabs around a parameter go, and an empty one is None.
fn parameters(line: &str) -> Vec<Option<String>> {
    let mut out = Vec::new();
    let mut token = String::new();
    let mut quoted = false;
    let mut chars = line.chars().peekable();
    loop {
        let c = chars.next();
        match c {
            Some('"') if quoted && chars.peek() == Some(&'"') => {
                chars.next();
                token.push('"');
            }
            Some('"') => quoted = !quoted,
            Some(c) if c != ',' || quoted => token.push(c),
            _ => {
                let text = token.trim_matches([' ', '\t']);
                out.push((!text.is_empty()).then(|| text.to_string()));
                token.clear();
            }
        }
        if c.is_none() {
            return out;
        }
    }
}

/// Whether `path` is a full path: a drive's or a network share's.
fn is_full_path(path: &str) -> bool {
    let b = path.as_bytes();
    b.len() >= 3 && ((b[1] == b':' && b[2] == b'\\') || (b[0] == b'\\' && b[1] == b'\\'))
}

/// What a step of the plan is: its first byte in the scratch space.
mod kind {
    /// The end of the plan.
    pub const END: u8 = 0;
    /// The folder of the INF file, the source of its files.
    pub const DIR: u8 = b'W';
    /// The INF file's path.
    pub const FILE: u8 = b'F';
    /// The install section.
    pub const SECTION: u8 = b'S';
    /// An LDID's folder, "ldid=folder", from CustomDestination.
    pub const LDID: u8 = b'L';
    /// The start of a list of RunPreSetupCommands or
    /// RunPostSetupCommands, with no text: after a command of the list
    /// before it failed, the install stops here.
    pub const LIST: u8 = b'-';
    /// A command of RunPreSetupCommands.
    pub const PRE: u8 = b'P';
    /// A DLL of UnRegisterOCXs.
    pub const UNREGISTER: u8 = b'U';
    /// The files, the registry, the INI files and PerUserInstall.
    pub const INSTALL: u8 = b'I';
    /// A DLL of RegisterOCXs.
    pub const REGISTER: u8 = b'O';
    /// A command of RunPostSetupCommands.
    pub const POST: u8 = b'R';
    /// A folder of DelDirs.
    pub const DEL_DIR: u8 = b'D';
    /// The INF file RegInstall wrote, deleted at the end: the install's
    /// result is then an HRESULT.
    pub const TEMP: u8 = b'T';
}

/// The scratch space, by offset: the structures the calls take, the
/// names they look for, then the plan, each step a kind byte and its
/// text with a zero after it, the last step `kind::END`.
const S_PROCESS_INFO: u32 = 0;
const S_STARTUP_INFO: u32 = 16;
const STARTUP_INFO_SIZE: u32 = 68;
const S_MSG: u32 = S_STARTUP_INFO + STARTUP_INFO_SIZE;
const MSG_SIZE: u32 = 28;
/// The process a command started: the handle array of the wait.
const S_HANDLE: u32 = S_MSG + MSG_SIZE;
const S_NAMES: u32 = S_HANDLE + 4;
/// The names at `S_NAMES`, each with a zero after it, in this order.
const NAMES: [&str; 6] = [
    "OLE32.DLL",
    "OleInitialize",
    "OleUninitialize",
    "DllRegisterServer",
    "DllUnregisterServer",
    "USER32.DLL",
];
const N_OLE32: usize = 0;
const N_OLE_INITIALIZE: usize = 1;
const N_OLE_UNINITIALIZE: usize = 2;
const N_REGISTER: usize = 3;
const N_UNREGISTER: usize = 4;
const N_USER32: usize = 5;

/// The offset of the name `i` of `NAMES` in the scratch space.
fn name_offset(i: usize) -> u32 {
    S_NAMES + NAMES[..i].iter().map(|n| n.len() as u32 + 1).sum::<u32>()
}

/// Where the plan starts in the scratch space.
fn plan_offset() -> u32 {
    (name_offset(NAMES.len()) + 3) & !3
}

/// The task's variables. The plan comes in the variables after
/// `V_PLAN`, four bytes to a word, and the first step moves it to the
/// scratch space.
const V_CURSOR: usize = 0;
/// 1 once a step failed.
const V_FAILED: usize = 1;
/// The kind of the step that ran last: after a failure, the install
/// stops before a step of another kind.
const V_GROUP: usize = 2;
/// OLE32's module, while the registrations have it loaded.
const V_OLE: usize = 3;
/// What became of OLE32 (`ole`).
const V_OLE_STATE: usize = 4;
/// The DLL being registered.
const V_MODULE: usize = 5;
/// USER32's module, which the waits for the commands use, as Windows'
/// ADVPACK imports it: loaded before the first command, 0 if it didn't
/// load.
const V_USER: usize = 6;
/// 1 once USER32 was loaded (or failed to).
const V_USER_STATE: usize = 7;
/// The plan's length in bytes.
const V_PLAN: usize = 8;

/// `V_OLE_STATE`: OLE32 isn't loaded (UnRegisterOCXs and RegisterOCXs
/// each load it and let it go); it is, or failed to load; its
/// OleInitialize succeeded; OleUninitialize was called.
mod ole {
    pub const NONE: u32 = 0;
    pub const LOADED: u32 = 1;
    pub const INITIALIZED: u32 = 2;
    pub const UNINITIALIZED: u32 = 3;
}

/// The task's steps, each given what the call before it returned.
mod step {
    pub const INIT: u16 = 0;
    pub const NEXT: u16 = 1;
    pub const STARTED: u16 = 2;
    pub const WAITED: u16 = 3;
    pub const PEEKED: u16 = 4;
    pub const DISPATCHED: u16 = 5;
    pub const OLE_LOADED: u16 = 6;
    pub const OLE_FOUND: u16 = 7;
    pub const OLE_INITIALIZED: u16 = 8;
    pub const LOADED: u16 = 9;
    pub const FOUND: u16 = 10;
    pub const REGISTERED: u16 = 11;
    pub const FREED: u16 = 12;
    pub const UNINIT_FOUND: u16 = 13;
    pub const UNINITIALIZED: u16 = 14;
    pub const OLE_FREED: u16 = 15;
    pub const USER_LOADED: u16 = 16;
    pub const USER_FREED: u16 = 17;
}

/// The install of `section` of the INF file `name`: its plan made and
/// its task started. `source` is the folder of the INF when `name` names
/// none. `temp` is RegInstall's file, deleted at the end.
fn begin(
    cpu: &mut Cpu,
    name: &str,
    section: &str,
    source: Option<&str>,
    temp: Option<&str>,
) -> Option<u32> {
    let Some(plan) = plan(cpu, name, section, source, temp) else {
        if let Some(temp) = temp {
            let _ = kernel32::files::delete_file(cpu, temp);
            return Some(E_FAIL);
        }
        return Some(ADV_FAILURE);
    };
    let mut vars = vec![0; V_PLAN + 1];
    vars[V_PLAN] = plan.len() as u32;
    vars.extend(
        plan.chunks(4)
            .map(|c| c.iter().rev().fold(0, |w, &b| w << 8 | b as u32)),
    );
    let scratch = plan_offset() + plan.len() as u32;
    task::start(cpu, task::ADVPACK, vars, (scratch + 3) & !3)
}

/// The plan of an install: the INF's folder, path, section and LDIDs,
/// then the steps. None, written to the log, when the INF or its section
/// isn't there.
fn plan(
    cpu: &mut Cpu,
    name: &str,
    section: &str,
    source: Option<&str>,
    temp: Option<&str>,
) -> Option<Vec<u8>> {
    let file_name = name.rsplit_once('\\').map_or(name, |(_, f)| f);
    let dir = match name.rsplit_once('\\') {
        Some((dir, _)) => dir.to_string(),
        None => match source.filter(|s| !s.is_empty()) {
            Some(source) => source.trim_end_matches('\\').to_string(),
            None => {
                let current = kernel32::files::current_directory(cpu);
                if kernel32::files::is_file(cpu, &join(&current, file_name)) {
                    current.trim_end_matches('\\').to_string()
                } else {
                    format!("{}\\INF", super::loader::WINDOWS_DIR)
                }
            }
        },
    };
    let path = join(&dir, file_name);
    let section = if section.is_empty() {
        "DefaultInstall"
    } else {
        section
    };
    let Ok((text, _, _)) = kernel32::read_path(cpu, &path) else {
        cpu.bus
            .log_string(&format!("[W32] ADVPACK: {path} isn't there"));
        return None;
    };
    let file = Inf::parse(&text);
    if !file.has_section(section) {
        cpu.bus
            .log_string(&format!("[W32] ADVPACK: {path} has no [{section}]"));
        return None;
    }
    let ldids = custom_destinations(cpu, &file, section, &dir);
    let dirs = dirs_of(&dir, &ldids);
    // The lines of each list the key names, a list to a vector.
    let lists = |key: &str| -> Vec<Vec<String>> {
        names(&file, section, key, &dirs)
            .iter()
            .map(|list| {
                file.lines(list)
                    .iter()
                    .map(|line| line_text(&file, line, &dirs))
                    .filter(|text| !text.is_empty())
                    .collect()
            })
            .collect()
    };
    let mut steps: Vec<(u8, String)> = vec![
        (kind::DIR, dir.clone()),
        (kind::FILE, path),
        (kind::SECTION, section.to_string()),
    ];
    if let Some(temp) = temp {
        steps.push((kind::TEMP, temp.to_string()));
    }
    for (ldid, folder) in &ldids {
        steps.push((kind::LDID, format!("{ldid}={folder}")));
    }
    for list in lists("RunPreSetupCommands") {
        steps.push((kind::LIST, String::new()));
        steps.extend(list.into_iter().map(|command| (kind::PRE, command)));
    }
    for dll in ocxs(cpu, &file, section, "UnRegisterOCXs", &dirs) {
        steps.push((kind::UNREGISTER, dll));
    }
    steps.push((kind::INSTALL, String::new()));
    for dll in ocxs(cpu, &file, section, "RegisterOCXs", &dirs) {
        steps.push((kind::REGISTER, dll));
    }
    for list in lists("RunPostSetupCommands") {
        steps.push((kind::LIST, String::new()));
        steps.extend(list.into_iter().map(|command| (kind::POST, command)));
    }
    for folder in lists("DelDirs").into_iter().flatten() {
        steps.push((kind::DEL_DIR, folder));
    }
    log_left_out(cpu, &file, section);
    Some(encode(&steps))
}

/// The bytes of a plan's steps.
fn encode(steps: &[(u8, String)]) -> Vec<u8> {
    let mut plan = Vec::new();
    for (kind, text) in steps {
        plan.push(*kind);
        plan.extend_from_slice(&crate::dosstr::to_bytes(text));
        plan.push(0);
    }
    plan.push(kind::END);
    plan
}

/// The DLLs the lists of the key `key` of `section` name (RegisterOCXs,
/// UnRegisterOCXs): the first field of each line. A line that starts
/// with '@' has no effect, as in Wine's ADVPACK. The fields after the
/// first, DllInstall's flags and command line, aren't followed.
fn ocxs(
    cpu: &mut Cpu,
    file: &Inf,
    section: &str,
    key: &str,
    dirs: &dyn Fn(u16) -> Option<String>,
) -> Vec<String> {
    let mut out = Vec::new();
    for list in names(file, section, key, dirs) {
        for line in file.lines(&list) {
            let dll = line
                .fields
                .first()
                .map_or(String::new(), |f| file.expand(f, dirs));
            if line.key.is_some() || dll.is_empty() || dll.starts_with('@') {
                continue;
            }
            if line.fields.iter().skip(1).any(|f| !f.is_empty()) {
                cpu.bus.log_string(&format!(
                    "[W32] ADVPACK: [{list}] {dll}: DllInstall isn't called"
                ));
            }
            out.push(dll);
        }
    }
    out
}

/// The text of a line of a list of commands or folders, as SETUPAPI's
/// SetupGetLineText gives it: its fields, expanded and joined by commas,
/// after its key and an '=' if it has one.
fn line_text(file: &Inf, line: &inf::Line, dirs: &dyn Fn(u16) -> Option<String>) -> String {
    let fields: Vec<String> = line.fields.iter().map(|f| file.expand(f, dirs)).collect();
    let text = fields.join(",");
    match &line.key {
        Some(key) => format!("{}={text}", file.expand(key, dirs)),
        None => text,
    }
}

/// The sections a key of the install section lists, as `RegisterOCXs =
/// a, b` does.
fn names(
    file: &Inf,
    section: &str,
    key: &str,
    dirs: &dyn Fn(u16) -> Option<String>,
) -> Vec<String> {
    file.lines(section)
        .iter()
        .filter(|l| {
            l.key
                .as_deref()
                .is_some_and(|k| k.eq_ignore_ascii_case(key))
        })
        .flat_map(|l| l.fields.iter())
        .map(|f| file.expand(f, dirs))
        .filter(|f| !f.is_empty())
        .collect()
}

/// The keys of an install section that are carried out here, and those
/// that only describe the install.
const DONE: &[&str] = &[
    "CopyFiles",
    "DelFiles",
    "RenFiles",
    "AddReg",
    "DelReg",
    "UpdateInis",
    "RunPreSetupCommands",
    "RunPostSetupCommands",
    "RegisterOCXs",
    "UnRegisterOCXs",
    "CustomDestination",
    "PerUserInstall",
    "DelDirs",
    "RequiredEngine",
    "ComponentName",
    "ComponentVersion",
];

/// Write to the log the keys of `section` that aren't carried out.
fn log_left_out(cpu: &mut Cpu, file: &Inf, section: &str) {
    for line in file.lines(section) {
        let Some(key) = line.key.as_deref() else {
            continue;
        };
        if !DONE.iter().any(|k| k.eq_ignore_ascii_case(key)) {
            cpu.bus.log_string(&format!(
                "[W32] ADVPACK: [{section}] {key}= isn't carried out by the built-in Windows"
            ));
        }
    }
}

/// `name` in the folder `dir`.
fn join(dir: &str, name: &str) -> String {
    format!("{}\\{}", dir.trim_end_matches('\\'), name)
}

/// The folders of the LDIDs for an install from the folder `dir`: those
/// CustomDestination gave, the source, and Windows' own.
fn dirs_of(dir: &str, ldids: &[(u16, String)]) -> impl Fn(u16) -> Option<String> + use<> {
    let (dir, ldids) = (dir.to_string(), ldids.to_vec());
    move |ldid| {
        ldids
            .iter()
            .rev()
            .find(|(l, _)| *l == ldid)
            .map(|(_, path)| path.clone())
            .or_else(|| (ldid == inf::LDID_SRCPATH).then(|| dir.clone()))
            .or_else(|| inf::standard_dir(ldid))
    }
}

/// A line of a CustomDestination section: its LDIDs, the section that
/// gives their folder and its flags. "49000,49001=Dir,5" has no key in an
/// INF's reading, as its '=' comes after a comma; "49000=Dir" has one.
fn destination_line(line: &inf::Line) -> Option<(Vec<u16>, String, u32)> {
    let (ids, values): (Vec<String>, Vec<String>) = match &line.key {
        Some(key) => (vec![key.clone()], line.fields.clone()),
        None => {
            let at = line.fields.iter().position(|f| f.contains('='))?;
            let (last, value) = line.fields[at].split_once('=')?;
            let mut ids = line.fields[..at].to_vec();
            ids.push(last.to_string());
            let mut values = vec![value.to_string()];
            values.extend_from_slice(&line.fields[at + 1..]);
            (ids, values)
        }
    };
    let ids = ids.iter().filter_map(|i| i.trim().parse().ok()).collect();
    let section = values.first()?.trim().to_string();
    let flags = values.get(1).map_or(0, |f| inf::number(f));
    Some((ids, section, flags))
}

/// The LDIDs the CustomDestination sections of `section` give folders,
/// in their order: a later one can use an earlier one's folder.
fn custom_destinations(cpu: &mut Cpu, file: &Inf, section: &str, dir: &str) -> Vec<(u16, String)> {
    let mut ldids: Vec<(u16, String)> = Vec::new();
    let lists = names(file, section, "CustomDestination", &dirs_of(dir, &ldids));
    for list in lists {
        for line in file.lines(&list) {
            let Some((ids, from, flags)) = destination_line(line) else {
                continue;
            };
            let folder = if from.eq_ignore_ascii_case("SourceDir") {
                dir.to_string()
            } else {
                destination(cpu, file, &from, &dirs_of(dir, &ldids))
            };
            if flags & CUSTOM_PROMPT != 0 {
                cpu.bus.log_string(&format!(
                    "[W32] ADVPACK: [{list}] asks for a folder: {folder} is taken"
                ));
            }
            for id in ids {
                cpu.bus
                    .log_string(&format!("[W32] ADVPACK: LDID {id} is {folder}"));
                ldids.push((id, folder.clone()));
            }
        }
    }
    ldids
}

/// The folder the section `name` of a CustomDestination gives: its first
/// line names a registry value (root, key, name) and the folder to take
/// when the value isn't there (its fifth field).
fn destination(
    cpu: &mut Cpu,
    file: &Inf,
    name: &str,
    dirs: &dyn Fn(u16) -> Option<String>,
) -> String {
    let Some(line) = file.lines(name).first() else {
        return String::new();
    };
    let field = |i: usize| {
        let text = line
            .fields
            .get(i)
            .map_or(String::new(), |f| file.expand(f, dirs));
        strip_quotes(&text).to_string()
    };
    let root = match field(0).to_ascii_uppercase().as_str() {
        "HKLM" => Some(registry::HKEY_LOCAL_MACHINE),
        "HKCU" => Some(registry::HKEY_CURRENT_USER),
        _ => None,
    };
    root.and_then(|root| registry::string_value(cpu, root, &field(1), &field(2)))
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| field(4))
}

/// `text` without the single quotes around it, if it has them.
fn strip_quotes(text: &str) -> &str {
    text.strip_prefix('\'')
        .and_then(|t| t.strip_suffix('\''))
        .unwrap_or(text)
}

/// A step of the plan: its kind, and where its text is.
struct Planned {
    kind: u8,
    text: u32,
    /// Where the step after it starts, as an offset in the scratch space.
    next: u32,
}

/// The step of the plan at `offset` in the task's scratch space.
fn planned(cpu: &mut Cpu, t: &Task, offset: u32) -> Planned {
    let at = t.scratch + offset;
    let kind = cpu.bus.guest_read_8(at);
    if kind == kind::END {
        return Planned {
            kind,
            text: at,
            next: offset,
        };
    }
    let len = cpu.bus.guest_read_asciiz(at + 1, MAX_LINE).len() as u32;
    Planned {
        kind,
        text: at + 1,
        next: offset + len + 2,
    }
}

/// The text of a step of the plan.
fn text_of(cpu: &mut Cpu, step: &Planned) -> String {
    let bytes = cpu.bus.guest_read_asciiz(step.text, MAX_LINE);
    crate::dosstr::from_bytes(&bytes)
}

/// The steps of an install (`begin`).
pub fn step(cpu: &mut Cpu, t: &mut Task, value: u32) -> Next {
    match t.step {
        step::INIT => {
            init(cpu, t);
            next(cpu, t)
        }
        step::NEXT => next(cpu, t),
        step::STARTED => started(cpu, t, value),
        step::WAITED => match value {
            WAIT_OBJECT_0 => {
                let process = cpu.bus.guest_read_32(t.scratch + S_HANDLE);
                kernel32::files::close(cpu, process);
                advance(cpu, t);
                next(cpu, t)
            }
            WAIT_MESSAGE => peek(cpu, t),
            _ => {
                let process = cpu.bus.guest_read_32(t.scratch + S_HANDLE);
                kernel32::files::close(cpu, process);
                cpu.bus
                    .log_string("[W32] ADVPACK: the wait for a command failed");
                advance(cpu, t);
                next(cpu, t)
            }
        },
        step::PEEKED if value != 0 => {
            let dispatch = super::user32::address_of(cpu, "DispatchMessageA");
            Next::call(dispatch, &[t.scratch + S_MSG], step::DISPATCHED)
        }
        step::PEEKED => wait(cpu, t),
        step::DISPATCHED => peek(cpu, t),
        step::OLE_LOADED => {
            t.set(V_OLE, value);
            t.set(V_OLE_STATE, ole::LOADED);
            if value == 0 {
                cpu.bus.log_string("[W32] ADVPACK: OLE32.DLL doesn't load");
                return load(cpu, t);
            }
            find(cpu, t, value, N_OLE_INITIALIZE, step::OLE_FOUND)
        }
        step::OLE_FOUND if value != 0 => Next::call(value, &[0], step::OLE_INITIALIZED),
        step::OLE_FOUND => load(cpu, t),
        step::OLE_INITIALIZED => {
            if (value as i32) >= 0 {
                t.set(V_OLE_STATE, ole::INITIALIZED);
            }
            load(cpu, t)
        }
        step::LOADED => loaded(cpu, t, value),
        step::FOUND => found(cpu, t, value),
        step::REGISTERED => {
            let current = planned(cpu, t, t.var(V_CURSOR));
            let dll = text_of(cpu, &current);
            // Wine's ADVPACK goes on whatever the function returned.
            cpu.bus.log_string(&format!(
                "[W32] ADVPACK: {} of {dll} returned {value:#x}",
                registration_name(current.kind)
            ));
            free(cpu, t)
        }
        step::FREED => {
            t.set(V_MODULE, 0);
            if t.var(V_FAILED) != 0 {
                return finish(cpu, t);
            }
            advance(cpu, t);
            next(cpu, t)
        }
        step::UNINIT_FOUND if value != 0 => Next::call(value, &[], step::UNINITIALIZED),
        step::USER_LOADED => {
            t.set(V_USER, value);
            let current = planned(cpu, t, t.var(V_CURSOR));
            run(cpu, t, &current)
        }
        step::UNINIT_FOUND | step::UNINITIALIZED | step::OLE_FREED => ole_released(cpu, t),
        step::USER_FREED => finish(cpu, t),
        _ => Next::Done(ADV_FAILURE),
    }
}

/// The first step: the scratch space gets the structures, the names and
/// the plan, which leaves the variables.
fn init(cpu: &mut Cpu, t: &mut Task) {
    let len = t.var(V_PLAN) as usize;
    let plan: Vec<u8> = t.vars[V_PLAN + 1..]
        .iter()
        .flat_map(|w| w.to_le_bytes())
        .take(len)
        .collect();
    t.vars.truncate(V_PLAN + 1);
    let s = t.scratch;
    cpu.bus
        .guest_write_32(s + S_STARTUP_INFO, STARTUP_INFO_SIZE);
    for (i, name) in NAMES.iter().enumerate() {
        let mut bytes = name.as_bytes().to_vec();
        bytes.push(0);
        cpu.bus.guest_write_bytes(s + name_offset(i), &bytes);
    }
    cpu.bus.guest_write_bytes(s + plan_offset(), &plan);
    t.set(V_CURSOR, plan_offset());
}

/// Move to the step after the current one.
fn advance(cpu: &mut Cpu, t: &mut Task) {
    let current = planned(cpu, t, t.var(V_CURSOR));
    t.set(V_CURSOR, current.next);
}

/// Take the step of the plan the cursor is at, and those after it that
/// don't call into the program.
fn next(cpu: &mut Cpu, t: &mut Task) -> Next {
    loop {
        let current = planned(cpu, t, t.var(V_CURSOR));
        match current.kind {
            kind::END => return finish(cpu, t),
            kind::LIST if t.var(V_FAILED) != 0 => return finish(cpu, t),
            kind::DIR | kind::FILE | kind::SECTION | kind::TEMP | kind::LDID | kind::LIST => {
                advance(cpu, t);
                continue;
            }
            _ => {}
        }
        if t.var(V_FAILED) != 0 && t.var(V_GROUP) != current.kind as u32 {
            return finish(cpu, t);
        }
        if !matches!(current.kind, kind::REGISTER | kind::UNREGISTER)
            && let Some(release) = release_ole(cpu, t)
        {
            return release;
        }
        t.set(V_GROUP, current.kind as u32);
        match current.kind {
            kind::PRE | kind::POST if t.var(V_USER_STATE) == 0 => {
                t.set(V_USER_STATE, 1);
                let load = kernel32::address_of(cpu, "LoadLibraryExA");
                let name = t.scratch + name_offset(N_USER32);
                return Next::call(load, &[name, 0, 0], step::USER_LOADED);
            }
            kind::PRE | kind::POST => return run(cpu, t, &current),
            kind::REGISTER | kind::UNREGISTER => {
                if t.var(V_OLE_STATE) == ole::NONE {
                    let load = kernel32::address_of(cpu, "LoadLibraryExA");
                    let name = t.scratch + name_offset(N_OLE32);
                    return Next::call(load, &[name, 0, 0], step::OLE_LOADED);
                }
                return load(cpu, t);
            }
            kind::INSTALL => {
                if !install(cpu, t) {
                    t.set(V_FAILED, 1);
                }
            }
            kind::DEL_DIR => {
                let folder = text_of(cpu, &current);
                let done = kernel32::files::remove_directory(cpu, &folder);
                cpu.bus.log_string(&match done {
                    Ok(()) => format!("[W32] ADVPACK: removed {folder}"),
                    Err(e) => format!("[W32] ADVPACK: {folder} stays (error {e})"),
                });
            }
            other => {
                cpu.bus
                    .log_string(&format!("[W32] ADVPACK: an unknown step {other}"));
                return finish(cpu, t);
            }
        }
        advance(cpu, t);
    }
}

/// Start the command of the current step, from the INF's folder.
fn run(cpu: &mut Cpu, t: &mut Task, current: &Planned) -> Next {
    let command = text_of(cpu, current);
    cpu.bus
        .log_string(&format!("[W32] ADVPACK: runs {command}"));
    let s = t.scratch;
    cpu.bus.guest_fill(s + S_PROCESS_INFO, 16, 0);
    let dir = planned(cpu, t, plan_offset()).text;
    let create = kernel32::address_of(cpu, "CreateProcessA");
    let (startup, info) = (s + S_STARTUP_INFO, s + S_PROCESS_INFO);
    let args = [0, current.text, 0, 0, 0, 0, 0, dir, startup, info];
    Next::call(create, &args, step::STARTED)
}

/// CreateProcessA returned `value`: wait for the process, or go on.
fn started(cpu: &mut Cpu, t: &mut Task, value: u32) -> Next {
    let s = t.scratch;
    if value == 0 {
        let current = planned(cpu, t, t.var(V_CURSOR));
        let command = text_of(cpu, &current);
        let error = crate::win32::last_error(cpu);
        cpu.bus.log_string(&format!(
            "[W32] ADVPACK: {command} doesn't start (error {error})"
        ));
        t.set(V_FAILED, 1);
        advance(cpu, t);
        return next(cpu, t);
    }
    let process = cpu.bus.guest_read_32(s + S_PROCESS_INFO);
    let thread = cpu.bus.guest_read_32(s + S_PROCESS_INFO + 4);
    kernel32::files::close(cpu, thread);
    cpu.bus.guest_write_32(s + S_HANDLE, process);
    wait(cpu, t)
}

/// Wait for the command's process to end, or for a message. Without
/// USER32 there are no messages: WaitForSingleObject waits.
fn wait(cpu: &mut Cpu, t: &mut Task) -> Next {
    if t.var(V_USER) == 0 {
        let wait = kernel32::address_of(cpu, "WaitForSingleObject");
        let process = cpu.bus.guest_read_32(t.scratch + S_HANDLE);
        return Next::call(wait, &[process, INFINITE], step::WAITED);
    }
    let wait = super::user32::address_of(cpu, "MsgWaitForMultipleObjects");
    let args = [1, t.scratch + S_HANDLE, 0, INFINITE, QS_ALLINPUT];
    Next::call(wait, &args, step::WAITED)
}

/// Take the next message, if one is there.
fn peek(cpu: &mut Cpu, t: &mut Task) -> Next {
    let peek = super::user32::address_of(cpu, "PeekMessageA");
    let args = [t.scratch + S_MSG, 0, 0, 0, PM_REMOVE];
    Next::call(peek, &args, step::PEEKED)
}

/// Look for the function whose name is `NAMES[name]` in `module`.
fn find(cpu: &mut Cpu, t: &Task, module: u32, name: usize, then: u16) -> Next {
    let find = kernel32::address_of(cpu, "GetProcAddress");
    Next::call(find, &[module, t.scratch + name_offset(name)], then)
}

/// The name of the function that registers (`kind::REGISTER`) or
/// unregisters a DLL.
fn registration_name(kind: u8) -> &'static str {
    match kind {
        kind::UNREGISTER => NAMES[N_UNREGISTER],
        _ => NAMES[N_REGISTER],
    }
}

/// Load the DLL of the current step.
fn load(cpu: &mut Cpu, t: &mut Task) -> Next {
    let current = planned(cpu, t, t.var(V_CURSOR));
    let load = kernel32::address_of(cpu, "LoadLibraryExA");
    let args = [current.text, 0, LOAD_WITH_ALTERED_SEARCH_PATH];
    Next::call(load, &args, step::LOADED)
}

/// LoadLibraryExA returned `value` for the current step's DLL.
fn loaded(cpu: &mut Cpu, t: &mut Task, value: u32) -> Next {
    let current = planned(cpu, t, t.var(V_CURSOR));
    if value == 0 {
        let dll = text_of(cpu, &current);
        let error = crate::win32::last_error(cpu);
        cpu.bus.log_string(&format!(
            "[W32] ADVPACK: {dll} doesn't load (error {error})"
        ));
        t.set(V_FAILED, 1);
        return finish(cpu, t);
    }
    t.set(V_MODULE, value);
    let name = match current.kind {
        kind::UNREGISTER => N_UNREGISTER,
        _ => N_REGISTER,
    };
    find(cpu, t, value, name, step::FOUND)
}

/// GetProcAddress returned `value` for the registration function.
fn found(cpu: &mut Cpu, t: &mut Task, value: u32) -> Next {
    if value == 0 {
        let current = planned(cpu, t, t.var(V_CURSOR));
        let dll = text_of(cpu, &current);
        cpu.bus.log_string(&format!(
            "[W32] ADVPACK: {dll} has no {}",
            registration_name(current.kind)
        ));
        t.set(V_FAILED, 1);
        return free(cpu, t);
    }
    // DllRegisterServer takes no arguments; the call puts the stack
    // pointer back after it whatever its convention.
    Next::call(value, &[], step::REGISTERED)
}

/// Free the DLL being registered.
fn free(cpu: &mut Cpu, t: &mut Task) -> Next {
    let free = kernel32::address_of(cpu, "FreeLibrary");
    Next::call(free, &[t.var(V_MODULE)], step::FREED)
}

/// Let OLE32 go once the registrations are done, as Wine's ADVPACK
/// calls OleUninitialize right after RegisterOCXs, before
/// PerUserInstall and RunPostSetupCommands: OleUninitialize if
/// OleInitialize succeeded, then FreeLibrary. The call to make, or None
/// once OLE32 is gone; the steps of those calls go on in `ole_released`.
fn release_ole(cpu: &mut Cpu, t: &mut Task) -> Option<Next> {
    let ole = t.var(V_OLE);
    if t.var(V_OLE_STATE) == ole::INITIALIZED {
        t.set(V_OLE_STATE, ole::UNINITIALIZED);
        return Some(find(cpu, t, ole, N_OLE_UNINITIALIZE, step::UNINIT_FOUND));
    }
    if ole != 0 {
        t.set(V_OLE, 0);
        let free = kernel32::address_of(cpu, "FreeLibrary");
        return Some(Next::call(free, &[ole], step::OLE_FREED));
    }
    t.set(V_OLE_STATE, ole::NONE);
    None
}

/// A call of `release_ole` returned: the install goes on, or ends if it
/// failed.
fn ole_released(cpu: &mut Cpu, t: &mut Task) -> Next {
    if t.var(V_FAILED) != 0 {
        return finish(cpu, t);
    }
    next(cpu, t)
}

/// The install is done, or stopped: OLE32 is let go if the
/// registrations had it, then USER32 if the task loaded it, and the
/// function returns.
fn finish(cpu: &mut Cpu, t: &mut Task) -> Next {
    if let Some(release) = release_ole(cpu, t) {
        return release;
    }
    let user = t.var(V_USER);
    if user != 0 {
        t.set(V_USER, 0);
        let free = kernel32::address_of(cpu, "FreeLibrary");
        return Next::call(free, &[user], step::USER_FREED);
    }
    let failed = t.var(V_FAILED) != 0;
    cpu.bus.log_string(if failed {
        "[W32] ADVPACK: the install failed"
    } else {
        "[W32] ADVPACK: the install is done"
    });
    if let Some(temp) = temp_file(cpu, t) {
        let _ = kernel32::files::delete_file(cpu, &temp);
        return Next::Done(hresult(!failed));
    }
    Next::Done(if failed { ADV_FAILURE } else { ADV_SUCCESS })
}

/// The INF file RegInstall wrote for the install, if it is RegInstall's.
fn temp_file(cpu: &mut Cpu, t: &Task) -> Option<String> {
    let mut offset = plan_offset();
    loop {
        let planned = planned(cpu, t, offset);
        match planned.kind {
            kind::TEMP => return Some(text_of(cpu, &planned)),
            kind::DIR | kind::FILE | kind::SECTION => offset = planned.next,
            _ => return None,
        }
    }
}

/// The install's files, registry, INI files and PerUserInstall, from
/// the plan's INF, folder and LDIDs. False, written to the log, when the
/// INF isn't there any more or a file couldn't be copied, which leaves
/// out the registry and the INI files, as Wine's ADVPACK does.
fn install(cpu: &mut Cpu, t: &Task) -> bool {
    let (mut dir, mut path, mut section) = (String::new(), String::new(), String::new());
    let mut ldids = Vec::new();
    let mut offset = plan_offset();
    loop {
        let planned = planned(cpu, t, offset);
        match planned.kind {
            kind::DIR => dir = text_of(cpu, &planned),
            kind::FILE => path = text_of(cpu, &planned),
            kind::SECTION => section = text_of(cpu, &planned),
            kind::TEMP => {}
            kind::LDID => {
                let text = text_of(cpu, &planned);
                if let Some((id, folder)) = text.split_once('=')
                    && let Ok(id) = id.parse::<u16>()
                {
                    ldids.push((id, folder.to_string()));
                }
            }
            _ => break,
        }
        offset = planned.next;
    }
    let Ok((text, _, _)) = kernel32::read_path(cpu, &path) else {
        cpu.bus
            .log_string(&format!("[W32] ADVPACK: {path} isn't there"));
        return false;
    };
    let file = Inf::parse(&text);
    let dirs = dirs_of(&dir, &ldids);
    let install = Install {
        inf: &file,
        dirs: &dirs,
        hkr: None,
    };
    let mut files = Vec::new();
    if install
        .run(cpu, &section, inf::DO_FILES, &mut files)
        .is_err()
        || inf::commit(cpu, &files).is_err()
    {
        cpu.bus
            .log_string(&format!("[W32] ADVPACK: the files of [{section}] failed"));
        return false;
    }
    let mut none = Vec::new();
    if install
        .run(cpu, &section, inf::DO_REG | inf::DO_INI, &mut none)
        .is_err()
    {
        return false;
    }
    for list in names(&file, &section, "PerUserInstall", &dirs) {
        per_user(cpu, &file, &list, &dirs);
    }
    true
}

/// The per-user stub of the PerUserInstall section `list`: its values
/// under Active Setup's key of its GUID, as SetPerUserSecValues writes
/// them. A section without a GUID writes nothing.
fn per_user(cpu: &mut Cpu, file: &Inf, list: &str, dirs: &dyn Fn(u16) -> Option<String>) {
    let value = |key: &str| {
        file.line(list, key)
            .map(|l| {
                let fields: Vec<String> = l.fields.iter().map(|f| file.expand(f, dirs)).collect();
                fields.join(",")
            })
            .unwrap_or_default()
    };
    let guid = value("GUID");
    if guid.is_empty() {
        return;
    }
    let installed = inf::number(&value("IsInstalled"));
    let path = format!("Software\\Microsoft\\Active Setup\\Installed Components\\{guid}");
    let reg = registry::get(cpu);
    let registry::Open::Key(root) = reg.open(registry::HKEY_LOCAL_MACHINE, 0) else {
        return;
    };
    let (key, _) = reg.create(root, &path);
    let text = |s: &str| {
        let mut data = crate::dosstr::to_bytes(s);
        data.push(0);
        data
    };
    for (name, from) in [
        ("StubPath", "StubPath"),
        ("Version", "Version"),
        ("Locale", "Locale"),
        ("ComponentID", "ComponentID"),
        ("", "DisplayName"),
    ] {
        let v = value(from);
        if !v.is_empty() {
            registry::get(cpu).set_value(key, name, registry::REG_SZ, text(&v));
        }
    }
    let data = installed.to_le_bytes().to_vec();
    registry::get(cpu).set_value(key, "IsInstalled", registry::REG_DWORD, data);
    cpu.bus
        .log_string(&format!("[W32] ADVPACK: the per-user stub {guid}"));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parameters_split_at_commas_outside_quotes() {
        let some = |s: &str| Some(s.to_string());
        assert_eq!(
            parameters(r"C:\X\a.inf,DefaultInstall,3,N"),
            [
                some(r"C:\X\a.inf"),
                some("DefaultInstall"),
                some("3"),
                some("N")
            ]
        );
        assert_eq!(
            parameters(r#""C:\A, B\a.inf",Sec,,44"#),
            [some(r"C:\A, B\a.inf"), some("Sec"), None, some("44")]
        );
        assert_eq!(parameters("a.inf"), [some("a.inf")]);
        // Windows 98's ADVPACK takes the quotes out wherever they are,
        // reads two in a quoted part as one, and trims each parameter.
        assert_eq!(
            parameters(r#" C:\"A, B"\x , "say ""hi""",,"#),
            [some(r"C:\A, B\x"), some(r#"say "hi""#), None, None]
        );
        assert_eq!(parameters(""), [None]);
    }

    #[test]
    fn flags_are_read_as_atoi_reads_them() {
        assert_eq!(atoi("4"), 4);
        assert_eq!(atoi(" \t12x"), 12);
        assert_eq!(atoi("0x4"), 0);
        assert_eq!(atoi("-1"), u32::MAX);
        assert_eq!(atoi(""), 0);
    }

    #[test]
    fn full_paths_are_a_drive_or_a_share() {
        assert!(is_full_path(r"C:\x.inf"));
        assert!(is_full_path(r"\\server\x.inf"));
        assert!(!is_full_path("x.inf"));
        assert!(!is_full_path(""));
    }

    #[test]
    fn custom_destination_lines_give_ldids_a_section_and_flags() {
        let file = Inf::parse(b"[D]\r\n49000,49001,49002=ProgramFilesDir,5\r\n49300=SourceDir\r\n");
        let lines = file.lines("D");
        assert_eq!(
            destination_line(&lines[0]),
            Some((vec![49000, 49001, 49002], "ProgramFilesDir".to_string(), 5))
        );
        assert_eq!(
            destination_line(&lines[1]),
            Some((vec![49300], "SourceDir".to_string(), 0))
        );
    }

    #[test]
    fn lists_of_commands_keep_their_commas_and_quotes() {
        let file = Inf::parse(
            b"[C]\r\n\"\"\"%11%\\log agent.exe\"\"\" /RegServer\r\n%11%\\u.exe +,Go,q.dll,3\r\n",
        );
        let dirs = |ldid| inf::standard_dir(ldid);
        let texts: Vec<String> = file
            .lines("C")
            .iter()
            .map(|l| line_text(&file, l, &dirs))
            .collect();
        assert_eq!(
            texts,
            [
                "\"C:\\WINDOWS\\SYSTEM\\log agent.exe\" /RegServer",
                "C:\\WINDOWS\\SYSTEM\\u.exe +,Go,q.dll,3"
            ]
        );
    }

    #[test]
    fn plans_are_steps_of_a_kind_and_a_text() {
        let plan = encode(&[
            (kind::DIR, "C:\\T".to_string()),
            (kind::INSTALL, String::new()),
        ]);
        assert_eq!(plan, b"WC:\\T\0I\0\0");
    }
}
