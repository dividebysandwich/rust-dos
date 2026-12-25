//! SETUPAPI.DLL: the INF functions and file queues of Windows 98's
//! setup API (5.0.1671.1 on Windows 98 SE), which the ADVPACK.DLL of
//! Internet Explorer 5's time installs INF files with when their
//! [Version] says `RequiredEngine=Setupapi`. DirectX Media 6.0's
//! DXM6PTCH.EXE brings such an ADVPACK, which looks for SETUPAPI.DLL in
//! the system folder and gives up the install without it.
//!
//! What a program can do with it, as fixtures/probe-setupapi shows on
//! Windows 98 SE where it says so (the parts it doesn't cover are
//! #4579's):
//!
//! - Open an INF file (SetupOpenInfFileA) and append others to it
//!   (SetupOpenAppendInfFileA). A name without a folder is looked for in
//!   Windows' INF folder, then the system folder, as the Platform SDK's
//!   SetupOpenInfFile page says; the probe shows only that it isn't
//!   found elsewhere. A section is the lines of that name in each file,
//!   in the order they were opened.
//! - Find lines (SetupFindFirstLineA, SetupFindNextLine,
//!   SetupFindNextMatchLineA, SetupGetLineByIndexA) and read them
//!   (SetupGetFieldCount, SetupGetStringFieldA, SetupGetLineTextA). An
//!   INFCONTEXT holds the handle twice, the file and section as
//!   `file << 16 | section` and the line's place in that file's
//!   section. Field 0 is a line's key; a line without one has none, and
//!   reading it fails with no error code, as reading past the last field
//!   does. The text of a field has `%name%` strings and `%number%`
//!   folders put in (inf.rs), the folders a program set with
//!   SetupSetDirectoryIdA (from 0x8000 up) among them, and `%1%` is the
//!   INF's folder.
//! - Queue copies (SetupOpenFileQueue, SetupQueueCopyA) and carry them
//!   out (SetupCommitFileQueueA), telling the program's callback about
//!   each step, or install a section (SetupInstallFromInfSectionA): its
//!   files through a queue, then its registry and INI files. Flags past
//!   SPINST_FILES fail with ERROR_INVALID_FLAGS, and a section that
//!   isn't there installs nothing and succeeds. An install reads its
//!   sections from every file of the INF, appended ones too, and finds a
//!   file in the folder its [SourceDisksNames] line gives the disk and
//!   the subfolder its [SourceDisksFiles] line gives it.
//!
//! A commit calls the program's callback, so it is a task (task.rs). It
//! notifies, in Windows 98 SE's order: the queue's start, the copy
//! queue's start with the number of copies, for each source disk that
//! the disk is needed, at its first file, for each copy its start, an
//! error if it fails, and its end; then the copy queue's end and the
//! queue's end. An empty queue notifies nothing. The callback can skip
//! a file at its disk's notice (the disk is asked for again at its next
//! file) or at its start, give a new folder for a disk or a failed
//! copy, retry it, or cancel the commit, which then fails with
//! ERROR_CANCELLED. A source that isn't there is copied from its
//! compressed name (`FILE.TX_`) if that is, and expanded.
//!
//! SetupDefaultQueueCallbackA, the callback setups pass on to, says to
//! go on with each step. Windows' asks the user for a disk whose file
//! isn't there and about a copy that failed, in dialog boxes (the SDK's
//! "About the Default Queue Callback Routine" and SPFILENOTIFY_COPYERROR
//! pages), which the built-in Windows doesn't have: this one skips the
//! file and says so in the log. Nor does it show the progress messages
//! that SetupInitDefaultQueueCallbackEx's page says Windows' shows in
//! a progress window unless the program gives INVALID_HANDLE_VALUE.

use super::cabinet::{self, Cabinet};
use super::com::Guid;
use super::inf::{self, FileOp, Inf, Install, Line};
use super::kernel32;
use super::stubs::{Api, Conv, Dll};
use super::task::{self, Next, Task};
use crate::cpu::Cpu;

/// The W32 save-state version that first saves `Process::setupapi`.
pub(super) const SAVED: u16 = 205;

pub(super) static DLL: Dll = Dll {
    name: "SETUPAPI.DLL",
    base: 0xBF32_0000,
    apis: APIS,
    vars: &[],
    init: None,
    term: None,
    vtables: &[],
    resources: Some(crate::win32::shell32::clips::setupapi),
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
    stdcall("SetupOpenInfFileA", 264, 4, open_inf_file),
    stdcall("SetupOpenAppendInfFileA", 261, 3, open_append_inf_file),
    stdcall("SetupCloseInfFile", 59, 1, close_inf_file),
    stdcall("SetupFindFirstLineA", 204, 4, find_first_line),
    stdcall("SetupFindNextLine", 206, 2, find_next_line),
    stdcall("SetupFindNextMatchLineA", 207, 3, find_next_match_line),
    stdcall("SetupGetLineByIndexA", 221, 4, get_line_by_index),
    stdcall("SetupGetFieldCount", 212, 1, get_field_count),
    stdcall("SetupGetStringFieldA", 235, 5, get_string_field),
    stdcall("SetupGetLineTextA", 225, 7, get_line_text),
    stdcall("SetupSetDirectoryIdA", 312, 3, set_directory_id),
    stdcall("SetupOpenFileQueue", 263, 0, open_file_queue),
    stdcall("SetupCloseFileQueue", 58, 1, close_file_queue),
    stdcall("SetupQueueCopyA", 283, 9, queue_copy),
    stdcall("SetupCommitFileQueueA", 62, 4, commit_file_queue),
    stdcall(
        "SetupInitDefaultQueueCallback",
        239,
        1,
        init_default_callback,
    ),
    stdcall(
        "SetupInitDefaultQueueCallbackEx",
        240,
        5,
        init_default_callback,
    ),
    stdcall(
        "SetupTermDefaultQueueCallback",
        320,
        1,
        term_default_callback,
    ),
    stdcall("SetupDefaultQueueCallbackA", 73, 4, default_queue_callback),
    stdcall(
        "SetupInstallFromInfSectionA",
        249,
        11,
        install_from_inf_section,
    ),
    stdcall("SetupIterateCabinetA", 255, 4, iterate_cabinet),
    stdcall("SetupGetInfInformationA", 217, 5, get_inf_information),
    stdcall("SetupCopyOEMInfA", 66, 8, copy_oem_inf),
    stdcall("SetupDiGetClassDevsA", 126, 4, get_class_devs),
    stdcall("SetupDiEnumDeviceInfo", 113, 3, enum_device_info),
    stdcall(
        "SetupDiGetDeviceRegistryPropertyA",
        146,
        7,
        get_device_registry_property,
    ),
    stdcall(
        "SetupDiSetDeviceRegistryPropertyA",
        194,
        5,
        set_device_registry_property,
    ),
    stdcall(
        "SetupDiDestroyDeviceInfoList",
        110,
        1,
        destroy_device_info_list,
    ),
    stdcall(
        "SetupDiGetDeviceInstanceIdA",
        141,
        5,
        get_device_instance_id,
    ),
];

const INVALID_HANDLE_VALUE: u32 = 0xFFFF_FFFF;
const ERROR_FILE_NOT_FOUND: u32 = 2;
const ERROR_ACCESS_DENIED: u32 = 5;
const ERROR_INVALID_HANDLE: u32 = 6;
const ERROR_INVALID_DATA: u32 = 13;
const ERROR_INVALID_PARAMETER: u32 = 0x57;
const ERROR_INSUFFICIENT_BUFFER: u32 = 0x7A;
const ERROR_CANCELLED: u32 = 0x4C7;
const ERROR_INVALID_FLAGS: u32 = 0x3EC;
/// SETUPAPI's own: no line where one was looked for.
const ERROR_LINE_NOT_FOUND: u32 = 0xE000_0102;

/// The first folder id a program can give a folder (DIRID_USER).
const DIRID_USER: u32 = 0x8000;

/// SetupInstallFromInfSection's flags (SPINST_*) and what Windows 98
/// SE's SETUPAPI takes of them.
const SPINST_LOGCONFIG: u32 = 0x01;
const SPINST_INIFILES: u32 = 0x02;
const SPINST_REGISTRY: u32 = 0x04;
const SPINST_INI2REG: u32 = 0x08;
const SPINST_FILES: u32 = 0x10;
const SPINST_KNOWN: u32 = 0x1F;

/// SetupQueueCopy's copy styles (SP_COPY_*) that inf.rs's copy carries
/// out: replace only a file that is there, keep a newer file, keep any
/// file that is there.
const SP_COPY_REPLACEONLY: u32 = 0x02;
const SP_COPY_NEWER: u32 = 0x04;
const SP_COPY_NOOVERWRITE: u32 = 0x08;
const SP_COPY_FORCE_NOOVERWRITE: u32 = 0x1000;
const SP_COPY_FORCE_NEWER: u32 = 0x2000;

/// The same in an INF's CopyFiles flags (COPYFLG_*), which inf.rs takes.
const COPYFLG_NOVERSIONCHECK: u16 = 0x04;
const COPYFLG_NO_OVERWRITE: u16 = 0x10;
const COPYFLG_REPLACEONLY: u16 = 0x400;

/// The notifications of a queue's callback (SPFILENOTIFY_*).
const NOTIFY_STARTQUEUE: u32 = 0x01;
const NOTIFY_ENDQUEUE: u32 = 0x02;
const NOTIFY_STARTSUBQUEUE: u32 = 0x03;
const NOTIFY_ENDSUBQUEUE: u32 = 0x04;
const NOTIFY_DELETEERROR: u32 = 0x07;
const NOTIFY_RENAMEERROR: u32 = 0x0A;
const NOTIFY_STARTCOPY: u32 = 0x0B;
const NOTIFY_ENDCOPY: u32 = 0x0C;
const NOTIFY_COPYERROR: u32 = 0x0D;
const NOTIFY_NEEDMEDIA: u32 = 0x0E;

/// What a callback answers (FILEOP_*), and the copy queue's operation.
const FILEOP_ABORT: u32 = 0;
const FILEOP_DOIT: u32 = 1;
const FILEOP_SKIP: u32 = 2;
const FILEOP_NEWPATH: u32 = 4;
const FILEOP_COPY: u32 = 0;

/// The handles: an INF's, a queue's and a default callback's context,
/// each its place in its list after its own base. Programs only pass
/// them back.
const INF_BASE: u32 = 0x5E70_0000;
const QUEUE_BASE: u32 = 0x5E71_0000;
const CONTEXT_BASE: u32 = 0x5E72_0000;

/// The longest name or line read from the program's memory.
const MAX_TEXT: usize = 1024;
/// MAX_PATH: the room of each path in the task's scratch space.
const PATH: u32 = 260;

/// What SETUPAPI has open in a process.
#[derive(Clone, Debug, Default)]
pub(super) struct State {
    infs: Vec<Option<OpenInf>>,
    queues: Vec<Option<Queue>>,
    /// The default callback's contexts: the owner window of each.
    contexts: Vec<Option<u32>>,
    /// The names of the sections that contexts point to, by their
    /// place: a context holds the place, as the program's memory has no
    /// room for the name. They are added as sections are looked up, and
    /// kept for the process.
    sections: Vec<String>,
    /// The cabinet SetupIterateCabinetA reads.
    cabinet: CabinetCache,
    /// The device information sets.
    device_sets: crate::savestate::Since<DEVICES_SAVED, Vec<Option<DeviceSet>>>,
}

crate::state_fields!(State {
    infs,
    queues,
    contexts,
    sections,
    device_sets
} skip {
    cabinet
});

/// An open INF: its files, in the order they were opened, and the
/// folders the program gave folder ids.
#[derive(Clone, Debug, Default)]
struct OpenInf {
    files: Vec<InfFile>,
    dirs: Vec<UserDir>,
}

crate::state_fields!(OpenInf { files, dirs });

/// A file of an open INF: its full path and its text, parsed when used.
#[derive(Clone, Debug, Default)]
struct InfFile {
    path: String,
    text: Vec<u8>,
}

crate::state_fields!(InfFile { path, text });

#[derive(Clone, Debug, Default)]
struct UserDir {
    id: u32,
    dir: String,
}

crate::state_fields!(UserDir { id, dir });

/// A file queue: its copies, the source disks they come from, and for
/// a queue an install made, what the install does after the copies.
#[derive(Clone, Debug, Default)]
struct Queue {
    copies: Vec<Copy>,
    disks: Vec<Disk>,
    then: Option<Then>,
}

crate::state_fields!(Queue {
    copies,
    disks,
    then
});

/// A queued copy: the file's name and folder on its source disk (`disk`
/// in the queue's list), the full path it is copied to, CopyFiles'
/// flags as inf.rs takes them, and the folder a failed copy was given
/// to try again from, if any.
#[derive(Clone, Debug, Default)]
struct Copy {
    disk: u32,
    path: String,
    file: String,
    target: String,
    flags: u16,
    retry_from: Option<String>,
}

