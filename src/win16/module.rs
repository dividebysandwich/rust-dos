//! Loading NE modules into the Win16 process, as Windows 3.1's KERNEL
//! does: each segment a block of the global heap with its selector, the
//! modules it imports from loaded first, its relocations written, and the
//! prologues of its exported functions patched to load their data
//! segment. The module database (its handle's block) is a copy of the
//! file's header and resident tables.
//!
//! The module database has the layout of Windows' (KRNL386's) in-memory
//! header: the segment table's entries are ten bytes, the segment's
//! handle after the file's eight, offset 8 has the automatic data
//! segment's entry, offset 0Ah the file's OFSTRUCT, and the module
//! references are the modules' handles.
//!
//! A module that loads its own segments (the header's SELFLOAD flag, as
//! compressed ones do) has its first segment loaded and relocated as any
//! other, and its own loader loads the rest before its entry point runs
//! (`boot`): KERNEL writes the addresses of its MyAlloc, EntryAddrProc
//! and SetOwner into the loader's table at the start of that segment,
//! calls its BootApp with the module and the open file, then its
//! LoadAppSeg for each segment BootApp didn't load. The loader writes
//! the segments' handles into the module database. A library's loader
//! runs before its entry point, and before the loader of a module that
//! imports from it, whose imports get their addresses then. A program's
//! runs when its task first runs, which then starts at its entry point
//! with the stack and automatic data segment the loader allocated
//! (`task::boot_program`).
//!
//! The relocations, the prologues and the self-loading are ported from
//! Wine's krnl386 ne_segment.c and ne_module.c (LGPL 2.1 or later,
//! copyright 1993 Robert J. Amstadt, 1995 Alexandre Julliard).

use super::{Module16, Segment16, builtin, global, ldt};
use crate::cpu::Cpu;
use crate::dpmi::Context;
use crate::win32::memory::{PAGE, SHARED, SYSTEM, USER};
use crate::win32::registry::{self, Open};
use rust_dos_ne as ne;

/// A module's segment's selector, and the entry points' addresses: a
/// constant's selector.
pub const CONSTANT_SEL: u16 = 0xFFFF;

/// The loader's errors LoadLibrary returns, below 32: the file (or one
/// it imports from) wasn't found, or isn't a Windows module it can load.
pub const ERROR_FILE_NOT_FOUND: u32 = 2;
const ERROR_NOT_ENOUGH_MEMORY: u32 = 8;
pub const ERROR_BAD_FORMAT: u32 = 11;

/// Why a module didn't load: the error LoadLibrary returns for it, and
/// the message to log or show.
#[derive(Clone, Debug)]
pub struct LoadError {
    pub code: u32,
    pub message: String,
}

impl LoadError {
    fn new(code: u32, message: String) -> LoadError {
        LoadError { code, message }
    }
}

impl From<LoadError> for String {
    fn from(e: LoadError) -> String {
        e.message
    }
}

/// LoadLibrary and LoadModule with a null parameter block. A Win32
/// client task has no executable of its own. On Windows 98 SE it
/// searches beside the caller for both the DLL and its imports. It
/// takes the requested file name literally, even without an extension.
/// Its imports still name modules (fixtures/probe-win16-client-dir).
pub(super) fn load_library(
    cpu: &mut Cpu,
    name: &str,
    inits: &mut Vec<usize>,
) -> Result<usize, LoadError> {
    let pid = super::flat::served_pid(cpu);
    if pid == cpu.bus.win32.win16.pid {
        return load(cpu, name, &task_dir(cpu), inits);
    }
    let dir = cpu
        .bus
        .win32
        .processes
        .iter()
        .find(|p| p.id == pid)
        .and_then(|p| p.modules.first())
        .map(|m| crate::win32::loader::directory_of(&m.path))
        .unwrap_or_default();
    load_named(cpu, name, &dir, inits, true)
}

/// Load the module `name` (a module name, or a file's name or path) for
/// a task whose executable is in the directory `dir` (`find_file`): one
/// loaded already, a system module, or the file found where Windows
/// looks. The module and every module it imports from, directly or
/// through others, then count one user more (`add_user`), as KERNEL's
/// LoadModule calls IncExeUsage once, after the imports of all levels
/// are loaded (Pietrek, Windows Internals, LMImports). The imports
/// themselves count nothing, so DLLs that import each other go when
/// the last program that loaded them frees them. A load that fails
/// takes away the modules it loaded. Its place in `State::modules`, and
/// the libraries loaded with it whose entry points are yet to run, in
/// the order they are to run in.
pub fn load(
    cpu: &mut Cpu,
    name: &str,
    dir: &str,
    inits: &mut Vec<usize>,
) -> Result<usize, LoadError> {
    load_named(cpu, name, dir, inits, false)
}

fn load_named(
    cpu: &mut Cpu,
    name: &str,
    dir: &str,
    inits: &mut Vec<usize>,
    literal: bool,
) -> Result<usize, LoadError> {
    let before = cpu.bus.win32.win16.modules.len();
    match find_or_load(cpu, name, dir, inits, literal) {
        Ok(index) => {
            let handle = cpu.bus.win32.win16.modules[index].handle;
            add_user(cpu, handle);
            Ok(index)
        }
        Err(e) => {
            // The modules loaded for it, which no one uses: the newest
            // are last.
            while cpu.bus.win32.win16.modules.len() > before {
                unload(cpu, cpu.bus.win32.win16.modules.len() - 1);
            }
            inits.retain(|&i| i < before);
            Err(e)
        }
    }
}

/// `load` without the count: the module `name`, loaded already or now,
/// with the modules it imports from.
fn find_or_load(
    cpu: &mut Cpu,
    name: &str,
    dir: &str,
    inits: &mut Vec<usize>,
    literal: bool,
) -> Result<usize, LoadError> {
    let file_name = name.rsplit(['\\', '/', ':']).next().unwrap_or(name);
    let (loaded, builtin) = find_loaded(cpu, name);
    if let Some(i) = loaded {
        return Ok(i);
    }
    // The built-in DISPDIB supplies the raw VGA calls. Keep the existing
    // search for a native DLL, which can also display supplied bitmaps.
    // A program's own OLESVR has the conversation with clients that the
    // built-in one lacks. It is taken wherever `search_paths` finds it,
    // the system folder included, where Windows has its own.
    let own_first = |i: usize| ["DISPDIB", "OLESVR"].contains(&builtin::MODULES[i].name);
    let file = if builtin.is_none_or(own_first) {
        let expanded = (!literal).then(|| with_extension(name, "DLL"));
        find_file(cpu, expanded.as_deref().unwrap_or(name), dir, builtin)
    } else {
        None
    };
    if let Some(index) = builtin.filter(|_| file.is_none()) {
        let image = builtin::image(cpu, index);
        let path = format!(
            "{}\\{}",
            crate::win32::loader::SYSTEM_DIR,
            builtin::MODULES[index].file
        );
        return load_file(cpu, image, &path, Some(index as u16), dir, inits);
    }
    let Some((path, file)) = file else {
        return Err(LoadError::new(
            ERROR_FILE_NOT_FOUND,
            format!("{} can't be found.", file_name),
        ));
    };
    // A copy of a system module's file, under any name, is that module:
    // its code is stubs of the built-in functions, which only the
    // built-in module may run.
    if let Some(index) = builtin::of_file(&file) {
        return load(cpu, builtin::MODULES[index].file, dir, inits);
    }
    let loaded = load_file(cpu, file, &path, None, dir, inits)?;
    remember_known(cpu, loaded);
    Ok(loaded)
}

/// The loaded module that `name` (a module name, or a file's name or
/// path) names, and the system module it names, if it names one.
fn find_loaded(cpu: &Cpu, name: &str) -> (Option<usize>, Option<usize>) {
    let file_name = name.rsplit(['\\', '/', ':']).next().unwrap_or(name);
    let module_name = file_name
        .split('.')
        .next()
        .unwrap_or(file_name)
        .to_ascii_uppercase();
    let has_path = name.contains(['\\', '/', ':']);
    // A system module is found by its file's name too, which may differ
    // from its module's (KRNL386.EXE is KERNEL), as Windows finds it. A
    // path names it in the system directory, where its file is
    // (win32/dll_files.rs); one elsewhere names a file of the program's.
    let builtin = builtin::find(file_name).filter(|_| !has_path || in_system_dir(cpu, name));
    let module_name = builtin.map_or(module_name, |i| {
        builtin::MODULES[i].name.to_ascii_uppercase()
    });
    let by_file = |m: &Module16| file_name.contains('.') && loaded_from(m, file_name);
    // A loaded module is found by the name of the file asked for, with
    // or without a path, as Windows 98 SE's KERNEL finds it
    // (fixtures/probe-win16-gdi-bitmap): the base name of a loaded
    // module's file, its extension included, or the base name without its
    // extension as a module name. The name inside the file asked for is
    // never compared, so another file whose module has a loaded module's
    // name loads as a module of its own.
    // Sierra's setup copies itself to _SETUP.EXE and its resources to
    // SETUPL.DLL, whose modules are all named SETUP, and runs the copy
    // while it waits for it to end.
    let loaded = cpu
        .bus
        .win32
        .win16
        .modules
        .iter()
        .position(|m| m.name == module_name || by_file(m));
    (loaded, builtin)
}

/// What LoadModule gives for the program `path` when its module is
/// loaded already without a data segment for each instance (the module
/// flags have no MULTIPLEDATA): the module counts one user more
/// (`add_user`), and its instance is given, with no task started.
/// KRNL386's LoadModule starts a task of a loaded program only when the
/// program is MULTIPLEDATA, so a SINGLEDATA program, which has one
/// automatic data segment, runs once at most; a second WinExec of it
/// gets the running copy's instance. (Windows 98 SE's KRNL386.EXE: its
/// code for a module that is loaded already tests bit 1 of ne_flags, and
/// without it calls IncExeUsage and returns MyGetInstance, which is the
/// segment table's DGROUP entry for a SINGLEDATA module and the module's
/// handle for one without automatic data.) None when the module isn't
/// loaded or is MULTIPLEDATA, which `task::create_task` loads or starts
/// as a new task, and for a library or a system module, which
/// `loaded_library` takes.
pub fn loaded_single_instance(cpu: &mut Cpu, path: &str) -> Option<u16> {
    let index = find_loaded(cpu, path).0?;
    let m = &cpu.bus.win32.win16.modules[index];
    // The built-in KERNEL, USER and GDI are programs by their flags, but
    // Windows 98's KRNL386.EXE, USER.EXE and GDI.EXE are libraries (flags
    // 8301h).
    if m.flags & (ne::LIBMODULE | ne::MULTIPLEDATA) != 0 || m.builtin.is_some() {
        return None;
    }
    let handle = m.handle;
    let instance = if m.flags & ne::SINGLEDATA != 0 {
        instance_of(cpu, index)
    } else {
        handle
    };
    add_user(cpu, handle);
    Some(instance)
}

/// What LoadModule and WinExec give for the library or system module
/// `name` that is loaded already: its module counts one user more
/// (`add_user`), and its instance is given, the handle of its data
/// segment, with no task started, as Windows 98 SE and Windows for
/// Workgroups 3.11 do (fixtures/probe-win16-gdi-bitmap), whatever file
/// the name's folder and extension are of. GDI's segment then has its
/// bitmaps (`gdi_heap::fill_gdi`). None when no library is loaded by that
/// name.
pub fn loaded_library(cpu: &mut Cpu, name: &str) -> Option<u16> {
    let index = find_loaded(cpu, name).0?;
    let m = &cpu.bus.win32.win16.modules[index];
    if m.flags & ne::LIBMODULE == 0 && m.builtin.is_none() {
        return None;
    }
    let (handle, dgroup) = (m.handle, m.dgroup);
    // A state saved by a build whose GDI had no data segment: a program
    // that got its module's handle would look for its bitmaps there.
    if m.builtin.is_some() && m.name == "GDI" && dgroup == 0 {
        return None;
    }
    add_user(cpu, handle);
    crate::win32::shims::win31::gdi_heap::reached(cpu, dgroup);
    Some(instance_of(cpu, index))
}

/// Where Windows 95 and 98 keep the 16-bit DLLs they look for in the
/// system directory first: one value for each, named after its file
/// ("COMMCTRL.DLL"). The data can be anything; Windows writes the file's
/// name (Microsoft's articles Q141969 and Q149430).
const KNOWN16DLLS: &str = "System\\CurrentControlSet\\Control\\SessionManager\\Known16DLLs";

/// Whether the file `name` is one of Known16DLLs: whether the key has a
/// value of that name, whatever its type and data.
fn is_known(cpu: &mut Cpu, name: &str) -> bool {
    registry::has_value(cpu, registry::HKEY_LOCAL_MACHINE, KNOWN16DLLS, name)
}

/// A DLL that was loaded from the system directory becomes one of
/// Known16DLLs, as Windows 95 makes it (Q141969, Q149430): from then on
/// it is looked for there first, whatever directory a program has a
/// copy of it in, and the value stays when the file is moved away.
fn remember_known(cpu: &mut Cpu, index: usize) {
    let m = &cpu.bus.win32.win16.modules[index];
    if m.flags & ne::LIBMODULE == 0 {
        return;
    }
    let dir = crate::win32::loader::directory_of(&m.path);
    if !dir.eq_ignore_ascii_case(crate::win32::loader::SYSTEM_DIR) {
        return;
    }
    let file = file_name_of(&m.path).to_ascii_uppercase();
    if is_known(cpu, &file) {
        return;
    }
    let reg = registry::get(cpu);
    let Open::Key(root) = reg.open(registry::HKEY_LOCAL_MACHINE, 0) else {
        return;
    };
    let (key, _) = reg.create(root, KNOWN16DLLS);
    let mut data = file.clone().into_bytes();
    data.push(0);
    reg.set_value(key, &file, registry::REG_SZ, data);
}

/// Whether the path `name` is of a file in the system directory.
fn in_system_dir(cpu: &Cpu, name: &str) -> bool {
    cpu.bus
        .disk
        .qualify_path(name.trim_end_matches(' '))
        .is_some_and(|path| {
            crate::win32::loader::directory_of(&path)
                .eq_ignore_ascii_case(crate::win32::loader::SYSTEM_DIR)
        })
}

/// The name of the file at `path`, without its drive and directory.
pub(super) fn file_name_of(path: &str) -> &str {
    path.rsplit(['\\', '/', ':']).next().unwrap_or(path)
}

/// Whether the module `m` was loaded from a file named `file` (with no
/// directory), in any case, as KERNEL compares a name with the file in a
/// module's OFSTRUCT. An empty name, as of a path that ends in a
/// backslash, names no file.
pub(super) fn loaded_from(m: &Module16, file: &str) -> bool {
    !file.is_empty() && file_name_of(&m.path).eq_ignore_ascii_case(file)
}

/// The directory of the running task's program: where the libraries it
/// loads and the programs it starts are looked for after the system
/// directory.
pub(super) fn task_dir(cpu: &Cpu) -> String {
    let Some(t) = super::current_task(cpu) else {
        return String::new();
    };
    let handle = cpu.bus.win32.win16.tasks[t].module;
    super::module_index(cpu, handle)
        .map(|i| crate::win32::loader::directory_of(&cpu.bus.win32.win16.modules[i].path))
        .unwrap_or_default()
}

/// The paths where Windows 3.1's LoadLibrary and LoadModule look for the
/// file `name`, in order: the name itself if it has a directory, else
/// the current directory, the Windows directory, the system directory,
/// the directory of the current task's executable (`dir`), then the
/// directories of PATH. For a file of Known16DLLs, Windows 95 and 98
/// look in the system directory, the Windows directory, the current
/// directory, the task's directory and PATH (Q141969).
fn search_paths(cpu: &mut Cpu, name: &str, dir: &str) -> Vec<String> {
    if name.contains(['\\', '/', ':']) {
        return vec![name.to_string()];
    }
    let (windows, system) = (
        crate::win32::loader::WINDOWS_DIR,
        crate::win32::loader::SYSTEM_DIR,
    );
    let cwd = crate::win32::kernel32::current_directory(cpu, cpu.bus.disk.get_current_drive());
    let order = if is_known(cpu, name) {
        [system, windows, cwd.as_str(), dir]
    } else {
        [cwd.as_str(), windows, system, dir]
    };
    let mut paths: Vec<String> = order
        .into_iter()
        .filter(|d| !d.is_empty())
        .map(|d| join(d, name))
        .collect();
    if let Some(path) = crate::win32::running(cpu).and_then(|p| {
        p.environment
            .iter()
            .find_map(|v| v.strip_prefix("PATH=").map(str::to_string))
    }) {
        for d in path.split(';').filter(|d| !d.is_empty()) {
            paths.push(join(d, name));
        }
    }
    paths
}

/// `name` with the extension `ext` added if its file name has none, as
/// for ".DLL" on imported module names and ".EXE" on program names.
fn with_extension(name: &str, ext: &str) -> String {
    if file_name_of(name).contains('.') {
        name.to_string()
    } else {
        format!("{}.{}", name, ext)
    }
}

/// The library `name` and its path, found where LoadLibrary looks for it
/// (`search_paths`).
/// Only an NE file is taken. Skip the built-in file `fallback` during
/// this search, so its SYSTEM entry does not hide a native DLL.
fn find_file(
    cpu: &mut Cpu,
    name: &str,
    dir: &str,
    fallback: Option<usize>,
) -> Option<(String, Vec<u8>)> {
    search_paths(cpu, name, dir).into_iter().find_map(|path| {
        let file = cpu.peek_program_file(&path)?;
        if !ne::is_ne(&file) {
            // Passed over once its headers show it isn't an NE file: only
            // they are read.
            cpu.charge_program_read(&path, crate::diskio::headers_len(&file) as u32);
            return None;
        }
        cpu.charge_program_read(&path, crate::diskio::program_image_len(&file, true) as u32);
        (!fallback.is_some_and(|i| builtin::of_file(&file) == Some(i)))
            .then(|| (path, file.to_vec()))
    })
}

/// The program `name` that LoadModule, WinExec or DOS's EXEC starts, and
/// its path: the first file found where LoadModule looks for it
/// (`search_paths`, with the running task's directory), with ".EXE"
/// added to a name without an extension. It can be a Windows 3.1
/// program, a Win32 one or a DOS one. Microsoft Setup's bootstrapper
/// starts `_MSTEST` by that name alone, and finds it beside itself on the
/// CD through the task's directory.
pub(super) fn find_program(cpu: &mut Cpu, name: &str) -> Option<(String, crate::memfs::Bytes)> {
    let name = with_extension(name, "EXE");
    let dir = task_dir(cpu);
    search_paths(cpu, &name, &dir).into_iter().find_map(|path| {
        // Its headers show what it is: what loads it reads the rest
        // (`load`, CreateProcess, the DOS machine's EXEC).
        let file = cpu.peek_program_file(&path)?;
        cpu.charge_program_read(&path, crate::diskio::headers_len(&file) as u32);
        Some((path, file))
    })
}

fn join(dir: &str, file: &str) -> String {
    if dir.ends_with('\\') {
        format!("{}{}", dir, file)
    } else {
        format!("{}\\{}", dir, file)
    }
}