crate::state_fields!(Copy {
    disk,
    path,
    file,
    target,
    flags,
    retry_from
});

/// A source disk: its folder (a new one if the callback gave one), its
/// description and tag file, and in a commit whether the callback said
/// it is there.
#[derive(Clone, Debug, Default)]
struct Disk {
    root: String,
    description: String,
    tag: String,
    asked: bool,
}

crate::state_fields!(Disk {
    root,
    description,
    tag,
    asked
});

/// The parts of an install after its files: the INF, the section and
/// the SPINST flags.
#[derive(Clone, Debug, Default)]
struct Then {
    inf: u32,
    section: String,
    flags: u32,
    source: Option<String>,
}

crate::state_fields!(Then {
    inf,
    section,
    flags,
    source
});

fn state(cpu: &mut Cpu) -> &mut State {
    &mut super::process(cpu).setupapi.0
}

fn read_text(cpu: &mut Cpu, at: u32) -> Option<String> {
    if at == 0 {
        return None;
    }
    let bytes = cpu.bus.guest_read_asciiz(at, MAX_TEXT);
    Some(crate::dosstr::from_bytes(&bytes))
}

/// The text the pointer at `at` points to, or "".
fn text_at(cpu: &mut Cpu, at: u32) -> String {
    let text = cpu.bus.guest_read_32(at);
    read_text(cpu, text).unwrap_or_default()
}

fn fail(cpu: &mut Cpu, error: u32) -> Option<u32> {
    super::set_last_error(cpu, error);
    Some(0)
}

fn succeed(cpu: &mut Cpu, value: u32) -> Option<u32> {
    super::set_last_error(cpu, 0);
    Some(value)
}

/// `name` in the folder `dir`.
fn join(dir: &str, name: &str) -> String {
    if dir.is_empty() {
        return name.to_string();
    }
    if name.is_empty() {
        // The folder's own path, without a '\' at its end unless it is a
        // drive's root.
        let trimmed = dir.trim_end_matches('\\');
        return if trimmed.ends_with(':') {
            format!("{trimmed}\\")
        } else {
            trimmed.to_string()
        };
    }
    format!("{}\\{}", dir.trim_end_matches('\\'), name)
}

fn folder_of(path: &str) -> &str {
    path.rsplit_once('\\').map_or("", |(dir, _)| dir)
}

/// The text `text` written to the program's `buffer` of `size` bytes,
/// with its size, the zero included, at `required`: TRUE, or FALSE with
/// ERROR_INSUFFICIENT_BUFFER and the buffer as it was when it is too
/// small. A buffer of NULL asks for the size alone.
fn give_text(cpu: &mut Cpu, text: &str, buffer: u32, size: u32, required: u32) -> Option<u32> {
    let mut bytes = crate::dosstr::to_bytes(text);
    bytes.push(0);
    if required != 0 {
        cpu.bus.guest_write_32(required, bytes.len() as u32);
    }
    if buffer == 0 {
        return succeed(cpu, 1);
    }
    if (size as usize) < bytes.len() {
        return fail(cpu, ERROR_INSUFFICIENT_BUFFER);
    }
    cpu.bus.guest_write_bytes(buffer, &bytes);
    succeed(cpu, 1)
}

// INF files.

/// The full path SETUPAPI opens for the INF `name`: one without a
/// folder from Windows' INF folder, else the system folder.
fn inf_path(cpu: &mut Cpu, name: &str) -> String {
    if name.contains('\\') || name.contains(':') {
        return kernel32::files::full_path(cpu, name);
    }
    let in_inf = join(&format!("{}\\INF", super::loader::WINDOWS_DIR), name);
    if kernel32::files::is_file(cpu, &in_inf) {
        return in_inf;
    }
    join(super::loader::SYSTEM_DIR, name)
}

/// The INF file `name`, read, or the error.
fn read_inf(cpu: &mut Cpu, name: &str) -> Result<InfFile, u32> {
    let path = inf_path(cpu, name);
    match kernel32::read_path(cpu, &path) {
        Ok((text, _, _)) => Ok(InfFile { path, text }),
        Err(_) => Err(ERROR_FILE_NOT_FOUND),
    }
}

/// The INF `name` opened as SetupOpenInfFileA opens it, and the registry
/// lines of its install section `section`, if any (AddReg and DelReg),
/// written with HKR standing for the key `hkr` gives. STREAMCI's
/// StreamingDeviceSetup installs a codec's section so (streamci.rs);
/// the probe shows its HKR AddReg lines written, and what it does with
/// the section's other lines wasn't probed (#4892). `hkr` is called
/// once the INF is read, and makes the key. Nothing is written for a
/// section the INF hasn't. False, with `hkr` not called, when the INF
/// can't be read.
pub(super) fn install_to_key(
    cpu: &mut Cpu,
    name: &str,
    section: Option<&str>,
    hkr: impl FnOnce(&mut Cpu) -> u32,
) -> bool {
    let Ok(file) = read_inf(cpu, name) else {
        return false;
    };
    let key = hkr(cpu);
    let Some(section) = section else {
        return true;
    };
    let parsed = Inf::parse(&file.text);
    let folder = folder_of(&file.path).to_string();
    let dirs = |id: u16| {
        if id == inf::LDID_SRCPATH {
            Some(folder.clone())
        } else {
            inf::standard_dir(id)
        }
    };
    let install = Install {
        inf: &parsed,
        dirs: &dirs,
        hkr: Some(Some(key).into()),
    };
    let _ = install.run(cpu, section, inf::DO_REG, &mut Vec::new());
    true
}

/// SetupOpenInfFileA(name, class, style, error line): a handle to the
/// INF, or INVALID_HANDLE_VALUE with the error. Windows 98 SE leaves the
/// error line as it was, the file found or not.
fn open_inf_file(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(name) = read_text(cpu, args[0]) else {
        super::set_last_error(cpu, ERROR_INVALID_PARAMETER);
        return Some(INVALID_HANDLE_VALUE);
    };
    let file = match read_inf(cpu, &name) {
        Ok(file) => file,
        Err(e) => {
            cpu.bus
                .log_string(&format!("[W32] SETUPAPI: the INF {name} isn't there"));
            super::set_last_error(cpu, e);
            return Some(INVALID_HANDLE_VALUE);
        }
    };
    let open = OpenInf {
        files: vec![file],
        dirs: Vec::new(),
    };
    let infs = &mut state(cpu).infs;
    let slot = match infs.iter().position(Option::is_none) {
        Some(i) => {
            infs[i] = Some(open);
            i
        }
        None => {
            infs.push(Some(open));
            infs.len() - 1
        }
    };
    succeed(cpu, INF_BASE + slot as u32)
}

fn open_inf(cpu: &mut Cpu, handle: u32) -> Option<&mut OpenInf> {
    let i = handle.wrapping_sub(INF_BASE) as usize;
    state(cpu).infs.get_mut(i)?.as_mut()
}

/// SetupOpenAppendInfFileA(name, inf, error line): the file appended to
/// the INF. With no name, the files the first file's LayoutFile names;
/// with none there it fails with ERROR_INVALID_DATA.
fn open_append_inf_file(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let handle = args[1];
    let Some(first) = open_inf(cpu, handle).map(|inf| inf.files[0].clone()) else {
        return fail(cpu, ERROR_INVALID_HANDLE);
    };
    let names = match read_text(cpu, args[0]) {
        Some(name) => vec![name],
        None => {
            let parsed = Inf::parse(&first.text);
            let layouts: Vec<String> = parsed
                .line("Version", "LayoutFile")
                .map(|l| l.fields.clone())
                .unwrap_or_default();
            if layouts.is_empty() {
                return fail(cpu, ERROR_INVALID_DATA);
            }
            layouts
        }
    };
    let mut files = Vec::new();
    for name in names {
        match read_inf(cpu, &name) {
            Ok(file) => files.push(file),
            Err(e) => return fail(cpu, e),
        }
    }
    if let Some(inf) = open_inf(cpu, handle) {
        inf.files.extend(files);
    }
    succeed(cpu, 1)
}

/// SetupCloseInfFile(inf).
fn close_inf_file(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let i = args[0].wrapping_sub(INF_BASE) as usize;
    if let Some(slot) = state(cpu).infs.get_mut(i) {
        *slot = None;
    }
    Some(0)
}

/// The parsed files of an INF, with the folder of each, and the
/// folders the program gave ids.
struct Parsed {
    files: Vec<(Inf, String)>,
    /// All the files as one, for installs: a section is its lines in
    /// each file, and a line by key the first file's.
    all: Inf,
    dirs: Vec<UserDir>,
}

impl Parsed {
    fn of(inf: &OpenInf) -> Parsed {
        Parsed {
            files: inf
                .files
                .iter()
                .map(|f| (Inf::parse(&f.text), folder_of(&f.path).to_string()))
                .collect(),
            // Each file ends at its own Ctrl+Z, as Inf::parse reads one;
            // what Windows does with one wasn't probed (#4579).
            all: Inf::parse(&inf.files.iter().fold(Vec::new(), |mut all, f| {
                let text = f.text.split(|&c| c == 0x1A).next().unwrap_or(&[]);
                all.extend_from_slice(text);
                all.extend_from_slice(b"\r\n");
                all
            })),
            dirs: inf.dirs.clone(),
        }
    }

    /// The folder of the id `id` for the file `file`: the program's,
    /// the INF's own folder for 1, or Windows' standard ones.
    fn dir(&self, file: usize, id: u16) -> Option<String> {
        if let Some(d) = self.dirs.iter().find(|d| d.id == id as u32) {
            return Some(d.dir.clone());
        }
        if id == inf::LDID_SRCPATH {
            return Some(self.files[file].1.clone());
        }
        inf::standard_dir(id)
    }

    fn lines(&self, file: usize, section: &str) -> &[Line] {
        self.files[file].0.lines(section)
    }

    /// The line at `line` of the section `section` in the file `file`.
    fn line(&self, file: usize, section: &str, line: usize) -> Option<&Line> {
        self.files.get(file)?.0.lines(section).get(line)
    }

    /// `text` with its strings and folders put in, for the file `file`.
    fn expand(&self, file: usize, text: &str) -> String {
        self.files[file].0.expand(text, &|id| self.dir(file, id))
    }
}

/// An INFCONTEXT in the program's memory: the INF, the file, the
/// section (by its name's place in `names`) and the line.
#[derive(Clone, Copy)]
struct Context {
    inf: u32,
    file: usize,
    section: usize,
    line: usize,
}

/// The place of the section `name` in `State::sections`.
fn section_place(cpu: &mut Cpu, name: &str) -> usize {
    let names = &mut state(cpu).sections;
    match names.iter().position(|n| n.eq_ignore_ascii_case(name)) {
        Some(i) => i,
        None => {
            names.push(name.to_string());
            names.len() - 1
        }
    }
}

fn section_name(cpu: &mut Cpu, place: usize) -> String {
    let names = &state(cpu).sections;
    names.get(place).cloned().unwrap_or_default()
}

fn write_context(cpu: &mut Cpu, at: u32, c: Context) {
    cpu.bus.guest_write_32(at, c.inf);
    cpu.bus.guest_write_32(at + 4, c.inf);
    cpu.bus
        .guest_write_32(at + 8, (c.file as u32) << 16 | c.section as u32);
    cpu.bus.guest_write_32(at + 12, c.line as u32);
}

fn read_context(cpu: &mut Cpu, at: u32) -> Option<Context> {
    if at == 0 {
        return None;
    }
    let inf = cpu.bus.guest_read_32(at);
    let section = cpu.bus.guest_read_32(at + 8);
    Some(Context {
        inf,
        file: (section >> 16) as usize,
        section: section as u16 as usize,
        line: cpu.bus.guest_read_32(at + 12) as usize,
    })
}

/// The first line from the line `line` of the file `file` on, in that
/// file's section `name` or a later file's, whose key is `key` if one
/// is given.
fn seek(
    parsed: &Parsed,
    name: &str,
    mut file: usize,
    mut line: usize,
    key: Option<&str>,
) -> Option<(usize, usize)> {
    while file < parsed.files.len() {
        let lines = parsed.lines(file, name);
        while line < lines.len() {
            let found = match key {
                None => true,
                Some(key) => lines[line]
                    .key
                    .as_deref()
                    .is_some_and(|k| k.eq_ignore_ascii_case(key)),
            };
            if found {
                return Some((file, line));
            }
            line += 1;
        }
        file += 1;
        line = 0;
    }
    None
}

fn parsed(cpu: &mut Cpu, handle: u32) -> Option<Parsed> {
    open_inf(cpu, handle).map(|inf| Parsed::of(inf))
}

/// Write the context of the line found in `section`, or fail with
/// ERROR_LINE_NOT_FOUND.
fn found(
    cpu: &mut Cpu,
    handle: u32,
    section: &str,
    at: Option<(usize, usize)>,
    context: u32,
) -> Option<u32> {
    let Some((file, line)) = at else {
        return fail(cpu, ERROR_LINE_NOT_FOUND);
    };
    let section = section_place(cpu, section);
    if context != 0 {
        let c = Context {
            inf: handle,
            file,
            section,
            line,
        };
        write_context(cpu, context, c);
    }
    succeed(cpu, 1)
}

/// SetupFindFirstLineA(inf, section, key, context): the section's first
/// line, or its first with the key. A section that isn't there, or has
/// no such line, fails alike with ERROR_LINE_NOT_FOUND.
fn find_first_line(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(parsed) = parsed(cpu, args[0]) else {
        return fail(cpu, ERROR_INVALID_HANDLE);
    };
    let Some(section) = read_text(cpu, args[1]) else {
        return fail(cpu, ERROR_INVALID_PARAMETER);
    };
    let key = read_text(cpu, args[2]);
    let at = seek(&parsed, &section, 0, 0, key.as_deref());
    found(cpu, args[0], &section, at, args[3])
}

/// The line after the context `from`'s with the key `key`, if one is
/// given, written to `to`.
fn next_line(cpu: &mut Cpu, from: u32, key: Option<String>, to: u32) -> Option<u32> {
    let Some(c) = read_context(cpu, from) else {
        return fail(cpu, ERROR_INVALID_PARAMETER);
    };
    let Some(parsed) = parsed(cpu, c.inf) else {
        return fail(cpu, ERROR_INVALID_HANDLE);
    };
    let name = section_name(cpu, c.section);
    let at = seek(&parsed, &name, c.file, c.line + 1, key.as_deref());
    found(cpu, c.inf, &name, at, to)
}

/// SetupFindNextLine(context in, context out).
fn find_next_line(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    next_line(cpu, args[0], None, args[1])
}

/// SetupFindNextMatchLineA(context in, key, context out): the next line
/// with the key, case aside; with no key, the next line.
fn find_next_match_line(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let key = read_text(cpu, args[1]);
    next_line(cpu, args[0], key, args[2])
}

/// SetupGetLineByIndexA(inf, section, index, context): the section's
/// line `index`, counted through the files in order.
fn get_line_by_index(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(parsed) = parsed(cpu, args[0]) else {
        return fail(cpu, ERROR_INVALID_HANDLE);
    };
    let Some(section) = read_text(cpu, args[1]) else {
        return fail(cpu, ERROR_INVALID_PARAMETER);
    };
    let mut index = args[2] as usize;
    let mut at = None;
    for file in 0..parsed.files.len() {
        let count = parsed.lines(file, &section).len();
        if index < count {
            at = Some((file, index));
            break;
        }
        index -= count;
    }
    found(cpu, args[0], &section, at, args[3])
}

/// The line a context points to, and its file's parse.
fn context_line(cpu: &mut Cpu, at: u32) -> Option<(Parsed, usize, Line)> {
    let c = read_context(cpu, at)?;
    let parsed = parsed(cpu, c.inf)?;
    let name = section_name(cpu, c.section);
    let line = parsed.line(c.file, &name, c.line)?.clone();
    Some((parsed, c.file, line))
}

/// SetupGetFieldCount(context): the line's fields, its key aside.
fn get_field_count(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    match context_line(cpu, args[0]) {
        Some((_, _, line)) => succeed(cpu, line.fields.len() as u32),
        None => fail(cpu, ERROR_INVALID_PARAMETER),
    }
}

/// SetupGetStringFieldA(context, index, buffer, size, required): field
/// `index` of the line, 0 its key. A key the line doesn't have, or a
/// field past its last, fails with no error code, as on Windows 98 SE.
fn get_string_field(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some((parsed, file, line)) = context_line(cpu, args[0]) else {
        return fail(cpu, ERROR_INVALID_PARAMETER);
    };
    let index = args[1] as usize;
    let text = if index == 0 {
        line.key.clone()
    } else {
        line.fields.get(index - 1).cloned()
    };
    let Some(text) = text else {
        return fail(cpu, 0);
    };
    let text = parsed.expand(file, &text);
    give_text(cpu, &text, args[2], args[3], args[4])
}

/// SetupGetLineTextA(context, inf, section, key, buffer, size,
/// required): the fields of the line, its key aside, joined by commas.
/// With no context, the first line of the section with the key.
fn get_line_text(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let found = if args[0] != 0 {
        context_line(cpu, args[0])
    } else {
        let parsed = parsed(cpu, args[1]);
        let section = read_text(cpu, args[2]);
        let key = read_text(cpu, args[3]);
        match (parsed, section) {
            (Some(parsed), Some(section)) => match seek(&parsed, &section, 0, 0, key.as_deref()) {
                Some((file, line)) => {
                    let line = parsed.line(file, &section, line).cloned();
                    line.map(|line| (parsed, file, line))
                }
                None => return fail(cpu, ERROR_LINE_NOT_FOUND),
            },
            _ => None,
        }
    };
    let Some((parsed, file, line)) = found else {
        return fail(cpu, ERROR_INVALID_PARAMETER);
    };
    let text: Vec<String> = line.fields.iter().map(|f| parsed.expand(file, f)).collect();
    give_text(cpu, &text.join(","), args[4], args[5], args[6])
}

/// SetupSetDirectoryIdA(inf, id, folder): the folder of a program's own
/// id, from DIRID_USER up; no folder takes the id's away. A smaller id
/// fails with ERROR_INVALID_PARAMETER.
fn set_directory_id(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (handle, id) = (args[0], args[1]);
    let dir = read_text(cpu, args[2]);
    if open_inf(cpu, handle).is_none() {
        return fail(cpu, ERROR_INVALID_HANDLE);
    }
    if !(DIRID_USER..=0xFFFF).contains(&id) {
        return fail(cpu, ERROR_INVALID_PARAMETER);
    }
    let inf = open_inf(cpu, handle).expect("checked above");
    inf.dirs.retain(|d| d.id != id);
    if let Some(dir) = dir {
        let dir = dir.trim_end_matches('\\').to_string();
        inf.dirs.push(UserDir { id, dir });
    }
    succeed(cpu, 1)
}

// File queues.

fn new_queue(cpu: &mut Cpu, queue: Queue) -> usize {
    let queues = &mut state(cpu).queues;
    match queues.iter().position(Option::is_none) {
        Some(i) => {
            queues[i] = Some(queue);
            i
        }
        None => {
            queues.push(Some(queue));
            queues.len() - 1
        }
    }
}

fn queue(cpu: &mut Cpu, place: usize) -> Option<&mut Queue> {
    state(cpu).queues.get_mut(place)?.as_mut()
}

fn queue_place(handle: u32) -> usize {
    handle.wrapping_sub(QUEUE_BASE) as usize
}

/// SetupOpenFileQueue(): a new, empty queue.
fn open_file_queue(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    let place = new_queue(cpu, Queue::default());
    succeed(cpu, QUEUE_BASE + place as u32)
}

/// SetupCloseFileQueue(queue).
fn close_file_queue(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    match state(cpu).queues.get_mut(queue_place(args[0])) {
        Some(slot @ Some(_)) => {
            *slot = None;
            succeed(cpu, 1)
        }
        _ => fail(cpu, ERROR_INVALID_HANDLE),
    }
}

impl Queue {
    /// Queue the copy of `file`, in `path` on the disk of `root`,
    /// `description` and `tag`, to `target`.
    fn add(&mut self, disk: Disk, path: &str, file: &str, target: String, flags: u16) {
        let place = match self.disks.iter().position(|d| {
            d.root.eq_ignore_ascii_case(&disk.root)
                && d.description == disk.description
                && d.tag.eq_ignore_ascii_case(&disk.tag)
        }) {
            Some(i) => i,
            None => {
                self.disks.push(disk);
                self.disks.len() - 1
            }
        };
        self.copies.push(Copy {
            disk: place as u32,
            path: path.to_string(),
            file: file.to_string(),
            target,
            flags,
            retry_from: None,
        });
    }
}

/// SetupQueueCopyA(queue, source root, source path, source file,
/// description, tag file, target folder, target file, style): the copy
/// is queued, whether or not the source is there.
fn queue_copy(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let text = |cpu: &mut Cpu, i: usize| read_text(cpu, args[i]).unwrap_or_default();
    let (root, path, file) = (text(cpu, 1), text(cpu, 2), text(cpu, 3));
    let (description, tag) = (text(cpu, 4), text(cpu, 5));
    let target_dir = text(cpu, 6);
    let target = read_text(cpu, args[7]).unwrap_or_else(|| file.clone());
    if file.is_empty() {
        return fail(cpu, ERROR_INVALID_PARAMETER);
    }
    let mut flags = copy_flags(args[8]);
    if args[8] & (SP_COPY_NEWER | SP_COPY_FORCE_NEWER) == 0 {
        flags |= COPYFLG_NOVERSIONCHECK;
    }
    let disk = Disk {
        root,
        description,
        tag,
        ..Disk::default()
    };
    let Some(queue) = queue(cpu, queue_place(args[0])) else {
        return fail(cpu, ERROR_INVALID_HANDLE);
    };
    queue.add(disk, &path, &file, join(&target_dir, &target), flags);
    succeed(cpu, 1)
}

/// The INF copy flags of the SP_COPY_* styles a program gives that keep
/// a file that is there, or copy only over one.
fn copy_flags(style: u32) -> u16 {
    let mut flags = 0;
    if style & (SP_COPY_NOOVERWRITE | SP_COPY_FORCE_NOOVERWRITE) != 0 {
        flags |= COPYFLG_NO_OVERWRITE;
    }
    if style & SP_COPY_REPLACEONLY != 0 {
        flags |= COPYFLG_REPLACEONLY;
    }
    flags
}

/// SetupCommitFileQueueA(owner, queue, callback, context).
fn commit_file_queue(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let place = queue_place(args[1]);
    if queue(cpu, place).is_none() {
        return fail(cpu, ERROR_INVALID_HANDLE);
    }
    commit(cpu, place, args[0], args[2], args[3], false)
}

// The default callback.

/// SetupInitDefaultQueueCallback(owner) and its Ex(owner, alternate
/// window, message, reserved, reserved): a context for
/// SetupDefaultQueueCallbackA.
fn init_default_callback(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let contexts = &mut state(cpu).contexts;
    let place = match contexts.iter().position(Option::is_none) {
        Some(i) => {
            contexts[i] = Some(args[0]);
            i
        }
        None => {
            contexts.push(Some(args[0]));
            contexts.len() - 1
        }
    };
    succeed(cpu, CONTEXT_BASE + place as u32)
}

/// SetupTermDefaultQueueCallback(context).
fn term_default_callback(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let place = args[0].wrapping_sub(CONTEXT_BASE) as usize;
    if let Some(slot) = state(cpu).contexts.get_mut(place) {
        *slot = None;
    }
    Some(0)
}

/// SetupDefaultQueueCallbackA(context, notification, param1, param2):
/// go on with each step. A disk whose file isn't there and a copy that
/// failed would be questions to the user on Windows; here the file is
/// skipped, and the log says so.
fn default_queue_callback(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (notification, param) = (args[1], args[2]);
    match notification {
        NOTIFY_NEEDMEDIA => {
            let root = text_at(cpu, param + 12);
            let file = text_at(cpu, param + 16);
            let source = source_file(cpu, join(&root, &file));
            if kernel32::files::is_file(cpu, &source) {
                return Some(FILEOP_DOIT);
            }
            cpu.bus.log_string(&format!(
                "[W32] SETUPAPI: {source} isn't there; it is skipped (Windows asks for its \
                 disk)"
            ));
            Some(FILEOP_SKIP)
        }
        NOTIFY_COPYERROR | NOTIFY_DELETEERROR | NOTIFY_RENAMEERROR => {
            let target = text_at(cpu, param);
            let error = cpu.bus.guest_read_32(param + 8);
            cpu.bus.log_string(&format!(
                "[W32] SETUPAPI: {target} failed with error {error}; it is skipped \
                 (Windows asks what to do)"
            ));
            Some(FILEOP_SKIP)
        }
        _ => Some(FILEOP_DOIT),
    }
}

// Installs.