/// Load the NE file `file` from `path` (a system module's image, for
/// `builtin`), for a task whose executable is in the directory `dir`.
/// The modules it imports from are looked for as `find_file` does, with
/// `dir` as the task's directory; a program's own imports with its own
/// directory, as it is the task they are loaded for. It counts no user
/// (`load` adds one); a load that fails leaves the modules it made to
/// `load` to take away.
fn load_file(
    cpu: &mut Cpu,
    file: Vec<u8>,
    path: &str,
    builtin: Option<u16>,
    dir: &str,
    inits: &mut Vec<usize>,
) -> Result<usize, LoadError> {
    let file_name = path
        .rsplit(['\\', '/', ':'])
        .next()
        .unwrap_or(path)
        .to_string();
    let bad = |message: String| LoadError::new(ERROR_BAD_FORMAT, message);
    let parsed = ne::Module::parse(&file)
        .map_err(|e| bad(format!("{} can't be loaded: {}.", file_name, e)))?;
    if parsed.flags & ne::LINKERROR != 0 {
        return Err(bad(format!("{} has errors the linker found.", file_name)));
    }
    if parsed.target_os == ne::OS_OS2 {
        return Err(bad(format!("{} is an OS/2 program.", file_name)));
    }
    let self_loading = parsed.flags & ne::SELFLOAD != 0;
    // WinExec gives 8 for a program whose data, stack and heap don't fit
    // into a segment on Windows 98 (fixtures/probe-win16-self-loading).
    // What it does with one that loads its own segments isn't known: such
    // a program is left to its loader.
    if is_program(&parsed) && !self_loading && !dgroup_fits(&parsed) {
        return Err(LoadError::new(
            ERROR_NOT_ENOUGH_MEMORY,
            format!(
                "{} needs more memory for its data, stack and heap than a segment has.",
                file_name
            ),
        ));
    }
    if self_loading && parsed.segments.first().is_none_or(|s| s.offset == 0) {
        return Err(bad(format!("{} has no loader segment.", file_name)));
    }
    // A segment flagged 32-bit (`ne::SEG_32BIT`) loads as a 16-bit one,
    // as Windows 3.1 and 95 load it. The programs that have one, such as
    // Metal Marines, set the D bit of its selector themselves with DPMI
    // functions 000Bh and 000Ch.
    let name = parsed.name().to_ascii_uppercase();
    // The game fixes that patch the program's code segments as they load
    // (`game_fixes::Kind::Win16ProgramAtLoad`).
    let mut fixes = if builtin.is_none() && cpu.bus.game_fixes {
        let bus = &cpu.bus;
        crate::game_fixes::win16_fixes(path, file.len(), |fix| bus.game_fix_enabled(fix))
    } else {
        Vec::new()
    };
    // Every segment's pieces are checked before any segment is patched.
    fixes.retain(|&(fix, patches)| {
        let contents = |n: u8| {
            let seg = parsed.segments.get(n.checked_sub(1)? as usize)?;
            if self_loading && n > 1 {
                return None;
            }
            Some((seg.contents(&file).ok()?, seg.size()))
        };
        let Some(n) = crate::game_fixes::win16_unshipped(patches, contents) else {
            return true;
        };
        cpu.bus.log_string(&format!(
            "[game fix] {}: {} ({}): {} not patched: segment {}'s code isn't the game's",
            fix.name, fix.game, fix.reason, path, n
        ));
        false
    });

    // The module database.
    let database = database(&parsed, path);
    let db = global::alloc(
        cpu,
        global::GMEM_ZEROINIT,
        database.len() as u32 + 0x40,
        0,
        false,
    );
    if db == 0 {
        return Err(out_of_memory(&file_name));
    }
    if let Some(a) = global::get(cpu, db) {
        super::poke(cpu, a.base, &database);
    }
    set_owner(cpu, db, db);

    // The segments' blocks.
    let mut segments = Vec::new();
    for (i, seg) in parsed.segments.iter().enumerate() {
        // A self-loading module's loader allocates its other segments.
        if self_loading && i > 0 {
            segments.push(Segment16 {
                flags: seg.flags,
                ..Segment16::default()
            });
            continue;
        }
        let mut size = seg.size();
        for (_, patches) in &fixes {
            let added = crate::game_fixes::win16_added(patches, i as u8 + 1, seg.size());
            size = (size + added).min(0x1_0000);
        }
        if parsed.auto_data as usize == i + 1 {
            let extra = dgroup_size(&parsed) - seg.size();
            size = (size + extra).min(0x1_0000);
        }
        let handle = if builtin.is_some() && !seg.is_data() {
            builtin_segment(cpu, size, db)
        } else {
            let mut flags = global::GMEM_ZEROINIT;
            if seg.flags & ne::SEG_MOVEABLE != 0 {
                flags |= global::GMEM_MOVEABLE;
            }
            if seg.flags & ne::SEG_DISCARDABLE != 0 {
                flags |= global::GMEM_DISCARDABLE;
            }
            Some(global::alloc(cpu, flags, size, db, !seg.is_data())).filter(|&h| h != 0)
        };
        let Some(handle) = handle else {
            free_segments(cpu, &segments);
            global::free(cpu, db);
            return Err(out_of_memory(&file_name));
        };
        segments.push(Segment16 {
            handle,
            selector: global::handle_to_sel(handle),
            size,
            flags: seg.flags,
        });
    }
    let dgroup = match parsed.auto_data {
        0 => 0,
        n => segments.get(n as usize - 1).map_or(0, |s| s.handle),
    };
    let index = cpu.bus.win32.win16.modules.len();
    cpu.bus.win32.win16.modules.push(Module16 {
        name: name.clone(),
        path: path.to_string(),
        handle: db,
        file: if builtin.is_some() {
            Vec::new()
        } else {
            file.clone()
        },
        segments: segments.clone(),
        dgroup,
        refs: 0,
        builtin,
        resources32: 0,
        image32: None,
        deps: Vec::new(),
        flags: parsed.flags & !EXITING,
        expected_version: parsed.expected_version,
        loaded: Vec::new(),
        unbooted: self_loading,
        older: None,
    });

    // The modules it imports from.
    let dir = if parsed.is_dll() {
        dir.to_string()
    } else {
        crate::win32::loader::directory_of(path)
    };
    let mut deps = Vec::new();
    for dep in &parsed.module_refs {
        match find_or_load(cpu, dep, &dir, inits, false) {
            Ok(i) => deps.push(cpu.bus.win32.win16.modules[i].handle),
            Err(e) => {
                let message = format!("{} needs {}: {}", file_name, dep, e.message);
                return Err(LoadError::new(e.code, message));
            }
        }
    }
    cpu.bus.win32.win16.modules[index].deps = deps.clone();
    write_tables(cpu, db, &parsed, &segments, &deps);

    // The segments' contents, relocated: the loader segment alone of a
    // self-loading module.
    let dgroup_sel = match parsed.auto_data {
        0 => 0,
        n => segments.get(n as usize - 1).map_or(0, |s| s.selector),
    };
    for (i, seg) in parsed.segments.iter().enumerate() {
        if self_loading && i > 0 {
            break;
        }
        let mut bytes = match seg.contents(&file) {
            Ok(bytes) => bytes,
            Err(e) => {
                // Iterated records that run past the data or expand past
                // 64 KB: the segment stays zeroed, and the log says why.
                cpu.bus.log_string(&format!(
                    "[W16] {}: segment {} not loaded: {}",
                    name,
                    i + 1,
                    e
                ));
                continue;
            }
        };
        bytes.resize((segments[i].size as usize).max(bytes.len()), 0);
        let relocations = seg.relocations(&file).unwrap_or_default();
        relocate(
            cpu,
            &parsed,
            &segments,
            &deps,
            &mut bytes,
            &relocations,
            index,
            None,
        );
        if !seg.is_data() {
            patch_prologues(&parsed, i as u8 + 1, &mut bytes, dgroup_sel);
        }
        for (fix, patches) in &fixes {
            let selector = |n: u8| Some(segments.get(n.checked_sub(1)? as usize)?.selector);
            // A function of a module the program imports from, as its
            // relocations get it.
            let import = |module: &str, ordinal: u16| {
                let i = parsed
                    .module_refs
                    .iter()
                    .position(|m| m.eq_ignore_ascii_case(module))?;
                Some(entry_point(cpu, *deps.get(i)?, ordinal)).filter(|&a| a != 0)
            };
            let patched = crate::game_fixes::patch_win16_segment(
                patches,
                i as u8 + 1,
                seg.size(),
                &mut bytes,
                selector,
                import,
            );
            if let Some(patched) = patched {
                let what = if patched {
                    cpu.bus.game_fix_applied(fix.name);
                    "patched as it loads"
                } else {
                    "not patched: its code isn't the game's"
                };
                cpu.bus.log_string(&format!(
                    "[game fix] {}: {} ({}): {} segment {} {}",
                    fix.name,
                    fix.game,
                    fix.reason,
                    path,
                    i + 1,
                    what
                ));
            }
        }
        if let Some(a) = global::get(cpu, segments[i].handle) {
            bytes.truncate(a.size as usize);
            super::poke(cpu, a.base, &bytes);
        }
    }
    if self_loading {
        fill_loader_table(cpu, segments[0].selector);
    }
    if builtin.is_some_and(|i| builtin::MODULES[i as usize].name == "KERNEL") {
        super::thhook::init(cpu, db);
    }
    if parsed.is_dll() && builtin.is_none() {
        inits.push(index);
    }
    cpu.bus.log_string(&format!(
        "[W16] Loaded {} ({}), {} segments, module {:04X}",
        name,
        path,
        segments.len(),
        db
    ));
    Ok(index)
}

fn out_of_memory(name: &str) -> LoadError {
    let message = format!("There isn't enough memory to load {}.", name);
    LoadError::new(ERROR_BAD_FORMAT, message)
}

/// The handle 16-bit code gets for the module at `index`, which
/// LoadLibrary returns: a library's instance, or the module's handle.
pub fn instance_of(cpu: &Cpu, index: usize) -> u16 {
    let m = &cpu.bus.win32.win16.modules[index];
    if m.dgroup != 0 { m.dgroup } else { m.handle }
}

/// The block of a system module's code segment: whole pages of their
/// own, whose physical pages are the process's stubs'.
fn builtin_segment(cpu: &mut Cpu, size: u32, owner: u16) -> Option<u16> {
    let len = size.max(1).next_multiple_of(PAGE);
    let pid = cpu.bus.win32.win16.pid;
    let base = super::with_win16(cpu, pid, |p, bus| {
        let base = p.memory.reserve(None, len, SHARED, SYSTEM)?;
        p.memory.commit(bus, base, len, USER)?;
        for page in (base..base + len).step_by(PAGE as usize) {
            let phys = p.memory.translate(bus, page)?;
            p.stub_pages.push(phys >> 12);
        }
        Some(base)
    })??;
    global::create_block(cpu, global::GMEM_FIXED, base, size, owner, true, true)
}

fn free_segments(cpu: &mut Cpu, segments: &[Segment16]) {
    for s in segments {
        global::free(cpu, s.handle);
    }
}

/// Set the owner of the block `handle`, a module or a task that has it as
/// one it allocated. `global::give` is FarSetOwner's.
pub(super) fn set_owner(cpu: &mut Cpu, handle: u16, owner: u16) {
    let sel = global::handle_to_sel(handle);
    if let Some(a) = cpu.bus.win32.win16.arena.get_mut(&ldt::index(sel)) {
        a.owner = owner;
        *a.owner_given = false;
    }
}

/// The address of the entry point `ordinal` of the module whose handle is
/// `module`: a 16:16 address, a constant's value as offset with selector
/// FFFFh; 0 if it has none.
pub fn entry_point(cpu: &Cpu, module: u16, ordinal: u16) -> u32 {
    let Some(index) = super::module_index(cpu, module) else {
        return 0;
    };
    let m = &cpu.bus.win32.win16.modules[index];
    if let Some(b) = m.builtin {
        let apis = builtin::MODULES[b as usize].apis;
        let Some(i) = apis
            .iter()
            .position(|a| a.ordinal == ordinal && ordinal != 0)
        else {
            return 0;
        };
        // An entry that the module's code segment, from an older table,
        // has no stub for: the build that made it didn't have the entry,
        // so the module doesn't export it, and its program finds it
        // missing. That goes for a constant and a variable as for a
        // function, since every entry of the table has a stub's place.
        let Some(offset) = builtin::stub_offset(m, i) else {
            return 0;
        };
        return match apis[i].run {
            builtin::Run::Value(f) => (CONSTANT_SEL as u32) << 16 | f(cpu) as u32,
            // A variable the module's data segment holds. KERNEL's code
            // segment has room for stubs past its own, so in a state
            // saved since #1599 a variable appended later still has a
            // stub's place, but the data segment the older build made
            // has no room for it, or the module has none.
            builtin::Run::Data(bytes) => {
                let offset = builtin::data_offset(builtin::MODULES[b as usize], i);
                match m.segments.get(1) {
                    Some(s) if offset as u32 + bytes.len() as u32 <= s.size => {
                        ((s.selector as u32) << 16) | offset as u32
                    }
                    _ => 0,
                }
            }
            _ => {
                let sel = m.segments.first().map_or(0, |s| s.selector);
                ((sel as u32) << 16) | offset as u32
            }
        };
    }
    let parsed = match parsed_of(cpu, m) {
        Some(p) => p,
        None => return 0,
    };
    match parsed.entry(ordinal) {
        Some(ne::Entry::Code {
            segment, offset, ..
        }) => match segment_selector(cpu, m, segment) {
            Some(sel) => (sel as u32) << 16 | offset as u32,
            None => 0,
        },
        Some(ne::Entry::Constant { value, .. }) => (CONSTANT_SEL as u32) << 16 | value as u32,
        _ => 0,
    }
}

/// EntryAddrProc's answer, which a self-loading module's loader
/// relocates its segments with (`fill_loader_table`): `entry_point`, or
/// for an ordinal of a system module that the built-in one lacks, the
/// stub a relocation to it gets (`relocate`), which ends the program if
/// it is called. Windows' own modules have those ordinals, and a loader
/// that gets 0 for one fails to load the segment, as GeoSafari's does.
pub fn loader_entry_point(cpu: &mut Cpu, module: u16, ordinal: u16) -> u32 {
    let a = entry_point(cpu, module, ordinal);
    let builtin = super::module_index(cpu, module)
        .is_some_and(|i| cpu.bus.win32.win16.modules[i].builtin.is_some());
    if a == 0 && builtin && ordinal != 0 {
        return unresolved(cpu, module, &format!("#{}", ordinal));
    }
    a
}

/// The ordinal of the entry point named `name` of the module `module`.
pub fn ordinal_of(cpu: &Cpu, module: u16, name: &str) -> Option<u16> {
    let index = super::module_index(cpu, module)?;
    let m = &cpu.bus.win32.win16.modules[index];
    if let Some(b) = m.builtin {
        return builtin::MODULES[b as usize]
            .apis
            .iter()
            .find(|a| a.ordinal != 0 && a.name.eq_ignore_ascii_case(name))
            .map(|a| a.ordinal);
    }
    let parsed = parsed_of(cpu, m)?;
    parsed
        .resident_names
        .iter()
        .chain(&parsed.nonresident_names)
        .skip(1)
        .find(|(n, o)| *o != 0 && n.eq_ignore_ascii_case(name))
        .map(|(_, o)| *o)
}

/// The module's header and tables: its file's, or a system module's
/// image's, built again.
pub fn parsed_of(cpu: &Cpu, m: &Module16) -> Option<ne::Module> {
    match m.builtin {
        Some(b) => ne::Module::parse(&builtin::image(cpu, b as usize)).ok(),
        None => ne::Module::parse(&m.file).ok(),
    }
}

/// The W32 section's version that saves `Loaders`.
pub const LOADERS_SAVED: u16 = 225;

/// What the loaders of self-loading modules leave for later.
#[derive(Clone, Debug, Default)]
pub struct Loaders {
    /// The modules whose loader has started and not ended.
    running: Vec<u16>,
    /// The modules with imports still as their file has them (`relocate`),
    /// each with the library whose loader they wait for.
    waiting: Vec<(u16, u16)>,
}

crate::state_fields!(Loaders { running, waiting });