/// SetupInstallFromInfSectionA(owner, inf, section, flags, key, source
/// root, copy flags, callback, context, device set, device): the
/// section's files, then its registry and INI files.
fn install_from_inf_section(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (owner, handle, flags) = (args[0], args[1], args[3]);
    if flags & !SPINST_KNOWN != 0 {
        return fail(cpu, ERROR_INVALID_FLAGS);
    }
    let Some(parsed) = parsed(cpu, handle) else {
        return fail(cpu, ERROR_INVALID_HANDLE);
    };
    let Some(section) = read_text(cpu, args[2]) else {
        return fail(cpu, ERROR_INVALID_PARAMETER);
    };
    let source = read_text(cpu, args[5]).filter(|s| !s.is_empty());
    let mut queue = Queue {
        then: Some(Then {
            inf: handle,
            section: section.clone(),
            flags,
            source: source.clone(),
        }),
        ..Queue::default()
    };
    if flags & SPINST_FILES != 0 {
        let mut ops = Vec::new();
        let dirs = |id: u16| install_dir(&parsed, source.as_deref(), id);
        let install = Install {
            inf: &parsed.all,
            dirs: &dirs,
            hkr: None,
        };
        let _ = install.run(cpu, &section, inf::DO_FILES, &mut ops);
        let (copies, others): (Vec<FileOp>, Vec<FileOp>) =
            ops.into_iter().partition(|op| op.kind == inf::COPY);
        // Deletions and renames are done before the copies, and the
        // callback isn't told about them. What Windows does with them
        // wasn't probed (#4579).
        if inf::commit(cpu, &others).is_err() {
            cpu.bus.log_string(&format!(
                "[W32] SETUPAPI: [{section}] deleted or renamed not all"
            ));
        }
        // The caller's copy flags (SetupInstallFromInfSection's
        // CopyFlags, SP_COPY_*) go with each line's own.
        let extra = copy_flags(args[6]);
        for op in copies {
            let (disk, path) = source_disk(&parsed, &op, source.as_deref());
            let file = op.source.rsplit_once('\\').map_or(&*op.source, |(_, f)| f);
            queue.add(disk, &path, file, op.dest.clone(), op.flags | extra);
        }
    }
    let place = new_queue(cpu, queue);
    commit(cpu, place, owner, args[7], args[8], true)
}

/// The folder of the id `id` in an install from `parsed`: the source
/// root the caller gave for 1, else as for its lines.
fn install_dir(parsed: &Parsed, source: Option<&str>, id: u16) -> Option<String> {
    if id == inf::LDID_SRCPATH
        && let Some(source) = source
    {
        return Some(source.trim_end_matches('\\').to_string());
    }
    parsed.dir(0, id)
}

/// The source disk of the copy `op`, from [SourceDisksFiles] and
/// [SourceDisksNames], and the folder on it: the disk's path (the
/// fourth field of its line) and the file's subfolder (the second of
/// its own).
fn source_disk(parsed: &Parsed, op: &FileOp, source: Option<&str>) -> (Disk, String) {
    let root = folder_of(&op.source).to_string();
    let file = op.source.rsplit_once('\\').map_or(&*op.source, |(_, f)| f);
    let inf = &parsed.all;
    let mut disk = Disk {
        root,
        ..Disk::default()
    };
    let mut parts = Vec::new();
    if let Some(line) = inf.line("SourceDisksFiles", file) {
        let expand = |text: Option<&String>| {
            let text = text.map_or("", String::as_str);
            inf.expand(text, &|id| install_dir(parsed, source, id))
        };
        let id = expand(line.fields.first());
        let subdir = expand(line.fields.get(1));
        if let Some(names) = inf.line("SourceDisksNames", &id) {
            disk.description = expand(names.fields.first());
            disk.tag = expand(names.fields.get(1));
            parts.push(expand(names.fields.get(3)));
        }
        parts.push(subdir);
    }
    let parts: Vec<&str> = parts
        .iter()
        .map(|p| p.trim_matches('\\'))
        .filter(|p| !p.is_empty())
        .collect();
    (disk, parts.join("\\"))
}

/// Commit the queue at `place`: a task when there is a callback to call,
/// done at once when there isn't one or nothing is queued. `temporary`
/// when the queue is an install's, gone at the end.
fn commit(
    cpu: &mut Cpu,
    place: usize,
    owner: u32,
    callback: u32,
    context: u32,
    temporary: bool,
) -> Option<u32> {
    let queue = queue(cpu, place).expect("the caller checked the queue");
    for disk in &mut queue.disks {
        disk.asked = false;
    }
    for copy in &mut queue.copies {
        copy.retry_from = None;
    }
    let empty = queue.copies.is_empty();
    if empty || callback == 0 {
        if !empty {
            let count = queue.copies.len();
            for i in 0..count {
                let _ = copy_one(cpu, place, i);
            }
        }
        return Some(finish(cpu, place, temporary, true));
    }
    let mut vars = vec![0; V_COUNT];
    vars[V_QUEUE] = place as u32;
    vars[V_CALLBACK] = callback;
    vars[V_CONTEXT] = context;
    vars[V_OWNER] = owner;
    vars[V_TEMPORARY] = temporary as u32;
    task::start(cpu, task::SETUPAPI, vars, SCRATCH)
}

/// The name COMPRESS.EXE gives `path` compressed: the last letter of a
/// three-letter extension made `_`, else `_` added to it, or `._` for a
/// name without one.
fn compressed(path: &str) -> String {
    let name_at = path.rfind('\\').map_or(0, |i| i + 1);
    match path[name_at..].rfind('.') {
        Some(dot) if path.len() - (name_at + dot + 1) >= 3 => {
            format!("{}_", &path[..path.len() - 1])
        }
        Some(_) => format!("{path}_"),
        None => format!("{path}._"),
    }
}

/// `path`, or its compressed name where only that file is there, as
/// SETUPAPI copies a source shipped compressed and expands it.
fn source_file(cpu: &mut Cpu, path: String) -> String {
    if kernel32::files::is_file(cpu, &path) {
        return path;
    }
    let packed = compressed(&path);
    if kernel32::files::is_file(cpu, &packed) {
        return packed;
    }
    path
}

/// The paths of the copy `i` of the queue at `place`: its source (under
/// its compressed name if only that is there) and its target.
fn copy_paths(cpu: &mut Cpu, place: usize, i: usize) -> (String, String) {
    let queue = queue(cpu, place).expect("a committed queue");
    let copy = &queue.copies[i];
    let disk = &queue.disks[copy.disk as usize];
    let dir = match &copy.retry_from {
        Some(dir) => dir.clone(),
        None => join(&disk.root, &copy.path),
    };
    let (source, target) = (join(&dir, &copy.file), copy.target.clone());
    (source_file(cpu, source), target)
}

/// Copy the file of the copy `i`: Ok, or the error.
fn copy_one(cpu: &mut Cpu, place: usize, i: usize) -> Result<(), u32> {
    let (source, target) = copy_paths(cpu, place, i);
    let flags = queue(cpu, place).expect("a committed queue").copies[i].flags;
    if !kernel32::files::is_file(cpu, &source) {
        cpu.bus
            .log_string(&format!("[W32] SETUPAPI: {source} isn't there to copy"));
        return Err(ERROR_FILE_NOT_FOUND);
    }
    let op = FileOp {
        kind: inf::COPY,
        dest: target,
        source,
        flags,
    };
    inf::commit(cpu, &[op]).map_err(|_| ERROR_ACCESS_DENIED)
}

/// The end of a commit: the queue gone if it was an install's, and the
/// install's other parts done if it went through.
fn finish(cpu: &mut Cpu, place: usize, temporary: bool, ok: bool) -> u32 {
    let then = queue(cpu, place).and_then(|q| q.then.clone());
    if temporary && let Some(slot) = state(cpu).queues.get_mut(place) {
        *slot = None;
    }
    if !ok {
        super::set_last_error(cpu, ERROR_CANCELLED);
        return 0;
    }
    if let Some(then) = then {
        install_rest(cpu, &then);
    }
    super::set_last_error(cpu, 0);
    1
}

/// An install's registry and INI files, after its files.
fn install_rest(cpu: &mut Cpu, then: &Then) {
    let mut parts = 0;
    if then.flags & SPINST_INIFILES != 0 {
        parts |= inf::DO_INI;
    }
    if then.flags & SPINST_REGISTRY != 0 {
        parts |= inf::DO_REG;
    }
    if then.flags & SPINST_INI2REG != 0 {
        parts |= inf::DO_INI2REG;
    }
    if then.flags & SPINST_LOGCONFIG != 0 {
        parts |= inf::DO_LOGCONFIG;
    }
    if parts == 0 {
        return;
    }
    let Some(parsed) = parsed(cpu, then.inf) else {
        return;
    };
    let dirs = |id: u16| install_dir(&parsed, then.source.as_deref(), id);
    let install = Install {
        inf: &parsed.all,
        dirs: &dirs,
        hkr: None,
    };
    let _ = install.run(cpu, &then.section, parts, &mut Vec::new());
}

// The commit's task.

/// Its variables: the queue's place, the callback, its context, the
/// owner window, whether the queue is an install's, the copy it is at,
/// and the error of that copy.
const V_QUEUE: usize = 0;
const V_CALLBACK: usize = 1;
const V_CONTEXT: usize = 2;
const V_OWNER: usize = 3;
const V_TEMPORARY: usize = 4;
const V_INDEX: usize = 5;
const V_ERROR: usize = 6;
const V_COUNT: usize = 7;

/// Its scratch space: a FILEPATHS_A, a SOURCE_MEDIA_A, the strings they
/// point to, and the buffer a callback writes a new folder to.
const S_PATHS: u32 = 0;
const S_MEDIA: u32 = 16;
const S_TARGET: u32 = 40;
const S_SOURCE: u32 = S_TARGET + PATH;
const S_TAG: u32 = S_SOURCE + PATH;
const S_DESCRIPTION: u32 = S_TAG + PATH;
const S_ROOT: u32 = S_DESCRIPTION + PATH;
const S_FILE: u32 = S_ROOT + PATH;
const S_NEW_PATH: u32 = S_FILE + PATH;
const SCRATCH: u32 = S_NEW_PATH + PATH;

mod step {
    pub const START: u16 = 0;
    pub const QUEUE_STARTED: u16 = 1;
    pub const SUBQUEUE_STARTED: u16 = 2;
    pub const MEDIA: u16 = 3;
    pub const COPY_STARTED: u16 = 4;
    pub const COPY_FAILED: u16 = 5;
    pub const COPY_ENDED: u16 = 6;
    pub const SUBQUEUE_ENDED: u16 = 7;
    pub const QUEUE_ENDED: u16 = 8;
    pub const ABORTED: u16 = 9;
}

fn write_string(cpu: &mut Cpu, at: u32, text: &str) {
    let mut bytes = crate::dosstr::to_bytes(text);
    bytes.truncate(PATH as usize - 1);
    bytes.push(0);
    cpu.bus.guest_write_bytes(at, &bytes);
}

fn notify(t: &Task, notification: u32, p1: u32, p2: u32, step: u16) -> Next {
    let args = [t.var(V_CONTEXT), notification, p1, p2];
    Next::call(t.var(V_CALLBACK), &args, step)
}

fn place_of(t: &Task) -> usize {
    t.var(V_QUEUE) as usize
}

/// Write the FILEPATHS_A of the copy the task is at, with `error`.
fn write_paths(cpu: &mut Cpu, t: &Task, error: u32) -> u32 {
    let (source, target) = copy_paths(cpu, place_of(t), t.var(V_INDEX) as usize);
    let at = t.scratch;
    write_string(cpu, at + S_TARGET, &target);
    write_string(cpu, at + S_SOURCE, &source);
    cpu.bus.guest_write_32(at + S_PATHS, at + S_TARGET);
    cpu.bus.guest_write_32(at + S_PATHS + 4, at + S_SOURCE);
    cpu.bus.guest_write_32(at + S_PATHS + 8, error);
    cpu.bus.guest_write_32(at + S_PATHS + 12, 0);
    at + S_PATHS
}

/// Write the SOURCE_MEDIA_A of the copy the task is at.
fn write_media(cpu: &mut Cpu, t: &Task) -> u32 {
    let i = t.var(V_INDEX) as usize;
    let queue = queue(cpu, place_of(t)).expect("a committed queue");
    let copy = queue.copies[i].clone();
    let disk = queue.disks[copy.disk as usize].clone();
    let at = t.scratch;
    write_string(cpu, at + S_TAG, &disk.tag);
    write_string(cpu, at + S_DESCRIPTION, &disk.description);
    write_string(cpu, at + S_ROOT, &join(&disk.root, &copy.path));
    write_string(cpu, at + S_FILE, &copy.file);
    let media = at + S_MEDIA;
    cpu.bus.guest_write_32(media, 0);
    let tag = if disk.tag.is_empty() { 0 } else { at + S_TAG };
    cpu.bus.guest_write_32(media + 4, tag);
    cpu.bus.guest_write_32(media + 8, at + S_DESCRIPTION);
    cpu.bus.guest_write_32(media + 12, at + S_ROOT);
    cpu.bus.guest_write_32(media + 16, at + S_FILE);
    cpu.bus.guest_write_32(media + 20, 0);
    cpu.bus.guest_write_8(at + S_NEW_PATH, 0);
    media
}

/// Go on at the copy `i`: ask for its disk until the callback says it
/// is there, else start it; after the last copy, end the copy queue.
/// A disk skipped at one file is asked for again at its next.
fn at_copy(cpu: &mut Cpu, t: &mut Task, i: usize) -> Next {
    let place = place_of(t);
    let queue = queue(cpu, place).expect("a committed queue");
    if i >= queue.copies.len() {
        return notify(t, NOTIFY_ENDSUBQUEUE, FILEOP_COPY, 0, step::SUBQUEUE_ENDED);
    }
    let asked = queue.disks[queue.copies[i].disk as usize].asked;
    t.set(V_INDEX, i as u32);
    if !asked {
        let media = write_media(cpu, t);
        let new_path = t.scratch + S_NEW_PATH;
        return notify(t, NOTIFY_NEEDMEDIA, media, new_path, step::MEDIA);
    }
    let paths = write_paths(cpu, t, 0);
    notify(t, NOTIFY_STARTCOPY, paths, FILEOP_COPY, step::COPY_STARTED)
}

/// Copy the file the task is at, and tell the callback how it went.
fn do_copy(cpu: &mut Cpu, t: &mut Task) -> Next {
    let i = t.var(V_INDEX) as usize;
    match copy_one(cpu, place_of(t), i) {
        Ok(()) => {
            let paths = write_paths(cpu, t, 0);
            notify(t, NOTIFY_ENDCOPY, paths, 0, step::COPY_ENDED)
        }
        Err(e) => {
            t.set(V_ERROR, e);
            let paths = write_paths(cpu, t, e);
            cpu.bus.guest_write_8(t.scratch + S_NEW_PATH, 0);
            let new_path = t.scratch + S_NEW_PATH;
            notify(t, NOTIFY_COPYERROR, paths, new_path, step::COPY_FAILED)
        }
    }
}

fn abort(t: &Task) -> Next {
    notify(t, NOTIFY_ENDQUEUE, 0, 0, step::ABORTED)
}

/// The new folder a callback wrote to the task's buffer.
fn new_path(cpu: &mut Cpu, t: &Task) -> String {
    read_text(cpu, t.scratch + S_NEW_PATH)
        .unwrap_or_default()
        .trim_end_matches('\\')
        .to_string()
}

pub fn step(cpu: &mut Cpu, t: &mut Task, value: u32) -> Next {
    let place = place_of(t);
    let temporary = t.var(V_TEMPORARY) != 0;
    // The callback may have closed the queue, or closed it and opened a
    // smaller one in its place: the commit ends there, as it can't go on.
    let at_a_copy = matches!(t.step, step::MEDIA | step::COPY_STARTED | step::COPY_FAILED);
    let live =
        queue(cpu, place).is_some_and(|q| !at_a_copy || (t.var(V_INDEX) as usize) < q.copies.len());
    if !live {
        cpu.bus
            .log_string("[W32] SETUPAPI: the queue went during its commit");
        super::set_last_error(cpu, ERROR_INVALID_HANDLE);
        return Next::Done(0);
    }
    match t.step {
        step::START => notify(t, NOTIFY_STARTQUEUE, t.var(V_OWNER), 0, step::QUEUE_STARTED),
        step::QUEUE_STARTED if value == 0 => abort(t),
        step::QUEUE_STARTED => {
            let count = queue(cpu, place).map_or(0, |q| q.copies.len()) as u32;
            notify(
                t,
                NOTIFY_STARTSUBQUEUE,
                FILEOP_COPY,
                count,
                step::SUBQUEUE_STARTED,
            )
        }
        step::SUBQUEUE_STARTED if value == 0 => abort(t),
        step::SUBQUEUE_STARTED => at_copy(cpu, t, 0),
        step::MEDIA => {
            let i = t.var(V_INDEX) as usize;
            let new = new_path(cpu, t);
            let queue = queue(cpu, place).expect("a committed queue");
            let disk = queue.copies[i].disk as usize;
            match value {
                FILEOP_ABORT => return abort(t),
                FILEOP_SKIP => return at_copy(cpu, t, i + 1),
                FILEOP_NEWPATH => {
                    queue.disks[disk].root = new;
                    queue.disks[disk].asked = true;
                    for copy in queue.copies.iter_mut().filter(|c| c.disk == disk as u32) {
                        copy.path.clear();
                    }
                }
                _ => queue.disks[disk].asked = true,
            }
            at_copy(cpu, t, i)
        }
        step::COPY_STARTED => match value {
            FILEOP_ABORT => abort(t),
            FILEOP_SKIP => at_copy(cpu, t, t.var(V_INDEX) as usize + 1),
            _ => do_copy(cpu, t),
        },
        step::COPY_FAILED => match value {
            FILEOP_ABORT => abort(t),
            FILEOP_SKIP => {
                let paths = write_paths(cpu, t, 0);
                notify(t, NOTIFY_ENDCOPY, paths, 0, step::COPY_ENDED)
            }
            FILEOP_NEWPATH => {
                let new = new_path(cpu, t);
                let i = t.var(V_INDEX) as usize;
                if let Some(queue) = queue(cpu, place) {
                    queue.copies[i].retry_from = Some(new);
                }
                do_copy(cpu, t)
            }
            _ => do_copy(cpu, t),
        },
        step::COPY_ENDED => at_copy(cpu, t, t.var(V_INDEX) as usize + 1),
        step::SUBQUEUE_ENDED => notify(t, NOTIFY_ENDQUEUE, 1, 0, step::QUEUE_ENDED),
        step::QUEUE_ENDED => Next::Done(finish(cpu, place, temporary, true)),
        step::ABORTED => Next::Done(finish(cpu, place, temporary, false)),
        _ => Next::Done(finish(cpu, place, temporary, false)),
    }
}

// Cabinets.

/// The notifications of SetupIterateCabinetA's callback (SPFILENOTIFY_*).
const NOTIFY_CABINETINFO: u32 = 0x10;
const NOTIFY_FILEINCABINET: u32 = 0x11;
const NOTIFY_FILEEXTRACTED: u32 = 0x13;

/// FILEPATHS_A's Flags in each FILEEXTRACTED notification. Windows 98
/// SE's were 30h in most of the probe's runs and 34h or what was on the
/// stack in others (fixtures/probe-setupapi-cabinet): it seems not to set
/// them. The SDK gives the field no meaning for this notification.
const EXTRACTED_FLAGS: u32 = 0x30;

const ERROR_PATH_NOT_FOUND: u32 = 3;

/// The cabinet that the iteration reads, and the folder it expanded
/// last, so that each file of a folder doesn't expand it again. Not
/// saved: an iteration that goes on after a state is loaded reads them
/// again.
#[derive(Clone, Debug, Default)]
pub(super) struct CabinetCache {
    path: String,
    cabinet: Cabinet,
    bytes: Vec<u8>,
    folder: Option<(usize, Vec<u8>)>,
}

/// Read and parse the cabinet at `path` into the cache, unless it is
/// there already; Err with the error SetupIterateCabinetA fails with.
fn open_cabinet(cpu: &mut Cpu, path: &str) -> Result<(), u32> {
    if !path.is_empty() && state(cpu).cabinet.path == path {
        return Ok(());
    }
    let Ok((bytes, _, _)) = kernel32::read_path(cpu, path) else {
        return Err(ERROR_FILE_NOT_FOUND);
    };
    let cabinet = Cabinet::parse(&bytes).map_err(|_| ERROR_INVALID_DATA)?;
    state(cpu).cabinet = CabinetCache {
        path: path.to_string(),
        cabinet,
        bytes,
        folder: None,
    };
    Ok(())
}

/// The bytes of the file `index` of the cabinet in the cache.
fn cabinet_file(cpu: &mut Cpu, index: usize) -> Result<Vec<u8>, cabinet::Error> {
    let cache = &mut state(cpu).cabinet;
    let member = cache
        .cabinet
        .files
        .get(index)
        .cloned()
        .ok_or(cabinet::Error::Data)?;
    let folder = member.folder as usize;
    if cache.folder.as_ref().is_none_or(|(f, _)| *f != folder) {
        let data = cache.cabinet.folder_data(&cache.bytes, folder)?;
        cache.folder = Some((folder, data));
    }
    let data = &cache.folder.as_ref().expect("expanded above").1;
    let start = member.offset as usize;
    data.get(start..start + member.size as usize)
        .map(<[u8]>::to_vec)
        .ok_or(cabinet::Error::Data)
}

/// SetupIterateCabinetA(cabinet, reserved, callback, context): tell the
/// callback about the cabinet and each of its files, and extract each
/// file the callback asks for to the path it gives. A cabinet that isn't
/// there fails with ERROR_FILE_NOT_FOUND, and a file that isn't a
/// cabinet with ERROR_INVALID_DATA, before any notification.
fn iterate_cabinet(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(path) = read_text(cpu, args[0]) else {
        return fail(cpu, ERROR_INVALID_PARAMETER);
    };
    // The file may have changed since an earlier iteration read it.
    state(cpu).cabinet = CabinetCache::default();
    if let Err(e) = open_cabinet(cpu, &path) {
        cpu.bus.log_string(&format!(
            "[W32] SETUPAPI: the cabinet {path} can't be read (error {e})"
        ));
        return fail(cpu, e);
    }
    let mut vars = vec![0; C_COUNT];
    vars[C_NAME] = args[0];
    vars[C_CALLBACK] = args[2];
    vars[C_CONTEXT] = args[3];
    task::start(cpu, task::SETUPAPI_CABINET, vars, C_SCRATCH)
}

// The iteration's task.

/// Its variables: the program's pointer to the cabinet's name, the
/// callback, its context and the file it is at.
const C_NAME: usize = 0;
const C_CALLBACK: usize = 1;
const C_CONTEXT: usize = 2;
const C_INDEX: usize = 3;
/// The error of a file that couldn't be expanded, which ends the
/// iteration once the callback has heard of it.
const C_ERROR: usize = 4;
const C_COUNT: usize = 5;

/// Its scratch space: a CABINET_INFO_A, a FILE_IN_CABINET_INFO_A (whose
/// FullTargetName is at 18), a FILEPATHS_A, and the strings they point
/// to: the cabinet's path as the program gave it, its folder, the next
/// cabinet and its disk, and the file's name in the cabinet.
const C_INFO: u32 = 0;
const C_FILE: u32 = 16;
const C_TARGET: u32 = C_FILE + 18;
const C_PATHS: u32 = C_TARGET + PATH + 2;
const C_PATH: u32 = C_PATHS + 16;
const C_FOLDER: u32 = C_PATH + PATH;
const C_NEXT: u32 = C_FOLDER + PATH;
const C_DISK: u32 = C_NEXT + PATH;
const C_MEMBER: u32 = C_DISK + PATH;
const C_SCRATCH: u32 = C_MEMBER + PATH;

mod cab_step {
    pub const START: u16 = 0;
    pub const INFO: u16 = 1;
    pub const FILE: u16 = 2;
    pub const EXTRACTED: u16 = 3;
}

fn cabinet_notify(t: &Task, notification: u32, p1: u32, p2: u32, step: u16) -> Next {
    let args = [t.var(C_CONTEXT), notification, p1, p2];
    Next::call(t.var(C_CALLBACK), &args, step)
}

/// The iteration ends: `value`, with the last error `error`.
fn cabinet_end(cpu: &mut Cpu, value: u32, error: u32) -> Next {
    super::set_last_error(cpu, error);
    Next::Done(value)
}

/// Go on at the file `i`: tell the callback about it, or end after the
/// last.
fn at_member(cpu: &mut Cpu, t: &mut Task, i: usize) -> Next {
    let path = read_text(cpu, t.scratch + C_PATH).unwrap_or_default();
    if let Err(e) = open_cabinet(cpu, &path) {
        return cabinet_end(cpu, 0, e);
    }
    let Some(member) = state(cpu).cabinet.cabinet.files.get(i).cloned() else {
        let continued = state(cpu).cabinet.cabinet.continued;
        if continued != 0 {
            cpu.bus.log_string(&format!(
                "[W32] SETUPAPI: {continued} files of {path} go on in another cabinet, \
                 which isn't read (#4593)"
            ));
        }
        return cabinet_end(cpu, 1, 0);
    };
    t.set(C_INDEX, i as u32);
    let at = t.scratch;
    write_string(cpu, at + C_MEMBER, &member.name);
    cpu.bus.guest_write_32(at + C_FILE, at + C_MEMBER);
    cpu.bus.guest_write_32(at + C_FILE + 4, member.size);
    cpu.bus.guest_write_32(at + C_FILE + 8, 0);
    cpu.bus.guest_write_16(at + C_FILE + 12, member.date);
    cpu.bus.guest_write_16(at + C_FILE + 14, member.time);
    cpu.bus.guest_write_16(at + C_FILE + 16, member.attributes);
    cpu.bus.guest_fill(at + C_TARGET, PATH as usize, 0);
    cabinet_notify(
        t,
        NOTIFY_FILEINCABINET,
        at + C_FILE,
        at + C_PATH,
        cab_step::FILE,
    )
}