/// Write the relocations `relocations` of a segment, whose bytes are
/// `bytes`, of the module `parsed` (whose segments are `segments` and
/// whose imports `deps`). The imports from a library whose own loader
/// hasn't run yet have no addresses: they stay as the file has them
/// until it has, and are written then (`relocate_imports`), with
/// `booted` that library, the only one whose relocations are written.
#[allow(clippy::too_many_arguments)]
fn relocate(
    cpu: &mut Cpu,
    parsed: &ne::Module,
    segments: &[Segment16],
    deps: &[u16],
    bytes: &mut [u8],
    relocations: &[ne::Relocation],
    index: usize,
    booted: Option<u16>,
) {
    let self_handle = cpu.bus.win32.win16.modules[index].handle;
    let waiting: Vec<bool> = deps
        .iter()
        .map(|&d| waits_for_loader(cpu, d) && d != self_handle)
        .collect();
    for r in relocations {
        let from = match &r.target {
            ne::Target::Ordinal { module, .. } | ne::Target::Name { module, .. } => {
                (*module as usize).checked_sub(1)
            }
            _ => None,
        };
        let skip = match booted {
            Some(library) => from.and_then(|i| deps.get(i)) != Some(&library),
            None => from.is_some_and(|i| waiting.get(i) == Some(&true)),
        };
        if skip {
            let library = from.and_then(|i| deps.get(i)).copied().unwrap_or(0);
            let waiting = &mut cpu.bus.win32.win16.loaders.waiting;
            if booted.is_none() && !waiting.contains(&(self_handle, library)) {
                waiting.push((self_handle, library));
            }
            continue;
        }
        let address = match &r.target {
            ne::Target::Ordinal { module, ordinal } => {
                let dep = (*module as usize)
                    .checked_sub(1)
                    .and_then(|i| deps.get(i))
                    .copied()
                    .unwrap_or(0);
                let a = entry_point(cpu, dep, *ordinal);
                if a == 0 {
                    unresolved(cpu, dep, &format!("#{}", ordinal))
                } else {
                    a
                }
            }
            ne::Target::Name {
                module,
                name_offset,
            } => {
                let dep = (*module as usize)
                    .checked_sub(1)
                    .and_then(|i| deps.get(i))
                    .copied()
                    .unwrap_or(0);
                let name = parsed.imported_name(*name_offset).unwrap_or_default();
                let a = ordinal_of(cpu, dep, &name).map_or(0, |o| entry_point(cpu, dep, o));
                if a == 0 {
                    unresolved(cpu, dep, &name)
                } else {
                    a
                }
            }
            ne::Target::Internal { segment, offset } => {
                if *segment == 0xFF {
                    entry_point(cpu, self_handle, *offset)
                } else {
                    match (*segment as usize)
                        .checked_sub(1)
                        .and_then(|i| segments.get(i))
                    {
                        Some(s) => (s.selector as u32) << 16 | *offset as u32,
                        None => 0,
                    }
                }
            }
            // The floating-point emulator's fixups: INT 34h-3Dh do their
            // instruction (dos.rs), as Wine has them.
            ne::Target::OsFixup(_) => continue,
        };
        let (sel, off) = ((address >> 16) as u16, address as u16);
        let word = |bytes: &[u8], at: usize| {
            bytes
                .get(at..at + 2)
                .map_or(0xFFFF, |b| u16::from_le_bytes([b[0], b[1]]))
        };
        let put = |bytes: &mut [u8], at: usize, v: u16| {
            if let Some(b) = bytes.get_mut(at..at + 2) {
                b.copy_from_slice(&v.to_le_bytes());
            }
        };
        // The 32-bit offsets of a segment flagged 32-bit: the offset
        // widened, which the program's 32-bit code reads whole.
        let dword = |bytes: &[u8], at: usize| {
            bytes
                .get(at..at + 4)
                .map_or(0, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
        };
        let put32 = |bytes: &mut [u8], at: usize, v: u32| {
            if let Some(b) = bytes.get_mut(at..at + 4) {
                b.copy_from_slice(&v.to_le_bytes());
            }
        };
        let kind = r.source & 0x7F;
        let mut at = r.offset as usize;
        if r.additive {
            match kind {
                ne::ADDR_LOBYTE => {
                    if let Some(b) = bytes.get_mut(at) {
                        *b = b.wrapping_add(off as u8);
                    }
                }
                ne::ADDR_OFFSET => {
                    let v = word(bytes, at).wrapping_add(off);
                    put(bytes, at, v);
                }
                ne::ADDR_FARPTR => {
                    let v = word(bytes, at).wrapping_add(off);
                    put(bytes, at, v);
                    put(bytes, at + 2, sel);
                }
                ne::ADDR_SELECTOR => {
                    if word(bytes, at) == 0 {
                        put(bytes, at, sel);
                    }
                }
                ne::ADDR_OFFSET32 => {
                    let v = dword(bytes, at).wrapping_add(off as u32);
                    put32(bytes, at, v);
                }
                ne::ADDR_FARPTR48 => {
                    let v = dword(bytes, at).wrapping_add(off as u32);
                    put32(bytes, at, v);
                    put(bytes, at + 4, sel);
                }
                _ => unknown_fixup(cpu, kind),
            }
            continue;
        }
        // A chain: each place has the offset of the next, to FFFFh.
        for _ in 0..0x8000 {
            let next = word(bytes, at);
            match kind {
                ne::ADDR_LOBYTE => {
                    if let Some(b) = bytes.get_mut(at) {
                        *b = off as u8;
                    }
                }
                ne::ADDR_OFFSET => put(bytes, at, off),
                ne::ADDR_FARPTR => {
                    put(bytes, at, off);
                    put(bytes, at + 2, sel);
                }
                ne::ADDR_SELECTOR => put(bytes, at, sel),
                ne::ADDR_OFFSET32 => put32(bytes, at, off as u32),
                ne::ADDR_FARPTR48 => {
                    put32(bytes, at, off as u32);
                    put(bytes, at + 4, sel);
                }
                _ => {
                    unknown_fixup(cpu, kind);
                    break;
                }
            }
            if next as usize == at || next as usize >= bytes.len() {
                break;
            }
            at = next as usize;
        }
    }
}

/// A relocation of a kind the loader doesn't know, left as the file has
/// it.
fn unknown_fixup(cpu: &mut Cpu, kind: u8) {
    cpu.bus
        .log_string(&format!("[W16] A relocation of kind {kind} isn't applied"));
}

/// An import of `what` from `module`, which it doesn't have: where a
/// call of it goes, a stub that ends the program saying so.
fn unresolved(cpu: &mut Cpu, module: u16, what: &str) -> u32 {
    let name = super::module_index(cpu, module).map_or("?".to_string(), |i| {
        cpu.bus.win32.win16.modules[i].name.clone()
    });
    cpu.bus.log_string(&format!(
        "[W16] An import of {}.{} the module doesn't have",
        name, what
    ));
    super::builtin::missing_address(cpu, format!("{}.{}", name, what))
}

/// Patch the prologues of the exported functions of the code segment
/// `segnum`, whose bytes are `bytes`, as Windows 3.1's loader does:
/// "push ds; pop ax" and "mov ax, ds" become "mov ax, DGROUP", whose
/// selector is `dgroup_sel`, in a function flagged as using the shared
/// data segment and in an exported function of a library with a single
/// data segment (SINGLEDATA), which programs call directly. They become
/// "nop; nop" in an exported function of a program, SINGLEDATA or
/// MULTIPLEDATA, which gets its data segment in AX from its caller: a
/// MakeProcInstance thunk loads its instance's, and USER the instance
/// of the window whose procedure it calls. Nothing changes for a module
/// without a data segment.
///
/// Wine patches only the functions flagged as using the shared data,
/// which leaves "mov ax, ds" in an exported function of a SINGLEDATA
/// program whose linker (Borland's) didn't set that flag: called
/// through its MakeProcInstance thunk, it then runs with its caller's
/// data segment. Windows runs such programs, so its loader patches
/// their exports too, and to "nop; nop": their window procedures run
/// with the data segment of the window's instance, which isn't the
/// program's own when another program made the window. Memphis Math's
/// MMAP.EXE registers the global class "__canim_class"; MPHSROOM.EXE's
/// RegisterClass of that name then fails, and it makes its window of
/// MMAP's class. The procedure, in MMAP's code, reads the window's
/// object in MPHSROOM's data segment and calls through the object's
/// table there. MMAP's IPC callback, which MCLIB.DLL calls through the
/// thunk, gets MMAP's data segment either way.
fn patch_prologues(parsed: &ne::Module, segnum: u8, bytes: &mut [u8], dgroup_sel: u16) {
    if parsed.auto_data == 0 || dgroup_sel == 0 {
        return;
    }
    let library = parsed.flags & ne::LIBMODULE != 0;
    for entry in &parsed.entries {
        let ne::Entry::Code {
            segment,
            offset,
            flags,
            ..
        } = *entry
        else {
            continue;
        };
        if segment != segnum {
            continue;
        }
        let at = offset as usize;
        let Some(p) = bytes.get_mut(at..at + 3) else {
            continue;
        };
        if p[2] != 0x90 {
            continue;
        }
        if p[0] == 0x1E && p[1] == 0x58 {
            p[0] = 0x8C;
            p[1] = 0xD8;
        }
        if p[0] == 0x8C && p[1] == 0xD8 {
            let exported = flags & ne::ENTRY_EXPORTED != 0;
            if flags & ne::ENTRY_SHARED_DATA != 0
                || (exported && library && parsed.flags & ne::SINGLEDATA != 0)
            {
                p[0] = 0xB8;
                p[1..3].copy_from_slice(&dgroup_sel.to_le_bytes());
            } else if exported && (!library || parsed.flags & ne::MULTIPLEDATA != 0) {
                p[0] = 0x90;
                p[1] = 0x90;
            }
        }
    }
}

/// The system modules, which the Win16 process loads when it starts and
/// which stay. MMSYSTEM is one, as SYSTEM.INI's "drivers=mmsystem.dll"
/// has it on Windows 3.1 and 95: programs ask GetModuleHandle for it to
/// see whether there is multimedia sound.
pub const SYSTEM_MODULES: [&str; 8] = [
    "KERNEL", "USER", "GDI", "KEYBOARD", "SYSTEM", "DISPLAY", "SOUND", "MMSYSTEM",
];

/// The indexes of the module `handle` and of every module it imports
/// from, directly or through others, each once: the modules KERNEL's
/// IncExeUsage and DecExeUsage count, which DLLs that import each other
/// don't make go round for ever.
fn users_of(cpu: &Cpu, handle: u16) -> Vec<usize> {
    super::module_index(cpu, handle)
        .map_or_else(Vec::new, |index| reach(&cpu.bus.win32.win16.modules, index))
}

/// The indexes in `modules` of the module at `start` and of every module
/// it imports from, directly or through others, each once.
fn reach(modules: &[Module16], start: usize) -> Vec<usize> {
    let mut found: Vec<usize> = Vec::new();
    let mut next = vec![start];
    while let Some(index) = next.pop() {
        if found.contains(&index) {
            continue;
        }
        found.push(index);
        for d in modules[index].deps.iter().rev() {
            if let Some(i) = modules.iter().position(|m| m.handle == *d) {
                next.push(i);
            }
        }
    }
    found
}

/// The module `handle` has one user more: it, and every module it
/// imports from, directly or through others, once each, count one more
/// (KERNEL's IncExeUsage). A module's count is so the number of loads
/// and tasks that use it, whichever module they loaded.
pub fn add_user(cpu: &mut Cpu, handle: u16) {
    for index in users_of(cpu, handle) {
        let m = &mut cpu.bus.win32.win16.modules[index];
        m.refs = m.refs.saturating_add(1);
    }
}

/// A user of the module `handle` lets go of it (FreeLibrary, or a task's
/// end): it, and every module it imports from, directly or through
/// others, once each, count one less (KERNEL's DecExeUsage). Those whose
/// count is 0 go, the system's own modules apart.
pub fn release(cpu: &mut Cpu, handle: u16) {
    let mut gone = Vec::new();
    for index in users_of(cpu, handle) {
        let m = &mut cpu.bus.win32.win16.modules[index];
        // Nobody holds it any more (`let_go`).
        if m.refs == 0 {
            continue;
        }
        // The system's own modules stay; the other built-in libraries go
        // when the last user frees them, as DLLs do.
        if is_system(m) {
            m.refs = m.refs.saturating_sub(1).max(1);
            continue;
        }
        m.refs = m.refs.saturating_sub(1);
        if m.refs == 0 {
            gone.push(m.handle);
        }
    }
    for h in gone {
        if let Some(index) = super::module_index(cpu, h) {
            unload(cpu, index);
        }
    }
}

/// The handles of the modules `release(handle)` would take away, in the
/// order it takes them: those whose only user is the one letting go.
pub fn going(cpu: &Cpu, handle: u16) -> Vec<u16> {
    let modules = &cpu.bus.win32.win16.modules;
    users_of(cpu, handle)
        .into_iter()
        .map(|index| &modules[index])
        .filter(|m| !is_system(m) && m.refs == 1)
        .map(|m| m.handle)
        .collect()
}

/// The mark in a module's flags that its exit has begun
/// (`freed::next_module`). It is ours: `install` clears the bit of the
/// file's header, which nothing here reads.
const EXITING: u16 = 0x4000;

/// Mark the module `handle`. Whether it had no mark yet.
pub(super) fn begin_exit(cpu: &mut Cpu, handle: u16) -> bool {
    let Some(index) = super::module_index(cpu, handle) else {
        return false;
    };
    let flags = &mut cpu.bus.win32.win16.modules[index].flags;
    let first = *flags & EXITING == 0;
    *flags |= EXITING;
    first
}

pub(super) fn exiting(cpu: &Cpu, index: usize) -> bool {
    cpu.bus.win32.win16.modules[index].flags & EXITING != 0
}

/// `release` for a FreeLibrary whose modules go one after the other
/// (`freed::free_library`): the handles of those whose count is 0 now, each
/// after the ones it imports from, of which the one loaded last goes first,
/// as Windows 98 SE frees them (fixtures/probe-win16-freed-library). A
/// module whose count is 0 already is on its way or stays, and the ones it
/// imports from were let go of with it. The modules are in the order they
/// were loaded.
pub(super) fn let_go(cpu: &mut Cpu, handle: u16) -> Vec<u16> {
    fn visit(modules: &[Module16], index: usize, seen: &mut Vec<usize>, order: &mut Vec<usize>) {
        if seen.contains(&index) || modules[index].refs == 0 {
            return;
        }
        seen.push(index);
        let exiting = modules[index].flags & EXITING != 0;
        for i in (0..modules.len()).rev().filter(|_| !exiting) {
            if modules[index].deps.contains(&modules[i].handle) {
                visit(modules, i, seen, order);
            }
        }
        order.push(index);
    }
    let Some(start) = super::module_index(cpu, handle) else {
        return Vec::new();
    };
    let modules = &mut cpu.bus.win32.win16.modules;
    let mut order = Vec::new();
    visit(modules, start, &mut Vec::new(), &mut order);
    let mut gone = Vec::new();
    for index in order {
        let m = &mut modules[index];
        let least = is_system(m) as u16;
        m.refs = m.refs.saturating_sub(1).max(least);
        if m.refs == 0 {
            gone.push(m.handle);
        }
    }
    gone
}

/// Whether `m` is one of the system's own modules, which stay loaded.
fn is_system(m: &Module16) -> bool {
    m.builtin.is_some() && SYSTEM_MODULES.contains(&m.name.as_str())
}

/// The W32 section's version that first counts a Win16 module's users
/// (`add_user`). An older one counted one for each load of the module
/// and one for each loaded module that imports it (`recount_users`).
pub(crate) const USERS_COUNTED: u16 = 91;

/// Count the users of the modules of a state saved before
/// `USERS_COUNTED` as `add_user` counts them. A module's old count less
/// the imports of it by loaded modules is the loads and tasks that use
/// the module itself; its new count adds up those of every module that
/// reaches it, itself among them. A module no load or task reaches, one
/// of the DLLs importing each other that the old counts kept, counts 0
/// and goes when its next user lets go of it. The system's own modules
/// count at least 1.
pub(crate) fn recount_users(modules: &mut [Module16]) {
    let mut own: Vec<u16> = modules.iter().map(|m| m.refs).collect();
    for m in modules.iter() {
        for d in &m.deps {
            if let Some(i) = modules.iter().position(|x| x.handle == *d) {
                own[i] = own[i].saturating_sub(1);
            }
        }
    }
    let mut counts = vec![0u16; modules.len()];
    for (i, &n) in own.iter().enumerate() {
        if n == 0 {
            continue;
        }
        for j in reach(modules, i) {
            counts[j] = counts[j].saturating_add(n);
        }
    }
    for (m, count) in modules.iter_mut().zip(counts) {
        let system = m.builtin.is_some() && SYSTEM_MODULES.contains(&m.name.as_str());
        m.refs = if system { count.max(1) } else { count };
    }
}

/// Take the module at `index` away: its windows and their classes, its
/// blocks, and its entry.
pub(super) fn unload(cpu: &mut Cpu, index: usize) {
    super::freed::detach(cpu, index);
    free_classes(cpu, index);
    super::freed::keep_instances(cpu, index);
    let m = cpu.bus.win32.win16.modules.remove(index);
    let loaders = &mut cpu.bus.win32.win16.loaders;
    loaders.running.retain(|&module| module != m.handle);
    loaders
        .waiting
        .retain(|&(importer, library)| importer != m.handle && library != m.handle);
    // The tasks of it that ended hold neither it nor its data segment
    // from now on, whose handles a module loaded later may get.
    for t in &mut cpu.bus.win32.win16.tasks {
        if t.exit_code.is_some() && t.module == m.handle {
            t.module = 0;
            t.instance = 0;
        }
    }
    let code = code_selectors(&m);
    super::hook::module_unloaded(cpu, &code);
    for s in &m.segments {
        global::free(cpu, s.handle);
    }
    global::free_owned(cpu, m.handle);
    for a in cpu.bus.win32.win16.arena.values_mut() {
        if a.resource.is_some_and(|block| block.origin().0 == m.handle) {
            a.resource.0 = None;
        }
    }
    global::free(cpu, m.handle);
    if m.builtin.is_some() && m.name == "COMPOBJ" {
        super::ole2::unloaded(cpu);
    }
    if m.builtin.is_some() && m.name == "MSVIDEO" {
        super::icm::unload(cpu);
    }
    if m.builtin.is_some() && m.name == "DISPDIB" {
        super::dispdib::unload(cpu);
    }
    if m.builtin.is_some() && m.name == "OLESVR" {
        super::olesvr::unload(cpu);
    }
    if m.builtin.is_some() && m.name == "WIN87EM" {
        *cpu.bus.win32.win16.em_control = None;
    }
    if m.resources32 != 0 {
        let pid = cpu.bus.win32.win16.pid;
        super::with_win16(cpu, pid, |p, bus| {
            p.memory.release_region(bus, m.resources32);
            p.modules.retain(|x| x.base != m.resources32);
        });
        cpu.tlb.flush();
    }
}

/// The selectors of the module's code segments.
pub(super) fn code_selectors(m: &Module16) -> Vec<u16> {
    m.segments
        .iter()
        .filter(|s| s.flags & ne::SEG_DATA == 0)
        .map(|s| s.selector | 3)
        .collect()
}

/// The instances that window classes of the module at `index` were
/// registered with: its 32-bit image, or its 16-bit handles (the
/// module's, an instance's, a segment's).
pub(super) fn class_instances(cpu: &mut Cpu, index: usize) -> Vec<u32> {
    let pid = cpu.bus.win32.win16.pid;
    let image = cpu.bus.win32.win16.modules[index].resources32;
    let mut instances: Vec<u32> = crate::win32::user32::user(cpu)
        .classes
        .iter()
        .flatten()
        .filter(|c| !c.system && c.pid == pid)
        .map(|c| c.instance)
        .collect();
    instances.sort_unstable();
    instances.dedup();
    instances.retain(|&i| {
        (image != 0 && i == image)
            || (i != 0 && i < 0x1_0000 && super::module_index(cpu, i as u16) == Some(index))
    });
    instances
}

/// Unregister the window classes the module at `index` registered, as
/// Windows 98 SE does (fixtures/probe-win16-freed-library): a later program
/// may register the same names with the same handles.
/// Windows of theirs that are left go first, without messages.
fn free_classes(cpu: &mut Cpu, index: usize) {
    let pid = cpu.bus.win32.win16.pid;
    let instances = class_instances(cpu, index);
    if instances.is_empty() {
        return;
    }
    crate::win32::user32::destroy_class_windows(cpu, pid, &instances);
    let user = crate::win32::user32::user(cpu);
    let mut gone = crate::win32::user32::class::module_freed(user, pid, &instances);
    // GetClassInfo's menu names of those classes, which pointed into the
    // module's segments. They are kept by name alone, so a name that
    // another module's class of the process still has keeps its entry.
    gone.retain(|(name, _)| {
        !user
            .classes
            .iter()
            .flatten()
            .any(|c| !c.system && c.pid == pid && c.name.eq_ignore_ascii_case(name))
    });
    let menus = &mut cpu.bus.win32.win16.class_menus;
    for (name, atom) in gone {
        let name = name.to_ascii_uppercase();
        let atom = format!("#{}", atom);
        menus.retain(|(k, _)| *k != name && *k != atom);
    }
}

/// A new instance of the program module at `index`: its automatic data
/// segment, the module's own for the first instance, a fresh copy from
/// the file, relocated, for the others. The module's own stays with an
/// instance that ended while others kept the module loaded, since its
/// data is that instance's: later instances get copies. An ended task
/// claims it only while the module is loaded (`unload`), so a module
/// loaded again with the same handles starts in its own. Its handle, or
/// 0.
pub fn new_instance(cpu: &mut Cpu, index: usize) -> u16 {
    let m = cpu.bus.win32.win16.modules[index].clone();
    let used = cpu
        .bus
        .win32
        .win16
        .tasks
        .iter()
        .any(|t| t.instance == m.dgroup);
    if m.dgroup == 0 || !used {
        return m.dgroup;
    }
    let Ok(parsed) = ne::Module::parse(&m.file) else {
        return 0;
    };
    let n = parsed.auto_data as usize;
    let Some(seg) = parsed.segments.get(n - 1) else {
        return 0;
    };
    // A state saved before a program's stack was at least 5 KB has the
    // smaller size.
    let size = m.segments[n - 1].size;
    let size = size.max(dgroup_size(&parsed).min(0x1_0000));
    let mut flags = global::GMEM_ZEROINIT;
    if seg.flags & ne::SEG_MOVEABLE != 0 {
        flags |= global::GMEM_MOVEABLE;
    }
    let handle = global::alloc(cpu, flags, size, m.handle, false);
    if handle == 0 {
        return 0;
    }
    let mut segments = m.segments.clone();
    segments[n - 1].handle = handle;
    segments[n - 1].selector = global::handle_to_sel(handle);
    let mut bytes = seg.contents(&m.file).unwrap_or_default();
    bytes.resize(size as usize, 0);
    let relocations = seg.relocations(&m.file).unwrap_or_default();
    relocate(
        cpu,
        &parsed,
        &segments,
        &m.deps,
        &mut bytes,
        &relocations,
        index,
        None,
    );
    if let Some(a) = global::get(cpu, handle) {
        super::poke(cpu, a.base, &bytes);
    }
    handle
}

// The module database.

/// The segment table entries' flags the loader keeps: the segment has
/// its block, and its contents.
pub const SEG_ALLOCATED: u16 = 0x0002;
pub const SEG_LOADED: u16 = 0x0004;
/// The bytes of an entry of the database's segment table.
const SEGMENT_ENTRY: u32 = 10;
/// The bytes of an OFSTRUCT before its path, and the path's most.
const OFSTRUCT_HEAD: usize = 8;
const OFS_MAXPATHNAME: usize = 128;

/// The least stack that Windows gives a program, 5 KB.
const MIN_STACK: u16 = 0x1400;

/// Whether `parsed` is a program. The built-in KERNEL, USER and GDI
/// aren't flagged as libraries, but have no entry point.
fn is_program(parsed: &ne::Module) -> bool {
    parsed.flags & ne::LIBMODULE == 0 && parsed.cs_ip.0 != 0
}

/// The size of the stack of `parsed`: a program's is at least
/// `MIN_STACK`, whatever its header says, on Windows 98 and Windows for
/// Workgroups 3.11 (fixtures/probe-win16-self-loading,
/// tests/win16/data/win31-vmm). A library's is the header's.
pub fn stack_size(parsed: &ne::Module) -> u16 {
    if is_program(parsed) {
        parsed.stack.max(MIN_STACK)
    } else {
        parsed.stack
    }
}

/// The size of the automatic data segment of `parsed`: its data, the
/// local heap and the stack, unless the header puts the stack into
/// another segment. 0 without one.
fn dgroup_size(parsed: &ne::Module) -> u32 {
    let data = (parsed.auto_data as usize)
        .checked_sub(1)
        .and_then(|i| parsed.segments.get(i));
    data.map_or(0, |seg| seg.size() + stack_and_heap(parsed))
}

/// What the stack and the local heap of `parsed` take in its automatic
/// data segment.
fn stack_and_heap(parsed: &ne::Module) -> u32 {
    let stack = if parsed.ss_sp.0 == parsed.auto_data || parsed.ss_sp.0 == 0 {
        stack_size(parsed) as u32
    } else {
        0
    };
    parsed.heap as u32 + stack
}

/// Whether Windows 98 has room for the automatic data segment of the
/// program `parsed`: it starts one whose data, stack and heap take FFF0h
/// bytes and refuses one with FFFEh. It starts one with a minimum
/// allocation of 0, which stands for 64 KB, too
/// (fixtures/probe-win16-self-loading, SELFND, SELFN9 and SELFNA).
/// Between the two sizes, and for 0 with any stack and heap, this has
/// room.
fn dgroup_fits(parsed: &ne::Module) -> bool {
    let data = (parsed.auto_data as usize)
        .checked_sub(1)
        .and_then(|i| parsed.segments.get(i));
    data.is_none_or(|seg| {
        seg.min_alloc == 0x1_0000 || seg.min_alloc + stack_and_heap(parsed) < 0xFFFE
    })
}

/// The SP that the program `parsed` starts with: the header's, or for 0
/// the end of the stack, which lies after the automatic data segment's
/// minimum allocation.
pub fn initial_sp(parsed: &ne::Module) -> u16 {
    match parsed.ss_sp.1 {
        0 => {
            let seg = parsed.segments.get(parsed.auto_data.max(1) as usize - 1);
            (seg.map_or(0, |s| s.min_alloc) as u16).wrapping_add(stack_size(parsed))
        }
        sp => sp,
    }
}

/// The module database of `parsed`, loaded from `path`: the file's header
/// and tables, then the segment table with a handle in each entry and
/// the file's OFSTRUCT, which the header points to as KRNL386's does.
/// The handles and the module references are written once the module
/// has its segments and the modules it imports from (`write_tables`).
///
/// The stack's size at 12h is the one that a program gets (`stack_size`),
/// from which a self-loading program's loader sizes its automatic data
/// segment, and an SP of 0 at 18h becomes the one it starts with
/// (`initial_sp`), as on Windows 98 (fixtures/probe-win16-self-loading).
fn database(parsed: &ne::Module, path: &str) -> Vec<u8> {
    let mut db = parsed.tables.clone();
    db.resize(db.len().max(0x40), 0);
    let segtab = db.len();
    let file_table = parsed.table_offsets[0] as usize;
    for (i, seg) in parsed.segments.iter().enumerate() {
        let at = file_table + 8 * i;
        let mut entry = match parsed.tables.get(at..at + 8) {
            Some(raw) => raw.to_vec(),
            None => {
                let mut raw = Vec::with_capacity(8);
                let sector = seg.offset >> parsed.align_shift;
                raw.extend_from_slice(&(sector as u16).to_le_bytes());
                raw.extend_from_slice(&(seg.length as u16).to_le_bytes());
                raw.extend_from_slice(&seg.flags.to_le_bytes());
                raw.extend_from_slice(&(seg.min_alloc as u16).to_le_bytes());
                raw
            }
        };
        let flags = u16::from_le_bytes([entry[4], entry[5]]) & !(SEG_ALLOCATED | SEG_LOADED);
        entry[4..6].copy_from_slice(&flags.to_le_bytes());
        entry.extend_from_slice(&[0, 0]);
        db.extend_from_slice(&entry);
    }
    let dgroup_entry = match parsed.auto_data {
        0 => 0,
        n => segtab + (n as usize - 1) * SEGMENT_ENTRY as usize,
    };
    let fileinfo = db.len();
    let mut name = crate::dosstr::to_bytes(path);
    name.truncate(OFS_MAXPATHNAME - 1);
    db.push((OFSTRUCT_HEAD + name.len() + 1) as u8);
    // fFixedDisk, nErrCode and the reserved bytes.
    db.extend_from_slice(&[1, 0, 0, 0, 0, 0, 0]);
    db.extend_from_slice(&name);
    db.push(0);
    db[0x08..0x0A].copy_from_slice(&(dgroup_entry as u16).to_le_bytes());
    db[0x0A..0x0C].copy_from_slice(&(fileinfo as u16).to_le_bytes());
    db[0x12..0x14].copy_from_slice(&stack_size(parsed).to_le_bytes());
    if is_program(parsed) && parsed.auto_data != 0 {
        db[0x18..0x1A].copy_from_slice(&initial_sp(parsed).to_le_bytes());
    }
    db[0x22..0x24].copy_from_slice(&(segtab as u16).to_le_bytes());
    db
}

/// The linear address of the entry of segment `n` (from 1) in the
/// segment table of the module database `db`.
fn segment_entry(cpu: &Cpu, db: u16, n: u16) -> u32 {
    let segtab = super::read_16(cpu, super::lin(cpu, db, 0x22));
    super::lin(cpu, db, segtab) + (n as u32 - 1) * SEGMENT_ENTRY
}

/// The flags and the handle the segment table of `db` has for segment
/// `n`.
fn db_segment(cpu: &Cpu, db: u16, n: u16) -> (u16, u16) {
    let at = segment_entry(cpu, db, n);
    (super::read_16(cpu, at + 4), super::read_16(cpu, at + 8))
}

/// Write the handles of the segments `segments` that have blocks into the
/// segment table of `db`, each flagged allocated and loaded, and the
/// handles of the modules it imports from, `deps`, into its module
/// references.
fn write_tables(cpu: &mut Cpu, db: u16, parsed: &ne::Module, segments: &[Segment16], deps: &[u16]) {
    for (i, s) in segments.iter().enumerate().filter(|(_, s)| s.handle != 0) {
        let at = segment_entry(cpu, db, i as u16 + 1);
        let flags = super::read_16(cpu, at + 4) | SEG_ALLOCATED | SEG_LOADED;
        super::write_16(cpu, at + 4, flags);
        super::write_16(cpu, at + 8, s.handle);
    }
    let refs = super::lin(cpu, db, parsed.table_offsets[3]);
    for (i, &dep) in deps.iter().enumerate() {
        super::write_16(cpu, refs + 2 * i as u32, dep);
    }
}

/// The selector of segment `n` (from 1) of the module `m`, if it has a
/// block. A self-loading module's loader keeps them in the module
/// database while it runs.
pub(super) fn segment_selector(cpu: &Cpu, m: &Module16, n: u8) -> Option<u16> {
    let i = (n as usize).checked_sub(1)?;
    let sel = match m.segments.get(i)?.selector {
        0 if m.flags & ne::SELFLOAD != 0 => {
            global::handle_to_sel(db_segment(cpu, m.handle, n as u16).1)
        }
        sel => sel,
    };
    (sel != 0).then_some(sel)
}

// Self-loading modules.

/// Write KERNEL's functions into the loader's table at the start of the
/// loader segment `sel`, as KRNL386 does: MyAlloc at 10h, EntryAddrProc
/// at 14h and SetOwner at 24h. BootApp is at 4, LoadAppSeg at 8.
fn fill_loader_table(cpu: &mut Cpu, sel: u16) {
    let at = super::lin(cpu, sel, 0);
    for (offset, name) in [
        (0x10, "MyAlloc"),
        (0x14, "EntryAddrProc"),
        (0x24, "LoaderSetOwner"),
    ] {
        let address = builtin::stub_address(cpu, 0, name).unwrap_or(0);
        super::write_32(cpu, at + offset, address);
    }
}

/// Whether the module `handle` loads its own segments and its loader
/// hasn't started yet.
fn is_unbooted(cpu: &Cpu, handle: u16) -> bool {
    super::module_index(cpu, handle).is_some_and(|i| cpu.bus.win32.win16.modules[i].unbooted)
}

/// Whether the module `handle` loads its own segments and its loader
/// hasn't ended yet, so that its functions have no addresses.
fn waits_for_loader(cpu: &Cpu, handle: u16) -> bool {
    is_unbooted(cpu, handle) || cpu.bus.win32.win16.loaders.running.contains(&handle)
}

/// Whether a loader has to run before the module `handle` can: its own,
/// or that of a library it imports from, directly or not.
pub fn needs_boot(cpu: &Cpu, handle: u16) -> bool {
    is_unbooted(cpu, handle) || unbooted_library(cpu, handle).is_some()
}

/// The first library whose loader hasn't run yet of those the module
/// `handle` imports from, directly or not, those a library imports from
/// before it.
fn unbooted_library(cpu: &Cpu, handle: u16) -> Option<u16> {
    fn find(cpu: &Cpu, handle: u16, seen: &mut Vec<u16>) -> Option<u16> {
        if seen.contains(&handle) {
            return None;
        }
        seen.push(handle);
        let m = &cpu.bus.win32.win16.modules[super::module_index(cpu, handle)?];
        m.deps
            .iter()
            .find_map(|&dep| find(cpu, dep, seen))
            .or_else(|| m.unbooted.then_some(handle))
    }
    find(cpu, handle, &mut Vec::new()).filter(|&library| library != handle)
}

/// Run the loaders that have to run before the module `module` can
/// (`needs_boot`): those of the libraries it imports from, one at a time
/// (`then_library_booted` comes back here after each), then its own.
/// The libraries' first, since a loader relocates its module's imports:
/// on Windows 98 GetProcAddress gives a program's BootApp the address of
/// a function of a self-loading library, and an ordinary program's
/// import from one is relocated too
/// (fixtures/probe-win16-self-loading). The libraries' entry points
/// still run later, at the task's InitTask or LoadLibrary's end.
///
/// Then, for a library, `task::call_lib_init` goes on with `then` and
/// `data`, the context `resume` after it. For a program, `then` goes on
/// with `data` (`task::then_exec_booted`), or with `then` 0, in a task
/// that booted it, the program starts at its entry point
/// (`task::enter_booted`).
pub fn boot(cpu: &mut Cpu, module: u16, resume: Context, then: u16, data: Vec<u32>) {
    let Some(library) = unbooted_library(cpu, module) else {
        run_loader(cpu, module, resume, then, data);
        return;
    };
    let mut chained = vec![module as u32, then as u32];
    chained.extend(data);
    run_loader(
        cpu,
        library,
        resume,
        super::thunk::THEN_LIBRARY_BOOTED,
        chained,
    );
}

/// The loader of a library that a module imports from has run (`boot`):
/// `data` is that module, and the `then` and data for when it can run.
pub fn then_library_booted(cpu: &mut Cpu, _: u32, data: &[u32], ctx: &mut Context) -> Option<u32> {
    let &[module, then, ..] = data else {
        return Some(ctx.gpr[super::thunk::EAX]);
    };
    let (module, then, rest) = (module as u16, then as u16, data[2..].to_vec());
    if needs_boot(cpu, module) {
        boot(cpu, module, *ctx, then, rest);
        return None;
    }
    booted(cpu, module, then, rest, ctx)
}

/// Run the loader of the self-loading module `module`, as KRNL386 does
/// before its entry point runs: BootApp(module, file) with the module's
/// file open, then LoadAppSeg(module, file, n) for each segment n the
/// loader hasn't loaded (`then_boot`). Then `then` and `data` go on as
/// `boot` has them.
///
/// Windows loads the segments BootApp leaves when a fault finds one not
/// present; here, as in Wine, they all load before the entry point.
fn run_loader(cpu: &mut Cpu, module: u16, resume: Context, then: u16, data: Vec<u32>) {
    let Some(index) = super::module_index(cpu, module) else {
        return;
    };
    // From here on, so that a library that the loader loads, and that
    // imports from this module, doesn't start the loader again.
    cpu.bus.win32.win16.modules[index].unbooted = false;
    cpu.bus.win32.win16.loaders.running.push(module);
    let m = &cpu.bus.win32.win16.modules[index];
    let (name, path) = (m.name.clone(), m.path.clone());
    let loader = m.segments.first().map_or(0, |s| s.selector);
    let path_bytes = crate::dosstr::to_bytes(&path);
    // OF_READ | OF_SHARE_DENY_WRITE, as Wine's NE_OpenFile opens it.
    let file = match super::dos::call21(cpu, [0x3D20, 0, 0, 0], Some(&path_bytes)) {
        Ok((ax, _)) => ax,
        Err(_) => {
            cpu.bus
                .log_string(&format!("[W16] {} can't be opened for its loader", path));
            0xFFFF
        }
    };
    let boot_app = super::read_32(cpu, super::lin(cpu, loader, 4));
    cpu.bus.log_string(&format!(
        "[W16] Calling the loader of {} at {:04X}:{:04X}",
        name,
        boot_app >> 16,
        boot_app & 0xFFFF
    ));
    let mut chained = vec![module as u32, file as u32, 0, then as u32];
    chained.extend(data);
    super::thunk::call16(
        cpu,
        boot_app,
        &[module, file],
        0,
        resume,
        super::thunk::THEN_BOOT,
        chained,
    );
}

/// The loader of a self-loading module returned (`run_loader`): `data` is the
/// module, its file, the segment LoadAppSeg loaded (0 after BootApp), and
/// the `then` and data of the init it is for. LoadAppSeg returns the
/// segment's handle, which goes into the module database, as Wine has
/// it. The next segment not loaded loads, or, all done, the file closes,
/// the module takes its segments from the database, and a library's
/// init goes on, or a program starts.
pub fn then_boot(cpu: &mut Cpu, value: u32, data: &[u32], ctx: &mut Context) -> Option<u32> {
    let &[module, file, done, then, ..] = data else {
        return Some(ctx.gpr[super::thunk::EAX]);
    };
    let rest = data[4..].to_vec();
    let (module, file, done) = (module as u16, file as u16, done as u16);
    let program = super::module_index(cpu, module)
        .is_some_and(|i| cpu.bus.win32.win16.modules[i].flags & ne::LIBMODULE == 0);
    // A program's BootApp gives its instance, the handle of its automatic
    // data segment, or an error below 32, which LoadModule gives back
    // (fixtures/probe-win16-self-loading: 0 gives 8). One that another
    // module imports from goes on as a library does.
    let imported = then as u16 == super::thunk::THEN_LIBRARY_BOOTED;
    if program && !imported && done == 0 && then != 0 && (value as u16) < 32 {
        let code = match value as u16 {
            0 => 8,
            code => code,
        };
        cpu.bus.log_string(&format!(
            "[W16] The loader of module {:04X} failed: BootApp returned {:04X}",
            module, value as u16
        ));
        if file != 0xFFFF {
            let _ = super::dos::call21(cpu, [0x3E00, file, 0, 0], None);
        }
        return super::thunk::THENS[then as usize](cpu, code as u32, &rest, ctx);
    }
    if !program
        && done == 0
        && (value as u16) < 32
        && let Some(result) = library_failed(cpu, module, value as u16, then as u16, &rest, ctx)
    {
        cpu.bus.log_string(&format!(
            "[W16] The loader of module {:04X} failed: BootApp returned {:04X}",
            module, value as u16
        ));
        if file != 0xFFFF {
            let _ = super::dos::call21(cpu, [0x3E00, file, 0, 0], None);
        }
        return result;
    }
    if let Some(index) = super::module_index(cpu, module) {
        let count = cpu.bus.win32.win16.modules[index].segments.len() as u16;
        if done != 0 && value as u16 != 0 {
            let at = segment_entry(cpu, module, done);
            let flags = super::read_16(cpu, at + 4) | SEG_LOADED;
            super::write_16(cpu, at + 4, flags);
            super::write_16(cpu, at + 8, value as u16);
        }
        let next =
            (done.max(1) + 1..=count).find(|&n| db_segment(cpu, module, n).0 & SEG_LOADED == 0);
        if let Some(n) = next {
            let loader = cpu.bus.win32.win16.modules[index].segments[0].selector;
            let load_app_seg = super::read_32(cpu, super::lin(cpu, loader, 8));
            let mut chained = vec![module as u32, file as u32, n as u32, then];
            chained.extend(rest);
            super::thunk::call16(
                cpu,
                load_app_seg,
                &[module, file, n],
                0,
                *ctx,
                super::thunk::THEN_BOOT,
                chained,
            );
            return None;
        }
        take_segments(cpu, index);
    }
    if file != 0xFFFF {
        let _ = super::dos::call21(cpu, [0x3E00, file, 0, 0], None);
    }
    booted(cpu, module, then as u16, rest, ctx)
}

/// The BootApp of the library `module` gave `value`, below 32, before
/// `then` with `rest`: what the call that needed the library gives, or
/// None where the library goes on. On Windows 98
/// (fixtures/probe-win16-self-loading, for 0 and 1) no entry point runs,
/// and LoadLibrary of the library gives the value. WinExec of a program
/// that imports from it gives the value too, but 8 for 0, and the program
/// goes. LoadLibrary of a library that does gives 0 for 0. With 0 the
/// self-loading library goes, and with 1 it stays.
///
/// What the probe didn't try is done the same way: LoadLibrary of a
/// library that imports from one that gives 1 gives 1, values from 2 to
/// 31 are taken as 1 is, and a segment that BootApp left alone before it
/// gave 1 stays unloaded. A Win32 program's LoadLibrary16, ThunkConnect32,
/// ThunkInitLS, UTRegister and CreateProcess, MCI drivers and OLE servers
/// weren't tried either: there the library goes on. Of several such
/// libraries in a row, only the one that failed has its blocks moved.
#[allow(clippy::option_option)]
fn library_failed(
    cpu: &mut Cpu,
    module: u16,
    value: u16,
    then: u16,
    rest: &[u32],
    ctx: &mut Context,
) -> Option<Option<u32>> {
    use super::thunk::{THEN_EXEC_BOOTED, THEN_LIBRARY_BOOTED, THEN_LIBS, THENS};
    // The module that was asked for, and the start or load that waits for
    // it, behind any other loaders'.
    let (mut asked, mut then, mut rest) = (module, then, rest);
    while then == THEN_LIBRARY_BOOTED && rest.len() >= 2 {
        (asked, then, rest) = (rest[0] as u16, rest[1] as u16, &rest[2..]);
    }
    // LoadLibrary runs the loaders of the libraries that its own imports
    // from before that one's (`kernel::then_libs`).
    let by_load = then == THEN_LIBS;
    if by_load {
        asked = rest.first().map_or(asked, |&m| m as u16);
    } else if then != THEN_EXEC_BOOTED {
        return None;
    }
    if value == 0 {
        // Its loader can have loaded a library that imports from it, which
        // keeps it (the probe didn't try that). A module that imports from
        // it later runs the loader again. LoadLibrary of it gives its
        // module without doing so.
        if let Some(index) = super::module_index(cpu, module) {
            cpu.bus.win32.win16.modules[index].unbooted = true;
            let running = &mut cpu.bus.win32.win16.loaders.running;
            running.retain(|&m| m != module);
        }
    } else {
        if let Some(index) = super::module_index(cpu, module) {
            take_segments(cpu, index);
            if !by_load && let Some(t) = super::current_task(cpu) {
                // On Windows 98 a module database has them, and not the
                // task that called WinExec.
                let task = cpu.bus.win32.win16.tasks[t].handle;
                super::task::give_segments(cpu, index, task, module);
            }
        }
        if asked != module {
            // It stays when the module that imports from it goes.
            for index in users_of(cpu, module) {
                cpu.bus.win32.win16.modules[index].refs += 1;
            }
        }
    }
    if by_load {
        if value == 0 || asked != module {
            release(cpu, asked);
        }
        return Some(Some(value as u32));
    }
    let code = if value == 0 { 8 } else { value as u32 };
    Some(THENS[then as usize](cpu, code, rest, ctx))
}

/// The loaders `module` needed have run (`boot`): a library's init goes
/// on, unless another module's loader waits for it, or a program starts.
fn booted(cpu: &mut Cpu, module: u16, then: u16, rest: Vec<u32>, ctx: &mut Context) -> Option<u32> {
    if then == super::thunk::THEN_LIBRARY_BOOTED {
        return then_library_booted(cpu, 0, &rest, ctx);
    }
    let library = super::module_index(cpu, module)
        .is_none_or(|i| cpu.bus.win32.win16.modules[i].flags & ne::LIBMODULE != 0);
    if library {
        super::task::call_lib_init(cpu, module, *ctx, then, rest);
    } else if then != 0 {
        let dgroup =
            super::module_index(cpu, module).map_or(0, |i| cpu.bus.win32.win16.modules[i].dgroup);
        return super::thunk::THENS[then as usize](cpu, dgroup.max(32) as u32, &rest, ctx);
    } else {
        super::task::enter_booted(cpu, ctx);
    }
    None
}

/// The self-loading module at `index` takes the segments its loader
/// loaded from its database, and its automatic data segment's handle.
/// The modules that import from it get its functions' addresses.
fn take_segments(cpu: &mut Cpu, index: usize) {
    let db = cpu.bus.win32.win16.modules[index].handle;
    let count = cpu.bus.win32.win16.modules[index].segments.len();
    let mut missing = Vec::new();
    for n in 1..=count {
        let (flags, handle) = db_segment(cpu, db, n as u16);
        if flags & SEG_LOADED == 0 || handle == 0 {
            missing.push(n);
        }
        let size = global::size(cpu, handle);
        let s = &mut cpu.bus.win32.win16.modules[index].segments[n - 1];
        s.handle = handle;
        s.selector = global::handle_to_sel(handle);
        s.size = size;
    }
    let auto_data = super::read_16(cpu, super::lin(cpu, db, 0x0E)) as usize;
    let m = &mut cpu.bus.win32.win16.modules[index];
    m.dgroup = match auto_data {
        0 => 0,
        n => m.segments.get(n - 1).map_or(0, |s| s.handle),
    };
    let name = m.name.clone();
    if missing.is_empty() {
        cpu.bus
            .log_string(&format!("[W16] The loader of {} loaded its segments", name));
    } else {
        cpu.bus.log_string(&format!(
            "[W16] The loader of {} didn't load segments {:?}",
            name, missing
        ));
    }
    let loaders = &mut cpu.bus.win32.win16.loaders;
    loaders.running.retain(|&module| module != db);
    let (now, later) = std::mem::take(&mut loaders.waiting)
        .into_iter()
        .partition(|&(_, library)| library == db);
    loaders.waiting = later;
    let now: Vec<(u16, u16)> = now;
    for (importer, _) in now {
        if let Some(importer) = super::module_index(cpu, importer) {
            relocate_imports(cpu, importer, db);
        }
    }
}

/// Write the relocations of the module at `index` to the library
/// `library`, whose loader hadn't run when the module was loaded
/// (`relocate`). A self-loading module's own loader relocates all but
/// its first segment.
fn relocate_imports(cpu: &mut Cpu, index: usize, library: u16) {
    let m = cpu.bus.win32.win16.modules[index].clone();
    let Some(parsed) = parsed_of(cpu, &m) else {
        return;
    };
    let loaded = if m.flags & ne::SELFLOAD != 0 {
        1
    } else {
        m.segments.len()
    };
    for (seg, s) in parsed.segments.iter().zip(&m.segments).take(loaded) {
        let relocations = seg.relocations(&m.file).unwrap_or_default();
        let Some(base) = global::get(cpu, s.handle).map(|a| a.base) else {
            continue;
        };
        let Some(mut bytes) = super::peek(cpu, base, s.size as usize) else {
            continue;
        };
        relocate(
            cpu,
            &parsed,
            &m.segments,
            &m.deps,
            &mut bytes,
            &relocations,
            index,
            Some(library),
        );
        super::poke(cpu, base, &bytes);
    }
}

/// PatchCodeHandle(segment): the prologues of the exported functions of
/// a module's code segment, which its own loader loaded, patched as the
/// loader patches the others' (`patch_prologues`). AX what it was given,
/// a handle or a selector, and DX the segment's selector, or 0 with ZF set
/// for an empty block and for 0. CX has the number of a segment that its
/// module owns, or an empty block's flags, and CF is clear. For a task's
/// block CX stays as it was and CF is set
/// (fixtures/probe-win16-loader-registers), and here for any other block
/// that is no segment of its owner too.
pub fn patch_code_handle(cpu: &mut Cpu, handle: u16) -> u32 {
    let sel = super::kernel::selector_with_memory(cpu, handle);
    let result = (sel as u32) << 16 | handle as u32;
    super::kernel::set_zf(cpu, sel == 0);
    if sel == 0 {
        if let Some(flags) = global::empty_flags(cpu, handle) {
            cpu.set_cx(flags);
        }
        return result;
    }
    let modules = &cpu.bus.win32.win16.modules;
    let found = modules.iter().enumerate().find_map(|(i, m)| {
        let n = (1..=m.segments.len() as u16)
            .find(|&n| global::handle_to_sel(db_segment(cpu, m.handle, n).1) == sel)?;
        Some((i, n))
    });
    let db = found.map_or(0, |(i, _)| modules[i].handle);
    let owned = db != 0 && global::get(cpu, handle).is_some_and(|a| a.owner == db);
    cpu.set_cpu_flag(crate::cpu::CpuFlags::CF, !owned);
    let Some((index, n)) = found else {
        return result;
    };
    if owned {
        cpu.set_cx(n);
    }
    let m = &cpu.bus.win32.win16.modules[index];
    let Some(parsed) = parsed_of(cpu, m) else {
        return result;
    };
    let dgroup_sel = match parsed.auto_data {
        0 => 0,
        auto => global::handle_to_sel(db_segment(cpu, db, auto).1),
    };
    let Some(a) = global::get(cpu, handle) else {
        return result;
    };
    let Some(mut bytes) = super::peek(cpu, a.base, a.size as usize) else {
        return result;
    };
    patch_prologues(&parsed, n as u8, &mut bytes, dgroup_sel);
    super::poke(cpu, a.base, &bytes);
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    fn module(name: &str, handle: u16, refs: u16, deps: &[u16]) -> Module16 {
        Module16 {
            name: name.to_string(),
            handle,
            refs,
            deps: deps.to_vec(),
            ..Module16::default()
        }
    }

    #[test]
    fn old_counts_of_imports_become_counts_of_users() {
        // An older state: a program P imports D1 and D2, both import E,
        // and A and B, which import each other, were loaded by a
        // LoadLibrary of A and then freed. Each import counted one, so
        // E counted 2, and A and B kept 1 each with nothing using them.
        let mut modules = vec![
            module("P", 0x10, 1, &[0x20, 0x30]),
            module("D1", 0x20, 1, &[0x40]),
            module("D2", 0x30, 1, &[0x40]),
            module("E", 0x40, 2, &[]),
            module("A", 0x50, 1, &[0x60]),
            module("B", 0x60, 1, &[0x50]),
        ];
        recount_users(&mut modules);
        let counts: Vec<u16> = modules.iter().map(|m| m.refs).collect();
        assert_eq!(counts, [1, 1, 1, 1, 0, 0]);
    }

    /// The database has the heap, the stack and SP that Windows 98 gives
    /// a program (fixtures/probe-win16-self-loading): 5 KB of stack at
    /// least, whatever the heap, and SP at its end unless the header has
    /// one. The loader of Wages of War's patch 1.8 sizes its data segment
    /// with them, and with a stack that has the heap added in SP alone the
    /// local heap lies over the stack.
    #[test]
    fn a_programs_stack_is_at_least_5_kb() {
        const PROGRAM: u16 = ne::PROTMODE;
        const SELF: u16 = ne::SELFLOAD | ne::PROTMODE;
        const LIBRARY: u16 = ne::SELFLOAD | ne::LIBMODULE | ne::PROTMODE;
        for (flags, heap, asked, sp, stack, initial) in [
            (SELF, 0x400, 0x1000, 0, 0x1400, 0x1500),
            (SELF, 0x400, 0x4000, 0, 0x4000, 0x4100),
            (SELF, 0x200, 0x0800, 0, 0x1400, 0x1500),
            (SELF, 0x2000, 0x1000, 0, 0x1400, 0x1500),
            (SELF, 0x400, 0x1000, 0x1100, 0x1400, 0x1100),
            (SELF, 0x400, 0, 0, 0x1400, 0x1500),
            (LIBRARY, 0x400, 0x1000, 0, 0x1000, 0),
            (PROGRAM, 0x400, 0x0800, 0, 0x1400, 0x1500),
            (PROGRAM, 0x400, 0x4000, 0, 0x4000, 0x4100),
        ] {
            let case = format!("{flags:04X} {heap:04X} {asked:04X} {sp:04X}");
            let mut b = ne::Builder::new("PROG", flags);
            let data = b.segment(ne::SegmentSpec {
                data: vec![0; 0x20],
                flags: ne::SEG_DATA,
                alloc: 0x100,
                relocations: Vec::new(),
            });
            b.auto_data(data, heap, asked);
            b.initial_stack(data, sp);
            b.entry_point(data, 0);
            let parsed = ne::Module::parse(&b.build()).unwrap();
            let db = database(&parsed, "C:\\PROG.EXE");
            let word = |at: usize| u16::from_le_bytes([db[at], db[at + 1]]);
            assert_eq!(
                (word(0x10), word(0x12), word(0x18)),
                (heap, stack, initial),
                "{case}"
            );
        }
    }

    /// A module's file is named by its name and extension in any case,
    /// without the directory. An empty name, as of a path that ends in a
    /// backslash, names no file, not even that of a module with no path.
    #[test]
    fn a_module_is_loaded_from_its_files_name() {
        let kernel = Module16 {
            path: "C:\\WINDOWS\\SYSTEM\\KRNL386.EXE".to_string(),
            ..module("KERNEL", 0x10, 1, &[])
        };
        assert!(loaded_from(&kernel, "krnl386.exe"));
        assert!(!loaded_from(&kernel, "KRNL386"));
        let pathless = module("P", 0x20, 1, &[]);
        assert!(!loaded_from(&pathless, file_name_of("C:\\WINDOWS\\")));
    }
}