/// Extract the file the task is at to the path the callback gave, and
/// tell the callback. A folder that isn't there ends the iteration with
/// ERROR_PATH_NOT_FOUND, before the notification, as on Windows 98 SE.
fn extract(cpu: &mut Cpu, t: &mut Task) -> Next {
    let i = t.var(C_INDEX) as usize;
    // The cache may hold another cabinet, or none after a state was
    // loaded, by the time the callback answers.
    let path = read_text(cpu, t.scratch + C_PATH).unwrap_or_default();
    if let Err(e) = open_cabinet(cpu, &path) {
        return cabinet_end(cpu, 0, e);
    }
    let Some(member) = state(cpu).cabinet.cabinet.files.get(i).cloned() else {
        return cabinet_end(cpu, 0, ERROR_INVALID_DATA);
    };
    let target = read_text(cpu, t.scratch + C_TARGET).unwrap_or_default();
    // Windows 98 SE ended with this for a relative name that wasn't
    // there; an empty name wasn't probed.
    if target.is_empty() {
        return cabinet_end(cpu, 0, ERROR_FILE_NOT_FOUND);
    }
    let bytes = match cabinet_file(cpu, i) {
        Ok(bytes) => bytes,
        Err(e) => {
            // Windows 98 SE tells the callback, with the error in
            // Win32Error, and then ends with it: for an LZX folder and
            // for a first block whose checksum is wrong. Quantum and the
            // other LZX windows weren't probed.
            cpu.bus.log_string(&format!(
                "[W32] SETUPAPI: a file of the cabinet can't be expanded ({e:?})"
            ));
            t.set(C_ERROR, ERROR_INVALID_DATA);
            return extracted(t, cpu, ERROR_INVALID_DATA);
        }
    };
    let dir = folder_of(&target).to_string();
    if !dir.is_empty() && !kernel32::is_directory(cpu, &dir) {
        return cabinet_end(cpu, 0, ERROR_PATH_NOT_FOUND);
    }
    let full = kernel32::files::full_path(cpu, &target);
    let stamp = Some((member.time, member.date));
    let written = cpu
        .bus
        .disk
        .long_name_call(|disk| disk.write_whole_file(&full, &bytes, stamp));
    if let Err(e) = written {
        return cabinet_end(cpu, 0, e as u32);
    }
    cpu.bus.log_string(&format!(
        "[W32] SETUPAPI: extracted {} to {target}",
        member.name
    ));
    extracted(t, cpu, 0)
}

/// FILEEXTRACTED, with `error` in FILEPATHS_A's Win32Error.
fn extracted(t: &Task, cpu: &mut Cpu, error: u32) -> Next {
    let at = t.scratch;
    cpu.bus.guest_write_32(at + C_PATHS, at + C_TARGET);
    cpu.bus.guest_write_32(at + C_PATHS + 4, at + C_PATH);
    cpu.bus.guest_write_32(at + C_PATHS + 8, error);
    cpu.bus.guest_write_32(at + C_PATHS + 12, EXTRACTED_FLAGS);
    cabinet_notify(
        t,
        NOTIFY_FILEEXTRACTED,
        at + C_PATHS,
        0,
        cab_step::EXTRACTED,
    )
}

pub fn cabinet_step(cpu: &mut Cpu, t: &mut Task, value: u32) -> Next {
    match t.step {
        cab_step::START => {
            let at = t.scratch;
            let path = read_text(cpu, t.var(C_NAME)).unwrap_or_default();
            if let Err(e) = open_cabinet(cpu, &path) {
                return cabinet_end(cpu, 0, e);
            }
            let cabinet = &state(cpu).cabinet.cabinet;
            let (next, disk) = (cabinet.next_cabinet.clone(), cabinet.next_disk.clone());
            let (set, index) = (cabinet.set_id, cabinet.index);
            // The folder with its backslash, or "" for a name without one.
            let folder = path.rfind('\\').map_or("", |i| &path[..=i]);
            write_string(cpu, at + C_PATH, &path);
            write_string(cpu, at + C_FOLDER, folder);
            write_string(cpu, at + C_NEXT, &next);
            write_string(cpu, at + C_DISK, &disk);
            cpu.bus.guest_write_32(at + C_INFO, at + C_FOLDER);
            cpu.bus.guest_write_32(at + C_INFO + 4, at + C_NEXT);
            cpu.bus.guest_write_32(at + C_INFO + 8, at + C_DISK);
            cpu.bus.guest_write_16(at + C_INFO + 12, set);
            cpu.bus.guest_write_16(at + C_INFO + 14, index);
            cabinet_notify(t, NOTIFY_CABINETINFO, at + C_INFO, 0, cab_step::INFO)
        }
        cab_step::INFO if value != 0 => cabinet_end(cpu, 0, value),
        cab_step::INFO => at_member(cpu, t, 0),
        cab_step::FILE => match value {
            FILEOP_DOIT => extract(cpu, t),
            // FILEOP_ABORT ends the iteration with the callback's
            // Win32Error, and with TRUE when that is 0, as on Windows 98
            // SE; its probe aborted at the cabinet's last file, so that
            // the iteration ends there is the SDK's word.
            FILEOP_ABORT => {
                let error = cpu.bus.guest_read_32(t.scratch + C_FILE + 8);
                cabinet_end(cpu, (error == 0) as u32, error)
            }
            // Windows 98 SE extracted nothing for another value, and the
            // iteration returned TRUE; the probe's cabinet had one file,
            // so whether it goes on to the next isn't known.
            _ => at_member(cpu, t, t.var(C_INDEX) as usize + 1),
        },
        // Windows 98 SE's didn't return in the probe when the callback
        // answered this with an error, which helps no program; the SDK
        // says the iteration ends.
        cab_step::EXTRACTED if value != 0 => cabinet_end(cpu, 0, value),
        cab_step::EXTRACTED if t.var(C_ERROR) != 0 => cabinet_end(cpu, 0, t.var(C_ERROR)),
        cab_step::EXTRACTED => at_member(cpu, t, t.var(C_INDEX) as usize + 1),
        _ => cabinet_end(cpu, 0, ERROR_INVALID_PARAMETER),
    }
}

// INF information.

/// SetupGetInfInformationA's ways to find the INF (INFINFO_*).
const INFINFO_INF_SPEC_IS_HINF: u32 = 1;
const INFINFO_INF_NAME_IS_ABSOLUTE: u32 = 2;
const INFINFO_REVERSE_DEFAULT_SEARCH: u32 = 4;
const INFINFO_INF_PATH_LIST_SEARCH: u32 = 5;
/// SP_INF_INFORMATION's InfStyle on Windows 98 SE, for each INF the
/// probe opened.
const INF_STYLE_WIN4: u32 = 2;

/// The SP_INF_INFORMATION of the INF files `files`, as Windows 98 SE's
/// SETUPAPI lays it out (fixtures/probe-setupapi-cabinet): the style and
/// the number of files, then for each file an entry of the offset of
/// the next one from the structure's start (0 for the last), the file's
/// time as a FILETIME, the number of lines of its [Version] section,
/// the size of its path with its zero, the size of the lines' text, the
/// entry's size, the path, and each line's key and value, each with a
/// zero, with the INF's strings put in (fixtures/probe-setupapi-cabinet).
fn inf_information(cpu: &mut Cpu, files: &[InfFile]) -> Vec<u8> {
    let mut entries: Vec<Vec<u8>> = Vec::new();
    for file in files {
        let ticks = match kernel32::read_path(cpu, &file.path) {
            Ok((_, (time, date), _)) => super::convert::dos_to_ticks(date, time).unwrap_or(0),
            Err(_) => 0,
        };
        let inf = Inf::parse(&file.text);
        // Windows 98 SE gives each line with a key, and of its value only
        // the first field, with the file's own strings and the folders'
        // numbers put in.
        let lines: Vec<&Line> = inf
            .lines("Version")
            .iter()
            .filter(|l| l.key.is_some())
            .collect();
        let mut text = Vec::new();
        for line in &lines {
            let key = line.key.clone().unwrap_or_default();
            let first = line.fields.first().map(String::as_str).unwrap_or("");
            let value = inf.expand(first, &inf::standard_dir);
            text.extend(crate::dosstr::to_bytes(&key));
            text.push(0);
            text.extend(crate::dosstr::to_bytes(&value));
            text.push(0);
        }
        let mut name = crate::dosstr::to_bytes(&file.path);
        name.push(0);
        let size = 24 + name.len() + text.len();
        let mut entry = Vec::with_capacity(size);
        entry.extend(0u32.to_le_bytes());
        entry.extend(ticks.to_le_bytes());
        entry.extend((lines.len() as u16).to_le_bytes());
        entry.extend((name.len() as u16).to_le_bytes());
        entry.extend((text.len() as u32).to_le_bytes());
        entry.extend((size as u32).to_le_bytes());
        entry.extend(name);
        entry.extend(text);
        entries.push(entry);
    }
    let mut out = Vec::new();
    out.extend(INF_STYLE_WIN4.to_le_bytes());
    out.extend((entries.len() as u32).to_le_bytes());
    let count = entries.len();
    for (i, mut entry) in entries.into_iter().enumerate() {
        if i + 1 < count {
            let next = (out.len() + entry.len()) as u32;
            entry[..4].copy_from_slice(&next.to_le_bytes());
        }
        out.extend(entry);
    }
    out
}

/// SetupGetInfInformationA(spec, search, buffer, size, required): the
/// SP_INF_INFORMATION of an open INF (INFINFO_INF_SPEC_IS_HINF) or of
/// the INF file at a full path (INFINFO_INF_NAME_IS_ABSOLUTE), or of one
/// looked for in Windows' INF folders (3 to 5). Without a buffer, the
/// size; with one too small, ERROR_INSUFFICIENT_BUFFER and the size.
fn get_inf_information(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (spec, search, buffer, size, required) = (args[0], args[1], args[2], args[3], args[4]);
    let files = match search {
        INFINFO_INF_SPEC_IS_HINF => match open_inf(cpu, spec) {
            Some(inf) => inf.files.clone(),
            None => return fail(cpu, ERROR_INVALID_HANDLE),
        },
        INFINFO_INF_NAME_IS_ABSOLUTE..=INFINFO_INF_PATH_LIST_SEARCH => {
            let Some(name) = read_text(cpu, spec) else {
                return fail(cpu, ERROR_INVALID_PARAMETER);
            };
            // Windows 98 SE's searches found an INF by its name alone, in
            // Windows' INF folder or (but for INFINFO_INF_PATH_LIST_SEARCH)
            // the system folder, and not by a path, even one into those.
            // With one name in both, search 3 gave the INF folder's and
            // search 4 the system folder's; search 5 looks in the INF
            // folder alone, which is also what DevicePath holds there
            // (fixtures/probe-setupapi-devices). Whether search 5 follows a
            // changed DevicePath wasn't probed: here it doesn't (#4605).
            let searched = search != INFINFO_INF_NAME_IS_ABSOLUTE;
            if searched && name.contains(['\\', '/', ':']) {
                return fail(cpu, ERROR_FILE_NOT_FOUND);
            }
            let file = match search {
                INFINFO_INF_NAME_IS_ABSOLUTE => {
                    let path = kernel32::files::full_path(cpu, &name);
                    kernel32::read_path(cpu, &path)
                        .map(|(text, _, _)| InfFile { path, text })
                        .map_err(|_| ERROR_FILE_NOT_FOUND)
                }
                INFINFO_INF_PATH_LIST_SEARCH => {
                    let path = join(&format!("{}\\INF", super::loader::WINDOWS_DIR), &name);
                    kernel32::read_path(cpu, &path)
                        .map(|(text, _, _)| InfFile { path, text })
                        .map_err(|_| ERROR_FILE_NOT_FOUND)
                }
                INFINFO_REVERSE_DEFAULT_SEARCH => {
                    let path = join(super::loader::SYSTEM_DIR, &name);
                    match kernel32::read_path(cpu, &path) {
                        Ok((text, _, _)) => Ok(InfFile { path, text }),
                        Err(_) => read_inf(cpu, &name),
                    }
                }
                _ => read_inf(cpu, &name),
            };
            match file {
                Ok(file) => vec![file],
                Err(e) => return fail(cpu, e),
            }
        }
        _ => return fail(cpu, ERROR_INVALID_PARAMETER),
    };
    let info = inf_information(cpu, &files);
    if required != 0 {
        cpu.bus.guest_write_32(required, info.len() as u32);
    }
    if buffer != 0 {
        if (size as usize) < info.len() {
            return fail(cpu, ERROR_INSUFFICIENT_BUFFER);
        }
        cpu.bus.guest_write_bytes(buffer, &info);
    }
    if search != INFINFO_INF_SPEC_IS_HINF {
        super::set_last_error(cpu, 0);
    }
    Some(1)
}

// OEM INF files.

/// SetupCopyOEMInf's media types (SPOST_*): none, a path, a URL.
const SPOST_MAX: u32 = 2;
const ERROR_FILE_EXISTS: u32 = 0x50;
/// SetupCopyOEMInf's copy style that deletes the source.
const SP_COPY_DELETESOURCE: u32 = 0x01;

/// SetupCopyOEMInfA(source, media location, media type, copy style,
/// name buffer, its size, required size, name component): copies the INF
/// `source` into Windows' INF folder as `oemN.inf`, and gives the path
/// it has there. What Windows 98 SE does, in
/// fixtures/probe-setupapi-devices:
///
/// - An INF already in the INF folder isn't copied: the folder's path
///   and the file's name as given is the answer (`c:\windows\inf\a.inf`
///   gives `C:\WINDOWS\INF\a.inf`).
/// - Nor is one whose bytes an `oem*.inf` there has: that file's path is
///   the answer.
/// - In both cases SP_COPY_NOOVERWRITE makes the call fail with
///   ERROR_FILE_EXISTS, the path given all the same.
/// - Otherwise the file goes to the first `oemN.inf`, from 0, that
///   isn't there. The name has the case Windows writes, `oem0.inf`. A
///   relative source is found from the current folder. With
///   SP_COPY_DELETESOURCE the source is deleted after the copy. The copy
///   is made before the buffer is looked at, so a buffer too small or
///   none still copies it. Windows 98 SE also writes a precompiled
///   `oemN.PNF` beside it, which the built-in one doesn't.
/// - A media type past SPOST_URL fails with ERROR_INVALID_PARAMETER, a
///   source that can't be read with the error reading it gave. Neither
///   writes the required size.
/// - The required size, the path's with its zero, is written whenever
///   a path is the answer. A NULL buffer takes the size alone; one too
///   small fails with ERROR_INSUFFICIENT_BUFFER. The name component is
///   left as it was in every case.
fn copy_oem_inf(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (source, media_type, style) = (args[0], args[2], args[3]);
    let (buffer, size, required) = (args[4], args[5], args[6]);
    if media_type > SPOST_MAX {
        return fail(cpu, ERROR_INVALID_PARAMETER);
    }
    let Some(source) = read_text(cpu, source) else {
        return fail(cpu, ERROR_INVALID_PARAMETER);
    };
    let path = kernel32::files::full_path(cpu, &source);
    let bytes = match kernel32::files::read_whole(cpu, &path) {
        Ok(bytes) => bytes,
        Err(e) => return fail(cpu, e),
    };
    let inf_dir = super::loader::INF_DIR;
    let (target, exists) = if folder_of(&path).eq_ignore_ascii_case(inf_dir) {
        let name = source.rsplit(['\\', '/', ':']).next().unwrap_or_default();
        (join(inf_dir, name), true)
    } else {
        match oem_copy_of(cpu, inf_dir, &bytes) {
            Some(name) => (join(inf_dir, &name), true),
            None => {
                let target = join(inf_dir, &free_oem_name(cpu, inf_dir));
                if let Err(e) = kernel32::files::copy_file(cpu, &path, &target, true) {
                    return fail(cpu, e);
                }
                cpu.bus
                    .log_string(&format!("[W32] SETUPAPI: {path} copied to {target}"));
                if style & SP_COPY_DELETESOURCE != 0 {
                    let _ = kernel32::files::delete_file(cpu, &path);
                }
                (target, false)
            }
        }
    };
    if exists && style & SP_COPY_NOOVERWRITE != 0 {
        give_text(cpu, &target, buffer, size, required);
        return fail(cpu, ERROR_FILE_EXISTS);
    }
    give_text(cpu, &target, buffer, size, required)
}

/// The name of the `oem*.inf` in `inf_dir` whose bytes are `bytes`.
fn oem_copy_of(cpu: &mut Cpu, inf_dir: &str, bytes: &[u8]) -> Option<String> {
    let found = kernel32::files::find(cpu, inf_dir, "OEM*.INF").unwrap_or_default();
    found
        .into_iter()
        .filter(|f| f.attributes & 0x10 == 0 && f.size as usize == bytes.len())
        .map(|f| f.name)
        .find(|name| {
            kernel32::files::read_whole(cpu, &join(inf_dir, name)).is_ok_and(|b| b == bytes)
        })
}

/// The first `oemN.inf` that isn't in `inf_dir`.
fn free_oem_name(cpu: &mut Cpu, inf_dir: &str) -> String {
    (0u32..)
        .map(|n| format!("oem{n}.inf"))
        .find(|name| !kernel32::files::name_taken(cpu, &join(inf_dir, name)))
        .expect("a free name")
}

// Device information sets.

/// The W32 save-state version that first saves `State::device_sets`.
pub(super) const DEVICES_SAVED: u16 = 209;

/// A device information set: the instance ids of its devices, each the
/// path of its key under HKLM\Enum (`BIOS\*PNP0600\10`), in the order
/// SetupDiEnumDeviceInfo gives them.
#[derive(Clone, Debug, Default)]
struct DeviceSet {
    devices: Vec<String>,
}

crate::state_fields!(DeviceSet { devices });

/// A device information set's handle: its place in the list after this.
const SET_BASE: u32 = 0x5E73_0000;

const ERROR_NO_MORE_ITEMS: u32 = 0x103;
const ERROR_INVALID_USER_BUFFER: u32 = 0x6F8;
/// SETUPAPI's own: a device property that isn't one.
const ERROR_INVALID_REG_PROPERTY: u32 = 0xE000_0209;

/// SetupDiGetClassDevs's flags (DIGCF_*).
const DIGCF_DEFAULT: u32 = 0x01;
const DIGCF_PRESENT: u32 = 0x02;
const DIGCF_ALLCLASSES: u32 = 0x04;
const DIGCF_DEVICEINTERFACE: u32 = 0x10;

/// The size of SP_DEVINFO_DATA: cbSize, ClassGuid, DevInst, Reserved.
const DEVINFO_DATA_SIZE: u32 = 28;

/// The device properties (SPDRP_*) and the values of a device's key
/// under HKLM\Enum that hold them on Windows 9x. Windows 98 SE takes the
/// properties 0 to 12h, and fails the others with
/// ERROR_INVALID_REG_PROPERTY. Those of 0 to 12h not here (SERVICE,
/// PHYSICAL_DEVICE_OBJECT_NAME, the filters, the unused ones) failed
/// with ERROR_INVALID_DATA on the device probed, as a value the key
/// doesn't have does; whether they read a value a key has wasn't shown,
/// nor whether LOCATION_INFORMATION reads the value Set writes (#4633).
const PROPERTIES: &[(u32, &str)] = &[
    (0x00, "DeviceDesc"),
    (0x01, "HardwareID"),
    (0x02, "CompatibleIDs"),
    (0x07, "Class"),
    (0x08, "ClassGUID"),
    (0x09, "Driver"),
    (0x0A, "ConfigFlags"),
    (0x0B, "Mfg"),
    (0x0C, "FriendlyName"),
    (0x0D, "LocationInformation"),
    (0x0F, "Capabilities"),
    (0x10, "UINumber"),
];
/// The last device property Windows 98 SE takes.
const SPDRP_LAST: u32 = 0x12;
const SPDRP_HARDWAREID: u32 = 0x01;
const SPDRP_COMPATIBLEIDS: u32 = 0x02;

/// A device the registry has: its instance id, its class's GUID (the
/// ClassGUID value), and the address of its device node if the
/// configuration manager has one, that is if it is present.
struct Device {
    id: String,
    class: Option<Guid>,
    node: Option<u32>,
}

/// The devices of the registry: each instance key under HKLM\Enum, in
/// the registry's order, the absent ones (with no device node in
/// HKEY_DYN_DATA\Config Manager\Enum naming their key) among them, as
/// Windows 98 SE lists all classes' devices. With `present`, only those
/// with a device node, in the same order. The instance id is the key's
/// path in capitals, as 98 SE gave it for present devices whose keys are
/// in mixed case; its absent devices' keys were all in capitals (#4633).
fn registry_devices(cpu: &mut Cpu, present: bool) -> Vec<Device> {
    use super::registry::{HKEY_DYN_DATA, HKEY_LOCAL_MACHINE, Open};
    let registry = super::registry::get(cpu);
    let mut nodes = Vec::new();
    if let Open::Key(root) = registry.open(HKEY_DYN_DATA, 0)
        && let Some(cm) = registry.find(root, "Config Manager\\Enum")
    {
        for &node in &registry.key(cm).children {
            let address = u32::from_str_radix(&registry.key(node).name, 16).unwrap_or(0);
            if let Some(key) = registry.value(node, "HardWareKey") {
                nodes.push((key.text(), address));
            }
        }
    }
    let mut devices = Vec::new();
    let Open::Key(root) = registry.open(HKEY_LOCAL_MACHINE, 0) else {
        return devices;
    };
    let Some(enum_key) = registry.find(root, "Enum") else {
        return devices;
    };
    for &enumerator in &registry.key(enum_key).children {
        for &device in &registry.key(enumerator).children {
            for &instance in &registry.key(device).children {
                let id = format!(
                    "{}\\{}\\{}",
                    registry.key(enumerator).name,
                    registry.key(device).name,
                    registry.key(instance).name
                )
                .to_ascii_uppercase();
                let class = registry
                    .value(instance, "ClassGUID")
                    .and_then(|v| Guid::parse(&v.text()));
                let node = nodes
                    .iter()
                    .find(|(key, _)| key.eq_ignore_ascii_case(&id))
                    .map(|&(_, address)| address);
                devices.push(Device { id, class, node });
            }
        }
    }
    if present {
        devices.retain(|d| d.node.is_some());
    }
    devices
}

fn device_set(cpu: &mut Cpu, handle: u32) -> Option<&mut DeviceSet> {
    let i = handle.wrapping_sub(SET_BASE) as usize;
    state(cpu).device_sets.get_mut(i)?.as_mut()
}

/// SetupDiGetClassDevsA(class, enumerator, parent, flags): a set of the
/// devices of the class, or of every class with DIGCF_ALLCLASSES, which
/// leaves the class out; of the enumerator, the first part of their
/// instance ids, if one is given; and only those present with
/// DIGCF_PRESENT. INVALID_HANDLE_VALUE with ERROR_INVALID_PARAMETER for
/// no class and no DIGCF_ALLCLASSES, an enumerator given or not, and
/// for DIGCF_DEFAULT. An empty enumerator is none. Windows 98 SE's other
/// flags, DIGCF_PROFILE, 20h, 40h, 80h and 100h, change nothing
/// (fixtures/probe-setupapi-devices).
///
/// With DIGCF_DEVICEINTERFACE the set here is empty. Windows 98 SE gave
/// two devices for every class and none for the System class; what it
/// keys them on wasn't probed (#4628).
fn get_class_devs(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (class, enumerator, flags) = (args[0], args[1], args[3]);
    let all = flags & DIGCF_ALLCLASSES != 0;
    if flags & DIGCF_DEFAULT != 0 || (!all && class == 0) {
        super::set_last_error(cpu, ERROR_INVALID_PARAMETER);
        return Some(INVALID_HANDLE_VALUE);
    }
    let class = if all { None } else { Guid::read(cpu, class) };
    let enumerator = read_text(cpu, enumerator).filter(|e| !e.is_empty());
    let mut devices = registry_devices(cpu, flags & DIGCF_PRESENT != 0);
    if flags & DIGCF_DEVICEINTERFACE != 0 {
        devices.clear();
    }
    let devices = devices
        .into_iter()
        .filter(|d| class.is_none_or(|c| d.class == Some(c)))
        .filter(|d| {
            enumerator.as_ref().is_none_or(|e| {
                d.id.split('\\')
                    .next()
                    .is_some_and(|first| first.eq_ignore_ascii_case(e))
            })
        })
        .map(|d| d.id)
        .collect();
    let set = DeviceSet { devices };
    let sets = &mut state(cpu).device_sets;
    let slot = match sets.iter().position(Option::is_none) {
        Some(i) => {
            sets[i] = Some(set);
            i
        }
        None => {
            sets.push(Some(set));
            sets.len() - 1
        }
    };
    succeed(cpu, SET_BASE + slot as u32)
}

/// SetupDiDestroyDeviceInfoList(set): TRUE, or FALSE with
/// ERROR_INVALID_HANDLE for a handle that isn't a set's, one destroyed
/// already among them.
fn destroy_device_info_list(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let i = args[0].wrapping_sub(SET_BASE) as usize;
    match state(cpu).device_sets.get_mut(i) {
        Some(slot @ Some(_)) => {
            *slot = None;
            succeed(cpu, 1)
        }
        _ => fail(cpu, ERROR_INVALID_HANDLE),
    }
}

/// SetupDiEnumDeviceInfo(set, index, data): the SP_DEVINFO_DATA of the
/// set's device at `index`, or FALSE with ERROR_NO_MORE_ITEMS past the
/// last, ERROR_INVALID_HANDLE for a handle that isn't a set's, and
/// ERROR_INVALID_USER_BUFFER for a cbSize that isn't 28.
///
/// The data holds the class's GUID (zeros for a device without one),
/// the device's DevInst, and a Reserved field, which Windows 98 SE
/// fills for every device, absent ones too: DevInst is its device
/// node's address, the name of its key under HKEY_DYN_DATA\Config
/// Manager\Enum. An absent device's DevInst wasn't probed; here it is
/// the device's number in the set from 1. Reserved holds the set's
/// number and the device's, by which the calls here find the device;
/// data from another set fails with ERROR_INVALID_PARAMETER, as 98 SE's
/// SetupDiGetDeviceInstanceIdA did; Get and Set weren't given it there
/// (#4633).
fn enum_device_info(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (handle, index, data) = (args[0], args[1], args[2]);
    let Some(set) = device_set(cpu, handle) else {
        return fail(cpu, ERROR_INVALID_HANDLE);
    };
    let Some(id) = set.devices.get(index as usize).cloned() else {
        return fail(cpu, ERROR_NO_MORE_ITEMS);
    };
    if cpu.bus.guest_read_32(data) != DEVINFO_DATA_SIZE {
        return fail(cpu, ERROR_INVALID_USER_BUFFER);
    }
    let device = registry_devices(cpu, false)
        .into_iter()
        .find(|d| d.id.eq_ignore_ascii_case(&id));
    let class = device
        .as_ref()
        .and_then(|d| d.class)
        .unwrap_or(Guid([0; 16]));
    cpu.bus.guest_write_bytes(data + 4, &class.0);
    let number = index + 1;
    let node = device.and_then(|d| d.node).unwrap_or(number);
    cpu.bus.guest_write_32(data + 20, node);
    cpu.bus.guest_write_32(data + 24, reserved(handle, index));
    succeed(cpu, 1)
}

/// The instance id of the device that the SP_DEVINFO_DATA at `data`
/// names in the set `handle`, or the error.
fn device_of(cpu: &mut Cpu, handle: u32, data: u32) -> Result<String, u32> {
    if device_set(cpu, handle).is_none() {
        return Err(ERROR_INVALID_HANDLE);
    }
    if data == 0 || cpu.bus.guest_read_32(data) != DEVINFO_DATA_SIZE {
        return Err(ERROR_INVALID_PARAMETER);
    }
    let value = cpu.bus.guest_read_32(data + 24);
    let index = value.wrapping_sub(reserved(handle, 0));
    let set = device_set(cpu, handle).expect("a set");
    (index < 0x1_0000)
        .then(|| set.devices.get(index as usize).cloned())
        .flatten()
        .ok_or(ERROR_INVALID_PARAMETER)
}

/// SP_DEVINFO_DATA's Reserved for the set `handle`'s device `index`: the
/// set's number from 1 in the high half, the device's from 1 in the low.
fn reserved(handle: u32, index: u32) -> u32 {
    (handle.wrapping_sub(SET_BASE).wrapping_add(1) << 16).wrapping_add(index + 1)
}

/// The registry value that holds the device property `property`.
fn property_value(property: u32) -> Option<&'static str> {
    PROPERTIES
        .iter()
        .find(|&&(p, _)| p == property)
        .map(|&(_, name)| name)
}

/// The value of the device `id`'s key under HKLM\Enum named `name`, as
/// (type, data).
fn device_value(cpu: &mut Cpu, id: &str, name: &str) -> Option<(u32, Vec<u8>)> {
    use super::registry::{HKEY_LOCAL_MACHINE, Open};
    let registry = super::registry::get(cpu);
    let Open::Key(root) = registry.open(HKEY_LOCAL_MACHINE, 0) else {
        return None;
    };
    let key = registry.find(root, &format!("Enum\\{id}"))?;
    let value = registry.value(key, name)?;
    Some((value.kind, value.data.clone()))
}

/// SetupDiGetDeviceRegistryPropertyA(set, data, property, type, buffer,
/// size, required): the device's property, from the value of its key
/// under HKLM\Enum that holds it, with that value's type. What Windows
/// 98 SE gives, in fixtures/probe-setupapi-devices, for a value of D
/// bytes:
///
/// - A property that isn't one fails with ERROR_INVALID_REG_PROPERTY; a
///   device without the value with ERROR_INVALID_DATA and the type 0; a
///   cbSize that isn't 28 with ERROR_INVALID_PARAMETER.
/// - A NULL buffer of size 0 asks for the size: TRUE, with the required
///   size; a NULL buffer of another size fails with ERROR_INVALID_DATA.
/// - Most properties take D bytes, the required size: a buffer smaller
///   than that fails with ERROR_INSUFFICIENT_BUFFER.
/// - The hardware and compatible IDs, which Windows 9x keeps as one
///   string with commas between the IDs, come as a list (REG_MULTI_SZ
///   data, with each comma a zero and one more zero at the end) under
///   the value's own type, REG_SZ. The size it asks for is D + 1, but a
///   buffer of D or D + 1 bytes fails with ERROR_INSUFFICIENT_BUFFER and
///   a required size of D + 2, with the list cut to fit and two zeros at
///   the buffer's end; a smaller one fails with the buffer as it was and
///   its own size as the required size. A larger one gets the list, and
///   its own size as the required size.
fn get_device_registry_property(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (handle, data, property, kind_at) = (args[0], args[1], args[2], args[3]);
    let (buffer, size, required) = (args[4], args[5], args[6]);
    let id = match device_of(cpu, handle, data) {
        Ok(id) => id,
        Err(e) => return fail(cpu, e),
    };
    if property > SPDRP_LAST {
        return fail(cpu, ERROR_INVALID_REG_PROPERTY);
    }
    let value = property_value(property).and_then(|name| device_value(cpu, &id, name));
    let Some((kind, bytes)) = value else {
        if kind_at != 0 {
            cpu.bus.guest_write_32(kind_at, 0);
        }
        return fail(cpu, ERROR_INVALID_DATA);
    };
    if buffer == 0 && size != 0 {
        return fail(cpu, ERROR_INVALID_DATA);
    }
    if kind_at != 0 {
        cpu.bus.guest_write_32(kind_at, kind);
    }
    let give_required = |cpu: &mut Cpu, n: u32| {
        if required != 0 {
            cpu.bus.guest_write_32(required, n);
        }
    };
    let d = bytes.len() as u32;
    let list = matches!(property, SPDRP_HARDWAREID | SPDRP_COMPATIBLEIDS);
    if !list {
        give_required(cpu, d);
        if buffer == 0 {
            return succeed(cpu, 1);
        }
        if size < d {
            return fail(cpu, ERROR_INSUFFICIENT_BUFFER);
        }
        cpu.bus.guest_write_bytes(buffer, &bytes);
        return succeed(cpu, 1);
    }
    if buffer == 0 {
        give_required(cpu, d + 1);
        return succeed(cpu, 1);
    }
    if size < d {
        give_required(cpu, size);
        return fail(cpu, ERROR_INSUFFICIENT_BUFFER);
    }
    // The IDs with zeros for the commas, after a zero at the end where
    // the data has none, as a value that SetupDiSetDeviceRegistryProperty
    // wrote has.
    let mut ids = bytes;
    if ids.last() != Some(&0) {
        ids.push(0);
    }
    for b in &mut ids {
        if *b == b',' {
            *b = 0;
        }
    }
    if size <= d + 1 {
        let n = (size as usize).min(ids.len());
        cpu.bus.guest_write_bytes(buffer, &ids[..n]);
        // The last two bytes of the buffer, those of it there are: a
        // buffer under 2 bytes gets here only for an empty value, which
        // the probe didn't have.
        let zeros = size.min(2);
        cpu.bus
            .guest_write_bytes(buffer + size - zeros, &[0, 0][..zeros as usize]);
        give_required(cpu, d + 2);
        return fail(cpu, ERROR_INSUFFICIENT_BUFFER);
    }
    ids.push(0);
    let n = ids.len().min(size as usize);
    cpu.bus.guest_write_bytes(buffer, &ids[..n]);
    give_required(cpu, size);
    succeed(cpu, 1)
}

/// SetupDiSetDeviceRegistryPropertyA(set, data, property, buffer, size):
/// the value of the device's key that holds the property, set. What
/// Windows 98 SE does, in fixtures/probe-setupapi-devices: the
/// configuration flags take the bytes as given, as REG_BINARY; the
/// description, friendly name, manufacturer and location as REG_SZ, the
/// string to its zero for a size at or past it (a smaller size wasn't
/// probed, and cuts the string here: #4633; 1200 bytes were kept
/// whole); the hardware and compatible IDs, given as a list, become the
/// list's first ID with a comma after it and no zero, as REG_MULTI_SZ.
/// SPDRP_SERVICE succeeds, and where it goes wasn't probed: here it is
/// written nowhere (#4633). The class, UI_NUMBER and a property that isn't one
/// fail with ERROR_INVALID_REG_PROPERTY, no data with
/// ERROR_INVALID_DATA, a cbSize that isn't 28 with
/// ERROR_INVALID_PARAMETER, a set that isn't one with
/// ERROR_INVALID_HANDLE. The other properties 3 to 12h weren't set.
fn set_device_registry_property(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    use super::registry::{HKEY_LOCAL_MACHINE, Open, REG_BINARY, REG_SZ};
    const REG_MULTI_SZ: u32 = 7;
    let (handle, data, property, buffer, size) = (args[0], args[1], args[2], args[3], args[4]);
    let id = match device_of(cpu, handle, data) {
        Ok(id) => id,
        Err(e) => return fail(cpu, e),
    };
    const SPDRP_SERVICE: u32 = 0x04;
    let kind = match property {
        0x0A => REG_BINARY,
        0x00 | 0x0B | 0x0C | 0x0D => REG_SZ,
        SPDRP_HARDWAREID | SPDRP_COMPATIBLEIDS => REG_MULTI_SZ,
        SPDRP_SERVICE => 0,
        _ => return fail(cpu, ERROR_INVALID_REG_PROPERTY),
    };
    if buffer == 0 || size == 0 {
        return fail(cpu, ERROR_INVALID_DATA);
    }
    let Some(name) = property_value(property) else {
        return succeed(cpu, 1);
    };
    // A guard against a size that would read the whole address space:
    // no value of a device key is near it.
    let mut bytes = vec![0; size.min(0x1_0000) as usize];
    cpu.bus.guest_read_bytes(buffer, &mut bytes);
    if kind == REG_SZ {
        let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
        bytes.truncate(end);
        bytes.push(0);
    }
    if kind == REG_MULTI_SZ {
        let first = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
        bytes.truncate(first);
        bytes.push(b',');
    }
    let registry = super::registry::get(cpu);
    let Open::Key(root) = registry.open(HKEY_LOCAL_MACHINE, 0) else {
        return fail(cpu, ERROR_INVALID_DATA);
    };
    let Some(key) = registry.find(root, &format!("Enum\\{id}")) else {
        return fail(cpu, ERROR_INVALID_DATA);
    };
    registry.set_value(key, name, kind, bytes);
    succeed(cpu, 1)
}

/// SetupDiGetDeviceInstanceIdA(set, data, buffer, size, required): the
/// device's instance id, the path of its key under HKLM\Enum, with its
/// size and zero at `required`. As Windows 98 SE gives it
/// (fixtures/probe-setupapi-devices), a NULL buffer or one too small
/// fails with ERROR_INSUFFICIENT_BUFFER, the buffer as it was and the
/// size given, and a cbSize that isn't 28 with ERROR_INVALID_PARAMETER.
fn get_device_instance_id(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (handle, data, buffer, size, required) = (args[0], args[1], args[2], args[3], args[4]);
    let id = match device_of(cpu, handle, data) {
        Ok(id) => id,
        Err(e) => return fail(cpu, e),
    };
    let mut bytes = crate::dosstr::to_bytes(&id);
    bytes.push(0);
    if required != 0 {
        cpu.bus.guest_write_32(required, bytes.len() as u32);
    }
    if buffer == 0 || (size as usize) < bytes.len() {
        return fail(cpu, ERROR_INSUFFICIENT_BUFFER);
    }
    cpu.bus.guest_write_bytes(buffer, &bytes);
    succeed(cpu, 1)
}
