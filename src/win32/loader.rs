//! Making a process of a program: its memory and tables, the program's
//! image at its image base (or relocated), the DLLs it imports, its
//! imports bound, its static TLS, its stack and its thread's TIB.
//!
//! DLLs are loaded here too, for the program and for LoadLibrary: the
//! built-in ones mapped where Windows 95 has them, and DLL files found on
//! the search path, mapped, relocated when their base is taken, and their
//! own imports loaded and bound in turn. Calling their entry points is
//! kernel32's (module.rs), once the loader is done.

use super::forwarders;
use super::heap::Heap;
use super::memory::{
    GRANULARITY, Memory, PAGE, PAGE_READONLY, PAGE_READWRITE, PRIVATE, SHARED, SYSTEM, USER,
    WRITABLE,
};
use super::stubs::{self, STUB};
use super::system::{self, SYSTEM_BLOCK_PAGES};
use super::thread;
use super::{FIRST_MISSING, MAX_MISSING, Module, Process};
use crate::bus::Bus;
use crate::cpu::Cpu;
use rust_dos_pe as pe;

/// A process needs at least this much extended memory to start.
pub const MIN_MEMORY: u32 = 0x40_0000;
/// The largest stack committed when the process starts; a larger reserve
/// stays reserved, with no pages behind it.
const MAX_STACK_COMMIT: u32 = 0x10_0000;
/// Where the TLS slot array is in the TIB (`fs:[2Ch]` points at it), and
/// how many slots it has, as on Windows 98 SE, whose TlsGetValue reads
/// the slot at `fs:[88h+4*index]`.
pub(crate) const TLS_ARRAY: u32 = 0x88;
pub(super) const TLS_SLOTS: u32 = 80;
/// Where the TIB has the thread's last error (GetLastError), as on
/// Windows 98 SE.
pub(crate) const TIB_LAST_ERROR: u32 = 0x60;
/// The address space the process heap can grow to.
const HEAP_RESERVE: u32 = 0x100_0000;

/// The TIB's fields.
const TIB_EXCEPTION_LIST: u32 = 0x00;
const TIB_STACK_TOP: u32 = 0x04;
const TIB_STACK_LIMIT: u32 = 0x08;
const TIB_SELF: u32 = 0x18;
pub(crate) const TIB_TLS_ARRAY: u32 = 0x2C;
/// The process's database, as Windows 95 has it (`process_block`).
pub(crate) const TIB_PROCESS: u32 = 0x30;

/// Where the process's database is: in the block of the command line,
/// after the ANSI one, in the shared arena. Of its fields only the
/// process heap at 18h is filled, which Windows 95 has there as Windows
/// NT has it in the PEB that fs:[30h] points to there: Wine's DLLs read
/// it so for GetProcessHeap.
pub(crate) fn process_block(command_line: u32) -> u32 {
    command_line + PAGE / 2
}
const PROCESS_HEAP: u32 = 0x18;

/// Where the program's module record is: the page after the Unicode
/// command line, in the same block. Windows 98 SE's KERNEL32 keeps one
/// for each module (its IMTE), and GetModuleHandleA(NULL) leaves EDX
/// pointing at the program's (fixtures/probe-getmodulehandle-edx).
/// Protections read it: that of Battle Isle: The Andosia War checks that
/// +8 is FFFFFFFFh and then changes SizeOfImage in the headers' copy at
/// +4. Only the fields the probe showed are filled. The probe compared
/// the copy's NT headers; the section table that follows them is copied
/// too, as far as the page holds it. Windows 95 wasn't probed, and gets
/// the same record.
///
/// | Offset | Field |
/// |---|---|
/// | 00h | 0 |
/// | 04h | a copy of the NT headers and the section table |
/// | 08h | FFFFFFFFh |
/// | 0Ch | the program's path, as GetModuleFileNameA gives it |
/// | 10h | its file name, in that path |
/// | 14h, 16h | the path's and the name's lengths, words |
/// | 24h | the image's base |
pub(crate) fn module_record(command_line: u32) -> u32 {
    command_line + 2 * PAGE
}
const RECORD_HEADERS: u32 = 0x04;
const RECORD_MARK: u32 = 0x08;
const RECORD_PATH: u32 = 0x0C;
const RECORD_NAME: u32 = 0x10;
const RECORD_PATH_LEN: u32 = 0x14;
const RECORD_BASE: u32 = 0x24;
/// Where the record's path and its headers' copy are, in its page.
const RECORD_PATH_AT: u32 = 0x40;
const RECORD_HEADERS_AT: u32 = 0x180;

/// Windows 95's directories, where the built-in DLLs are said to be and
/// which the search for a DLL goes through.
pub(crate) const WINDOWS_DIR: &str = "C:\\WINDOWS";
pub(crate) const SYSTEM_DIR: &str = "C:\\WINDOWS\\SYSTEM";
/// The fonts folder, which shows while the built-in Windows is on.
pub(crate) const FONTS_DIR: &str = "C:\\WINDOWS\\FONTS";
/// The INF folder, which shows while the built-in Windows is on.
pub(crate) const INF_DIR: &str = "C:\\WINDOWS\\INF";

/// What a module is (`Module::flags`): a built-in DLL, a DLL that stays
/// while the program runs (it came with the program, or for a built-in
/// one the system mapped it), one mapped as data, one whose imports
/// weren't loaded, one whose entry point returned TRUE to
/// DLL_PROCESS_ATTACH, and one that DisableThreadLibraryCalls was called
/// for.
pub(crate) const BUILTIN: u32 = 0x01;
pub(super) const STATIC: u32 = 0x02;
pub(crate) const DATAFILE: u32 = 0x04;
pub(super) const UNRESOLVED: u32 = 0x08;
pub(super) const ATTACHED: u32 = 0x10;
pub(super) const NO_THREAD_CALLS: u32 = 0x20;
/// A DLL of the folder the `windows_dll_folder` setting names, guest code
/// (`guest_file`): the functions it imports that the built-in DLLs lack
/// fail where it calls them, rather than ending the program.
pub(super) const GUEST: u32 = 0x40;
/// A DLL whose DLL_PROCESS_DETACH has started. It stays if a load takes
/// it again meanwhile, and isn't attached again.
pub(super) const DETACHED: u32 = 0x80;
/// A DLL targeting Windows before 4.0, for USER's dialog fonts.
pub(super) const WIN3_DLL: u32 = 0x100;

/// LoadLibraryExA's flags.
pub(super) const DONT_RESOLVE_DLL_REFERENCES: u32 = 0x01;
pub(super) const LOAD_LIBRARY_AS_DATAFILE: u32 = 0x02;
pub(super) const LOAD_WITH_ALTERED_SEARCH_PATH: u32 = 0x08;

/// The errors a load fails with (GetLastError).
const ERROR_FILE_NOT_FOUND: u32 = 2;
const ERROR_NOT_ENOUGH_MEMORY: u32 = 8;
const ERROR_BAD_FORMAT: u32 = 11;
const ERROR_GEN_FAILURE: u32 = 31;
const ERROR_PROC_NOT_FOUND: u32 = 127;
pub(super) const ERROR_DLL_INIT_FAILED: u32 = 1114;
pub(super) const ERROR_DLL_NOT_FOUND: u32 = 1157;

/// What the loader made: the process, and where the program starts.
pub struct Loaded {
    pub process: Process,
    pub entry: u32,
    pub stack_top: u32,
    /// The main thread's stack: the lowest address of its reserve, and
    /// its top.
    pub stack: (u32, u32),
}

/// Where Windows 3.1's VMM is in the Win16 process: the start of the shared
/// arena, 80000000h, as WIN386 has it in enhanced mode (Windows 95 has its
/// shared arena there instead). Measured on Windows for Workgroups 3.11 on
/// 86Box (tests/win16/data/win31-vmm/): VMM's pages, with its data, are
/// there from 80001000h on, open to level 3 and writable from there, VMM's
/// page directory among them at `WIN31_PAGE_DIRECTORY`. Windows 3.1
/// programs that run their own code at level 0 may read and write VMM's
/// pages and walk the page directory there; the shim `Win31Vmm` gives them
/// the pages up to the directory and the directory (`commit_win31_vmm`).
pub const WIN31_VMM: u32 = SHARED;

/// Where Windows 3.1's VMM maps its page directory (`WIN31_VMM`).
pub const WIN31_PAGE_DIRECTORY: u32 = WIN31_VMM + 0x3_8000;

/// The linear address space `reserve_win31_vmm` reserves.
const WIN31_VMM_LEN: u32 = 0x4_0000;

/// Reserve Windows 3.1's VMM's place (`WIN31_VMM`) in the Win16
/// process's memory, its address space alone: no page, no memory. The
/// TIB and the other blocks the shared arena holds come after it, so it
/// is free when a task with the shim `Win31Vmm` starts after others
/// (`commit_win31_vmm`).
fn reserve_win31_vmm(memory: &mut Memory) -> Option<()> {
    memory.reserve(Some(WIN31_VMM), WIN31_VMM_LEN, SHARED, SYSTEM)?;
    Some(())
}

/// Put Windows 3.1's VMM's pages in its place (`reserve_win31_vmm`): zeroed
/// pages from 80001000h up to the page directory, and the process's own
/// page directory at `WIN31_PAGE_DIRECTORY`, all writable and open to level
/// 3, as Windows for Workgroups 3.11 maps them. A known problem comes with
/// the writable directory: an entry a task writes there maps what it says,
/// so a page mapped twice, or one of another process, can go back to the
/// pool twice, or go out to the page file while another entry still maps it
/// (#3489). VMM's code isn't the built-in Windows', so its pages are zeros
/// where Windows 3.1 has VMM's data; what a program can find is that they
/// are there, and the page directory it walks. The pages come from the pool
/// and never go out to the page file, as the system's own don't. `NoPlace`
/// without the reservation, as in a process restored from a state saved
/// before it, whose shared arena may have blocks there; `NoMemory`, having
/// given back what it took, when the pool runs out. Each failure has a line
/// in the log.
pub fn commit_win31_vmm(
    memory: &mut Memory,
    bus: &mut crate::bus::Bus,
) -> Result<(), Win31VmmFailure> {
    let reserved = memory.region(WIN31_VMM).map(|r| (r.start, r.len));
    if reserved != Some((WIN31_VMM, WIN31_VMM_LEN)) {
        bus.log_string(
            "[W16] No Windows 3.1 VMM: its place at 80000000h isn't kept in this Win16 \
             process, one restored from a state saved before it was",
        );
        return Err(Win31VmmFailure::NoPlace);
    }
    let pages = WIN31_VMM + PAGE..WIN31_PAGE_DIRECTORY;
    let done = memory
        .commit(bus, pages.start, pages.end - pages.start, WRITABLE | USER)
        .and_then(|_| {
            let directory = memory.cr3;
            memory.map(bus, WIN31_PAGE_DIRECTORY, directory, WRITABLE | USER)
        });
    if done.is_none() {
        for page in pages.step_by(PAGE as usize) {
            memory.unmap(bus, page);
        }
        bus.log_string("[W16] No Windows 3.1 VMM: no memory left for its pages");
    }
    done.ok_or(Win31VmmFailure::NoMemory)
}

/// Why `commit_win31_vmm` couldn't put VMM's pages in place.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Win31VmmFailure {
    /// The Win16 process doesn't keep VMM's place: it was restored from
    /// a state saved before it did.
    NoPlace,
    /// The pool has no pages left for them.
    NoMemory,
}

/// Take Windows 3.1's VMM's pages away again (`commit_win31_vmm`), the
/// page directory's mapping too; its place stays kept.
pub fn release_win31_vmm(memory: &mut Memory, bus: &mut crate::bus::Bus) {
    for page in (WIN31_VMM + PAGE..=WIN31_PAGE_DIRECTORY).step_by(PAGE as usize) {
        memory.unmap(bus, page);
    }
}

/// Make the process of the program `path`, whose file is `file`, with
/// `environment`, whose PATH the search for its DLLs goes through; for
/// the Win16 process (`win16`), with Windows 3.1's VMM's place
/// (`WIN31_VMM`). Fails with a message for the user; then nothing is
/// left taken.
pub fn load(
    cpu: &mut Cpu,
    path: &str,
    line: &str,
    file: &[u8],
    environment: Vec<String>,
    win16: bool,
) -> Result<Loaded, LoadError> {
    let name = path
        .rsplit(['\\', '/', ':'])
        .next()
        .unwrap_or(path)
        .to_string();
    let mut image =
        pe::Image::load(file).map_err(|e| format!("{} can't be loaded: {}.", name, e))?;
    if image.headers.is_dll() {
        return Err(format!("{} is a DLL, not a program.", name).into());
    }
    let imports = image
        .imports()
        .map_err(|e| format!("{}'s imports can't be read: {}.", name, e))?;
    let mut memory = Memory::new(&mut cpu.bus).ok_or_else(|| {
        format!(
            "There isn't enough extended memory to run {} (it needs 4 MB).",
            name
        )
    })?;
    // The path as Windows keeps it, full and with backslashes, whatever
    // form the program was started with.
    let path = cpu.bus.disk.qualify_path(path).unwrap_or_else(|| path.to_string());
    let mut process = Process {
        name: name.clone(),
        path,
        environment,
        ..Process::default()
    };
    let loaded = build(cpu, &mut memory, &mut process, line, &mut image, &imports, win16);
    match loaded {
        Some(Ok(mut loaded)) => {
            process.memory = memory;
            loaded.process = process;
            Ok(loaded)
        }
        result => {
            memory.release(&mut cpu.bus);
            Err(match result {
                Some(Err(message)) => message,
                _ => out_of_memory(&name),
            })
        }
    }
}

/// `load`'s work once the memory is taken. None when it runs out. The
/// `Loaded` it returns has an empty process: the process is `process`.
fn build(
    cpu: &mut Cpu,
    memory: &mut Memory,
    process: &mut Process,
    line: &str,
    image: &mut pe::Image,
    imports: &[pe::ImportedDll],
    win16: bool,
) -> Option<Result<Loaded, LoadError>> {
    let name = process.name.clone();
    let bus = &mut cpu.bus;

    // The Win16 process: Windows 3.1's VMM's place, before anything else
    // takes the start of the shared arena.
    if win16 {
        reserve_win31_vmm(memory)?;
    }

    // The thread's TIB, and the system's tables.
    let tib = memory.reserve(None, GRANULARITY, SHARED, SYSTEM)?;
    memory.commit(bus, tib, PAGE, USER | WRITABLE)?;
    process.tib = tib;
    process.system = memory.pages(bus, SYSTEM_BLOCK_PAGES)?;
    system::build_tables(cpu, memory, process.system, tib)?;
    let bus = &mut cpu.bus;

    // KERNEL32, which has the system's own stubs, whatever the program
    // imports.
    map_builtin(bus, memory, process, 0)?;

    // The program, where it wants to be, or where there is room when its
    // relocations let it move.
    let (preferred, size) = (image.headers.image_base, image.headers.size_of_image);
    let base = match memory.reserve_image(Some(preferred), size, PRIVATE, SHARED) {
        Some(base) => base,
        None if image.headers.relocatable() => {
            let base = memory.reserve_image(None, size, PRIVATE, SHARED)?;
            if let Err(e) = image.relocate(base) {
                return Some(Err(format!("{} can't be relocated: {}.", name, e).into()));
            }
            base
        }
        None => {
            return Some(Err(format!(
                "{} must be loaded at {:08X}h, where Windows 95 has no room for it.",
                name, preferred
            )
            .into()));
        }
    };
    process.image_base = base;
    process.modules.insert(
        0,
        Module {
            name: name.to_string(),
            path: process.path.clone(),
            base,
            size,
            entry: 0,
            refs: 0,
            flags: STATIC,
            deps: Vec::new(),
        },
    );

    // Static TLS: the template's copy for the thread, in slot 0, which the
    // program finds in its index variable.
    let mut tls_block = None;
    match image.tls() {
        Ok(Some(tls)) => {
            let template = match image.tls_template(&tls) {
                Ok(template) => template,
                Err(e) => {
                    let message = format!("{}'s TLS directory is damaged: {}.", name, e);
                    return Some(Err(message.into()));
                }
            };
            let len = (template.len() as u32).max(1).next_multiple_of(PAGE);
            let block = memory.reserve(None, len, PRIVATE, SHARED)?;
            memory.commit(bus, block, len, USER | WRITABLE)?;
            memory.write(bus, block, &template)?;
            // (Relocated with the image, as the directory's addresses are.)
            let index = tls.index_address.wrapping_sub(base);
            if image.set_u32(index, 0).is_err() {
                return Some(Err(format!("{}'s TLS index is outside it.", name).into()));
            }
            if !tls.callbacks.is_empty() {
                bus.log_string("[W32] The program's TLS callbacks aren't called yet");
            }
            process.tls_used = 1;
            process.tls_template = template;
            tls_block = Some(block);
        }
        Ok(None) => {}
        Err(e) => {
            let message = format!("{}'s TLS directory is damaged: {}.", name, e);
            return Some(Err(message.into()));
        }
    }

    // The image's pages, writable where a section is.
    map_image(bus, memory, image, base, false)?;

    // The DLLs it imports, and its imports bound: the built-in functions'
    // stubs, and for the functions the built-in DLLs don't have yet, stubs
    // that say so.
    let mut loader = Loader {
        bus,
        memory,
        process,
        static_load: true,
        first_dir: String::new(),
        mapped: Vec::new(),
        raised: Vec::new(),
        importing: Vec::new(),
        forwarding: false,
    };
    loader.first_dir = directory_of(&loader.process.path);
    let descriptors = image.import_descriptors();
    match bind_imports(&mut loader, base, imports, descriptors, &name) {
        Ok(deps) => loader.process.modules[0].deps = deps,
        Err(e) if e.code == ERROR_NOT_ENOUGH_MEMORY => return None,
        Err(e) => return Some(Err(e)),
    }
    let bus = &mut cpu.bus;

    // The stack: the reserve in whole 64 KB, its top committed, and the
    // floor below it.
    let reserve = image.headers.stack_reserve.clamp(GRANULARITY, 0x100_0000);
    process.stack_reserve = reserve;
    *process.fiber_commit = image.headers.stack_commit;
    let headers = &image.headers;
    process.subsystem_version =
        (headers.major_subsystem as u32) << 16 | headers.minor_subsystem as u32;
    let (stack, stack_limit) = thread::reserve_stack(memory, bus, reserve, MAX_STACK_COMMIT)?;
    let stack_top = stack.1;

    // The idle loop's stack, which only interrupts use.
    let idle = memory.reserve(None, GRANULARITY, SHARED, SYSTEM)?;
    memory.commit(bus, idle, PAGE, USER | WRITABLE)?;
    process.idle_stack = idle + PAGE;

    // The process heap.
    let heap = memory.reserve(None, HEAP_RESERVE, PRIVATE, SHARED)?;
    process.heap = Heap::new(heap, HEAP_RESERVE, true);

    // The command line, in a block of the process's own: in ANSI, and
    // in the page after it in Unicode (GetCommandLineW). It is in the
    // shared arena with the process's database, as on Windows 98 SE,
    // where fs:[30h] and GetCommandLineA give addresses there (81719xxxh,
    // fixtures/probe-vwin32-int21dispatch). Protections tell Windows 95
    // from NT by that: a database below 2 GB is NT's PEB, which they walk.
    let data = memory.reserve(None, GRANULARITY, SHARED, SYSTEM)?;
    memory.commit(bus, data, 3 * PAGE, USER | WRITABLE)?;
    let mut line = crate::dosstr::to_bytes(line);
    line.truncate(PAGE as usize / 2 - 1);
    line.push(0);
    let wide = super::kernel32::ansi_to_wide(cpu, &line);
    let bus = &mut cpu.bus;
    memory.write(bus, data, &line)?;
    let wide: Vec<u8> = wide.iter().flat_map(|c| c.to_le_bytes()).collect();
    memory.write(bus, data + PAGE, &wide)?;
    process.command_line = data;
    memory.write_32(bus, process_block(data) + PROCESS_HEAP, process.heap.base)?;
    write_module_record(bus, memory, module_record(data), base, image, &process.path)?;

    // The TIB.
    for (field, value) in [
        (TIB_EXCEPTION_LIST, 0xFFFF_FFFF),
        (TIB_STACK_TOP, stack_top),
        (TIB_STACK_LIMIT, stack_limit),
        (TIB_SELF, tib),
        (TIB_TLS_ARRAY, tib + TLS_ARRAY),
        (TIB_PROCESS, process_block(data)),
    ] {
        memory.write_32(bus, tib + field, value)?;
    }
    if let Some(block) = tls_block {
        memory.write_32(bus, tib + TLS_ARRAY, block)?;
    }

    if image.headers.entry == 0 {
        return Some(Err(format!("{} has no entry point.", name).into()));
    }
    Some(Ok(Loaded {
        process: Process::default(),
        entry: base + image.headers.entry,
        stack_top,
        stack,
    }))
}

/// Map the pages of `image` at `base`, which is reserved for it, and
/// write the image there: writable where a section is, or with
/// `read_only` none of them.
fn map_image(
    bus: &mut Bus,
    memory: &mut Memory,
    image: &pe::Image,
    base: u32,
    read_only: bool,
) -> Option<()> {
    let size = image.headers.size_of_image;
    for page in (0..size).step_by(PAGE as usize) {
        let writable = !read_only
            && image
                .headers
                .sections
                .iter()
                .any(|s| s.writable() && page < s.rva + s.mapped_size() && s.rva < page + PAGE);
        let phys = memory.page(bus)?;
        memory.map_pageable(
            bus,
            base + page,
            phys,
            USER | if writable { WRITABLE } else { 0 },
        )?;
    }
    memory.write(bus, base, &image.data)
}

/// Writes the program's module record (`module_record`) at `record`, for
/// `image`, mapped at `base`, whose file is `path`. The headers' copy is
/// taken from `image`, which `map_image` wrote to the guest, so headers
/// that run past the image's end are cut short and don't fail the load.
fn write_module_record(
    bus: &mut Bus,
    memory: &mut Memory,
    record: u32,
    base: u32,
    image: &pe::Image,
    path: &str,
) -> Option<()> {
    // The NT headers and the section table, as far as the page holds.
    let data = &image.data;
    let word = |at: usize, offset: usize| {
        let at = at.saturating_add(offset);
        data.get(at..at.saturating_add(2))
            .map_or(0, |b| u16::from_le_bytes([b[0], b[1]]) as usize)
    };
    let nt = word(0x3C, 0) | word(0x3E, 0) << 16;
    let (sections, optional) = (word(nt, 6), word(nt, 20));
    let room = (PAGE - RECORD_HEADERS_AT) as usize;
    let end = nt.saturating_add((24 + optional + 40 * sections).min(room));
    let headers = &data[nt.min(data.len())..end.min(data.len())];
    memory.write(bus, record + RECORD_HEADERS_AT, headers)?;

    let mut path = crate::dosstr::to_bytes(path);
    path.truncate((RECORD_HEADERS_AT - RECORD_PATH_AT) as usize - 1);
    let name = path.iter().rposition(|&b| b == b'\\').map_or(0, |i| i + 1) as u32;
    let path_len = path.len() as u32;
    path.push(0);
    memory.write(bus, record + RECORD_PATH_AT, &path)?;

    for (field, value) in [
        (RECORD_HEADERS, record + RECORD_HEADERS_AT),
        (RECORD_MARK, 0xFFFF_FFFF),
        (RECORD_PATH, record + RECORD_PATH_AT),
        (RECORD_NAME, record + RECORD_PATH_AT + name),
        (RECORD_BASE, base),
    ] {
        memory.write_32(bus, record + field, value)?;
    }
    let lengths = path_len | (path_len - name) << 16;
    memory.write_32(bus, record + RECORD_PATH_LEN, lengths)
}

/// The command line of the Win32 program at `path` that DOS started, as
/// Windows 98 SE gives it (fixtures/probe-dos-command-line): its path in
/// 8.3 names, however it was typed, and the PSP's command tail, after a
/// blank if the tail doesn't start with one. The path is in quotes for a
/// program of the GUI subsystem, and for a console one if it has a
/// character beyond ASCII, which only a disk image's 8.3 names have. Such
/// characters stay in DOS's code page, where Windows gives ANSI (#5346).
///
/// One that a DOS program starts with EXEC, by the name `exec_name`, gets
/// that name as it is, and a GUI program the full path of it, in the case
/// it was given and from the current directory's long name.
pub fn dos_command_line(cpu: &mut Cpu, path: &str, exec_name: Option<&str>) -> String {
    use super::kernel32::path::{full_path, short_path};
    let gui = cpu.peek_program_file(path).is_some_and(|file| {
        pe::Headers::parse(&file).is_ok_and(|h| h.subsystem == pe::SUBSYSTEM_GUI)
    });
    let name = match exec_name {
        None => short_path(cpu, path),
        Some(name) if !gui => name.to_string(),
        Some(name) => {
            let (drive, rest) = match name.get(1..2) {
                Some(":") => name.split_at(2),
                _ => ("", name),
            };
            if rest.starts_with(['\\', '/']) {
                full_path(cpu, name)
            } else {
                let current = crate::interrupts::lfn::long_path(cpu, &format!("{drive}."));
                // The 8.3 one where the program couldn't use the long one
                // (`dos_module_path`), which no probe has shown on Windows.
                match crate::dosstr::from_bytes(&crate::dosstr::to_bytes(&current)) == current {
                    true => full_path(cpu, &format!("{current}\\{rest}")),
                    false => short_path(cpu, path),
                }
            }
        }
    };
    let mut tail = dos_command_tail(cpu);
    if !tail.starts_with(' ') {
        tail.insert(0, ' ');
    }
    match gui || !name.is_ascii() {
        true => format!("\"{name}\"{tail}"),
        false => format!("{name}{tail}"),
    }
}

/// The path that GetModuleFileNameA gives a Win32 program that DOS
/// started as `path`: its long names, in upper case, also when it was
/// started by its 8.3 ones, as Windows 98 SE gives it
/// (fixtures/probe-dos-command-line). `path` itself if the drive doesn't
/// find the file by the bytes that the program gets of that one: a
/// character beyond U+00FF is a "?" there (`dosstr::to_bytes`).
pub fn dos_module_path(cpu: &mut Cpu, path: String) -> String {
    let long = crate::interrupts::lfn::long_path(cpu, &path).to_ascii_uppercase();
    let given = crate::dosstr::from_bytes(&crate::dosstr::to_bytes(&long));
    match cpu.bus.disk.is_program_file(&given) {
        true => given,
        false => path,
    }
}

/// The command tail in the current PSP, as DOS gave it to the program:
/// the arguments, with the blank before them.
pub fn dos_command_tail(cpu: &mut Cpu) -> String {
    let psp = cpu.current_psp as usize * 16;
    let len = (cpu.bus.read_8(psp + 0x80) as usize).min(0x7E);
    let tail: Vec<u8> = (0..len).map(|i| cpu.bus.read_8(psp + 0x81 + i)).collect();
    crate::dosstr::from_bytes(&tail)
}

/// A stub for `function` of the built-in DLL `dll`, which it doesn't have
/// yet: calling it ends the program, saying what it needed, or fails the
/// call when guest code calls it (`super::missing`), the stub popping the
/// `arg_bytes` of a stdcall function. Returns the stub's address. Err
/// when the process has all the stubs its ids have room for
/// (`MAX_MISSING`), saying so, or there is no memory for the stub.
fn missing_stub(
    bus: &mut Bus,
    memory: &mut Memory,
    process: &mut Process,
    importer: &str,
    dll: &str,
    function: &str,
    arg_bytes: u16,
) -> Result<u32, LoadError> {
    let index = process.missing.len() as u32;
    if index >= MAX_MISSING {
        return Err(LoadError {
            code: ERROR_PROC_NOT_FOUND,
            message: format!(
                "{} needs {}.{}, which the built-in Windows doesn't have, and the \
                 process has used all its {} stubs of such functions.",
                importer, dll, function, MAX_MISSING
            ),
        });
    }
    missing_stub_at(bus, memory, process, index, dll, function, arg_bytes)
        .ok_or_else(|| out_of_memory(importer))
}

/// `missing_stub`'s stub at its place `index` among the process's, which
/// has room for it.
fn missing_stub_at(
    bus: &mut Bus,
    memory: &mut Memory,
    process: &mut Process,
    index: u32,
    dll: &str,
    function: &str,
    arg_bytes: u16,
) -> Option<u32> {
    let at = index * STUB;
    if at.is_multiple_of(PAGE) {
        if index == 0 {
            process.missing_base = memory.reserve(None, MAX_MISSING * STUB, SHARED, SYSTEM)?;
        }
        memory.commit(bus, process.missing_base + at, PAGE, USER)?;
        let page = memory.translate(bus, process.missing_base + at)?;
        process.stub_pages.push(page >> 12);
    }
    let address = process.missing_base + at;
    let id = FIRST_MISSING + index;
    let stub = match u8::try_from(arg_bytes / 4) {
        Ok(args) if args > 0 => stubs::stub(id, args, stubs::Conv::Stdcall),
        _ => stubs::stub(id, 0, stubs::Conv::Cdecl),
    };
    memory.write(bus, address, &stub)?;
    process
        .missing
        .push((dll.to_string(), function.to_string()));
    Some(address)
}

/// Why a load failed: the error LoadLibrary gives, and the message the
/// program that can't start ends with.
pub(crate) struct LoadError {
    /// The error, or 0 when only the message says what is wrong.
    pub code: u32,
    pub message: String,
}

impl From<String> for LoadError {
    fn from(message: String) -> Self {
        LoadError { code: 0, message }
    }
}

impl From<LoadError> for String {
    fn from(error: LoadError) -> Self {
        error.message
    }
}

fn out_of_memory(name: &str) -> LoadError {
    LoadError {
        code: ERROR_NOT_ENOUGH_MEMORY,
        message: format!("There isn't enough extended memory to run {}.", name),
    }
}

/// A load of DLLs into a process: what it works on, and what it did.
pub(super) struct Loader<'a> {
    pub bus: &'a mut Bus,
    pub memory: &'a mut Memory,
    pub process: &'a mut Process,
    /// Whether the DLLs come with the program, which keeps them while it
    /// runs, rather than with LoadLibrary.
    pub static_load: bool,
    /// The directory searched first: the program's, or with
    /// LOAD_WITH_ALTERED_SEARCH_PATH the DLL's.
    pub first_dir: String,
    /// The DLLs it mapped, each after the DLLs it imports from: the order
    /// their entry points learn they are loaded in.
    pub mapped: Vec<u32>,
    /// The modules loaded before whose count it raised.
    pub raised: Vec<u32>,
    /// The built-in DLLs whose Windows 98 imports it is loading
    /// (`load_builtin`), by their places in `stubs::DLLS`: OPENGL32.DLL
    /// and GLU32.DLL import each other.
    pub importing: Vec<usize>,
    /// Whether it is loading a DLL that a forwarder file's export leads
    /// to (`resolve_export`), which settles MSVCRT.DLL's filter itself.
    pub forwarding: bool,
}

/// A function a module exports, as it is asked for.
#[derive(Clone, Debug, Hash)]
pub(super) enum Wanted {
    Name(String),
    Ordinal(u16),
}

impl std::fmt::Display for Wanted {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            Wanted::Name(name) => write!(f, "{}", name),
            Wanted::Ordinal(ordinal) => write!(f, "#{}", ordinal),
        }
    }
}

/// Where an export leads: an address, or another DLL's export, as
/// "DLL.Function" or "DLL.#ordinal".
enum Target {
    Address(u32),
    Forward(String),
}

/// The file name a module is known by: `name` without its directory,
/// with ".DLL" added when it has no extension (a final dot says it has
/// none), in capitals.
pub(super) fn module_file_name(name: &str) -> String {
    let file = name.rsplit(['\\', '/', ':']).next().unwrap_or(name);
    let file = file.trim_end_matches(' ');
    let file = match file.strip_suffix('.') {
        Some(bare) => bare.to_string(),
        None if !file.contains('.') && !file.is_empty() => format!("{}.DLL", file),
        None => file.to_string(),
    };
    file.to_ascii_uppercase()
}

/// The file the path `name` names as a module: qualified, with its file
/// name as `module_file_name` gives it, so ".DLL" is added when it has
/// no extension. Windows adds it before it looks for a loaded module, so
/// `C:\GAME\WINDOW` names the WINDOW.DLL loaded from there (#2755).
pub(super) fn module_path(disk: &crate::disk::DiskController, name: &str) -> Option<String> {
    let path = disk.qualify_path(name.trim_end_matches(' '))?;
    Some(join(&directory_of(&path), &module_file_name(name)))
}

/// Whether a module loaded from the qualified DOS path `module` is the
/// file at the qualified DOS path `path`, whose `file_key` is `key`:
/// spelled alike, or one file by another of its names (a long name and
/// its 8.3 alias), in a host folder or on a disk image, as VFAT finds
/// one directory entry through each.
pub(super) fn same_file(
    disk: &crate::disk::DiskController,
    path: &str,
    key: u64,
    module: &str,
) -> bool {
    path.eq_ignore_ascii_case(module) || disk.file_key(module) == key
}

/// The directory of the DOS path `path`, without a final backslash. DOS
/// and Windows take `/` for a backslash, as programs that build a path
/// from parts may write it (Metal Marines' setup starts the game as
/// `D:/METAL.EXE`); the directory has backslashes.
pub(crate) fn directory_of(path: &str) -> String {
    match path.rfind(['\\', '/']) {
        Some(i) => path[..i].replace('/', "\\"),
        None => String::new(),
    }
}

/// `dir` and `file` joined with a backslash.
fn join(dir: &str, file: &str) -> String {
    if dir.ends_with('\\') {
        format!("{}{}", dir, file)
    } else {
        format!("{}\\{}", dir, file)
    }
}

/// The DLL file `name` (`file` without its directory) on the disks: the
/// path it names, or without one the first found in the program's
/// directory, the current directory, the system and Windows directories
/// and the directories in PATH, as Windows 95 searches. Its full DOS path.
fn find_file(l: &Loader, name: &str, file: &str) -> Option<String> {
    let disk = &l.bus.disk;
    if name.contains(['\\', '/', ':']) {
        // The path `load_module` looks for a loaded module at, so the
        // module is found again by the path it was loaded from.
        let path = module_path(disk, name)?;
        let loads = disk.is_file(&path) && crate::wrappers::at(l.bus, &path).is_none();
        return loads.then_some(path);
    }
    search_path(l, file)
}

/// A bare name reuses the most recently loaded module, even when it
/// came from a folder outside the search path. Otherwise keep a copy
/// installed by the application ahead of the partial built-in runtime.
fn use_mfc42_fallback(l: &Loader, name: &str, has_path: bool, datafile: bool) -> bool {
    if !has_path
        && let Some(m) = l.process.modules.iter().rev().find(|m| {
            m.name.eq_ignore_ascii_case("MFC42.DLL") && (datafile || m.flags & DATAFILE == 0)
        })
    {
        return m.flags & BUILTIN != 0;
    }
    find_file(l, name, "MFC42.DLL").is_none_or(|p| l.bus.disk.is_system_entry(&p))
}

/// Whether `name` is a relative path with a folder in it, such as
/// `mPlugins\Basic.x32`, which Windows 98 searches for: no drive, no
/// root, a separator, and a first folder other than `.` or `..`. A path
/// that starts with `.\` or `..\` names a file from the current
/// directory alone (fixtures/probe-loadlibrary-relative, cases C and N).
fn relative_with_folder(name: &str) -> bool {
    let first = name.split(['\\', '/']).next().unwrap_or("");
    name.contains(['\\', '/']) && !name.contains(':') && !matches!(first, "" | "." | "..")
}

/// The first file `relative` names in a folder of the DLL search path, as
/// `find_file` searches for a bare name: Windows appends a relative path
/// to each folder of the search path in turn (Microsoft's LoadLibraryEx
/// reference, Remarks). Its full DOS path. A known wrapper is passed over
/// for a bare name. One that a relative path names is found, as
/// `load_module` gives the DLL it stands in for once it has the full path.
fn search_path(l: &Loader, relative: &str) -> Option<String> {
    let disk = &l.bus.disk;
    let mut dirs = vec![l.first_dir.clone()];
    dirs.extend(disk.qualify_directory("X"));
    dirs.push(SYSTEM_DIR.to_string());
    dirs.push(WINDOWS_DIR.to_string());
    if let Some(path) = super::variable_value(&l.process.environment, "PATH") {
        dirs.extend(
            path.split(';')
                .map(str::trim)
                .filter(|d| !d.is_empty())
                .map(str::to_string),
        );
    }
    dirs.into_iter()
        .filter(|d| !d.is_empty())
        .map(|d| join(&d, relative))
        // The fallback must not hide a DLL later in the search path.
        .find(|p| {
            let fallback = relative == super::iphlpapi::DLL.name
                || relative.eq_ignore_ascii_case(super::mfc42::DLL.name);
            disk.is_file(p)
                && (!fallback || !disk.is_system_entry(p))
                && (relative.contains('\\') || crate::wrappers::at(l.bus, p).is_none())
        })
        .and_then(|p| disk.qualify_path(&p))
}

/// The DLL file `bytes`, read from `path`, as the game fixes for it patch
/// it before it loads, or None when none applies. Each fix for a DLL of
/// this name, but in another version, gets a line in the log.
fn patch_library(bus: &mut Bus, path: &str, bytes: &[u8]) -> Option<Vec<u8>> {
    let patched = super::patch_at_load(bus, path, bytes);
    if bus.game_fixes {
        let misses =
            crate::game_fixes::library_misses(path, bytes, |fix| bus.game_fix_enabled(fix));
        for fix in misses {
            bus.log_string(&format!(
                "[game fix] {}: {} isn't the version of the file that the fix is for",
                fix.name, path
            ));
        }
    }
    patched
}

/// The contents of the file at the DOS path `path`, a module to load:
/// reading what the loader reads takes the drive's time
/// (`diskio::program_image_len`).
fn read_file(bus: &mut Bus, path: &str) -> Option<crate::memfs::Bytes> {
    let bytes = bus.disk.file_data(path)?.read().ok()?;
    if let Some(drive) = bus.disk.drive_of(path) {
        let key = bus.disk.file_key(path);
        let access = crate::disknoise::Access::File { write: false, key };
        let image = crate::diskio::program_image_len(&bytes, true) as u32;
        bus.drive_activity(drive, crate::diskio::OPEN_BYTES + image, access);
        bus.cd_path_read(path, image);
    }
    Some(bytes)
}

/// The error a file that isn't an image Windows 95 can load gives: one
/// with no PE header is in a bad format, and Windows 95 fails one whose
/// PE header it can't take with ERROR_GEN_FAILURE, as Wine's tests found.
fn bad_image_error(file: &[u8]) -> u32 {
    let at = |i: usize| {
        file.get(i..i + 4)
            .map(|b| u32::from_le_bytes(b.try_into().unwrap()))
    };
    let pe = file
        .starts_with(b"MZ")
        .then(|| at(0x3C))
        .flatten()
        .and_then(|offset| file.get(offset as usize..offset as usize + 4));
    if pe == Some(b"PE\0\0") {
        ERROR_GEN_FAILURE
    } else {
        ERROR_BAD_FORMAT
    }
}

/// Map the built-in DLL `index` where Windows 95 has it, read only, to
/// stay while the program runs: for the program's imports and the system's
/// own needs, whose objects' methods are in the image. Its base.
pub(crate) fn map_builtin(
    bus: &mut Bus,
    memory: &mut Memory,
    process: &mut Process,
    index: usize,
) -> Option<u32> {
    let base = attach_builtin(bus, memory, process, index)?;
    if let Some(m) = process.modules.iter_mut().find(|m| m.base == base) {
        m.flags |= STATIC;
    }
    Some(base)
}

/// Old D3DRM images already reserve the entire 64 KiB image range.
/// Back only the extra RX page in that same reservation. A detached
/// DLL can still have its mapping, so reattachment needs this too.
pub(super) fn extend_d3drm(
    bus: &mut Bus,
    memory: &mut Memory,
    stub_pages: &mut Vec<u32>,
    base: u32,
    data: &[u8],
) -> Option<()> {
    for page in [stubs::RM_TEXT2, stubs::RM_TEXT3] {
        extend_d3drm_by(bus, memory, stub_pages, base, page, data)?;
    }
    Some(())
}

fn extend_d3drm_by(
    bus: &mut Bus,
    memory: &mut Memory,
    stub_pages: &mut Vec<u32>,
    base: u32,
    page: u32,
    data: &[u8],
) -> Option<()> {
    let at = base + page;
    let r = memory.region(at)?;
    if r.start != base || r.kind != super::memory::MEM_IMAGE || r.end() < at + PAGE {
        return None;
    }
    if let Some(phys) = memory.translate(bus, at) {
        if !stub_pages.contains(&(phys >> 12)) {
            return None;
        }
        return memory
            .set_protection(bus, at, super::memory::PAGE_EXECUTE_READ)
            .then_some(());
    }
    if memory.entry(bus, at).is_some_and(|entry| entry != 0) {
        return None;
    }
    let bytes = data.get(page as usize..(page + PAGE) as usize)?;
    memory.commit(bus, at, PAGE, USER)?;
    memory.write(bus, at, bytes)?;
    memory
        .set_protection(bus, at, super::memory::PAGE_EXECUTE_READ)
        .then_some(())?;
    stub_pages.push(memory.translate(bus, at)? >> 12);
    Some(())
}

/// Put the built-in DLL `index` in the process if it isn't there, as a
/// module nothing holds yet. One whose last reference went is still mapped
/// (`unmap`), and starts again: its image as it was, its variables filled.
fn attach_builtin(
    bus: &mut Bus,
    memory: &mut Memory,
    process: &mut Process,
    index: usize,
) -> Option<u32> {
    let dll = stubs::DLLS[index];
    if let Some(m) = process.modules.iter().find(|m| m.base == dll.base) {
        return Some(m.base);
    }
    let built = stubs::image(index, bus.win32.os);
    // The older image of it that a loaded state had, which every process
    // gets since (stub_tables.rs), or the one built from its table.
    let data = match super::stub_tables::shared(bus, index) {
        Some(bytes) => bytes.to_vec(),
        None => built.data.clone(),
    };
    // An older image also gets the pages of the variables added since.
    // KERNEL32 has no variables, and an older one of it keeps the size its
    // header gives: only the image of now has Windows' (`stubs::Shape`).
    let size = if stubs::has_shape(dll) {
        data.len() as u32
    } else {
        built.headers.size_of_image.max(data.len() as u32)
    };
    let zeros = |bytes: &[u8]| bytes.iter().all(|&b| b == 0);
    // Its own region, of an earlier load, starts at its base and has stub
    // pages. Anything else of the process's at this address keeps it, and
    // the load fails.
    let mapped = memory.region(dll.base).is_some_and(|r| r.start == dll.base)
        && memory
            .translate(bus, dll.base)
            .is_some_and(|phys| process.stub_pages.contains(&(phys >> 12)));
    if !mapped {
        memory.reserve_image(Some(dll.base), size, SHARED, SYSTEM)?;
    }
    // A mapping from a state of an older build can have fewer pages, in
    // the same reservation.
    if memory.region(dll.base)?.end() < dll.base + size {
        return None;
    }
    for page in (dll.base..dll.base + size).step_by(PAGE as usize) {
        if memory.entry(bus, page).is_none_or(|entry| entry == 0) {
            // Most of KERNEL32's image is zeros, as it has the size of
            // Windows' (`stubs::Shape`). Each process has an image of its
            // own, so those pages take no physical memory until a program
            // reads them. No call comes from one, so the search for a
            // call's page (`in_stub_page`) leaves them out.
            let at = (page - dll.base) as usize;
            if stubs::has_shape(dll) && zeros(&data[at..data.len().min(at + PAGE as usize)]) {
                memory.commit_paged(bus, page, PAGE, PAGE_READONLY)?;
                continue;
            }
            memory.commit(bus, page, PAGE, USER)?;
            process.stub_pages.push(memory.translate(bus, page)? >> 12);
        }
    }
    // Read only but for its variables, which can be where an older image
    // has its exports.
    for section in built.headers.sections.iter().filter(|s| s.writable()) {
        let end = section.rva + section.mapped_size();
        for page in (section.rva..end).step_by(PAGE as usize) {
            if !memory.set_protection(bus, dll.base + page, PAGE_READWRITE) {
                return None;
            }
        }
    }
    if dll.name == "D3DRM.DLL" {
        extend_d3drm(bus, memory, &mut process.stub_pages, dll.base, &data)?;
    }
    // A write to a page in the page file would keep its zeros there.
    for (i, bytes) in data.chunks(PAGE as usize).enumerate() {
        let page = dll.base + i as u32 * PAGE;
        if zeros(bytes) {
            memory.zero(bus, page, bytes.len() as u32);
        } else {
            memory.write(bus, page, bytes)?;
        }
    }
    super::stub_tables::attached(bus, process, index);
    process.modules.push(Module {
        name: dll.name.to_string(),
        path: join(SYSTEM_DIR, dll.name),
        base: dll.base,
        size,
        entry: 0,
        refs: 0,
        flags: BUILTIN,
        deps: Vec::new(),
    });
    // Its variables: for a process that runs already (LoadLibrary);
    // `create_process` fills those of the DLLs a program starts with.
    // Every caller holds the process's memory apart from it, as `memory`,
    // and an init writes through `process.memory`, so it goes back for
    // the call.
    if !process.threads.is_empty()
        && let Some(init) = dll.init
    {
        std::mem::swap(memory, &mut process.memory);
        let filled = init(bus, process);
        std::mem::swap(memory, &mut process.memory);
        if filled.is_none() {
            process.modules.pop();
            term_builtin(bus, memory, process, dll.base);
            return None;
        }
    }
    Some(dll.base)
}

/// Load the module `name` for `importer` (the program, or a DLL that
/// imports from it), as LoadLibraryExA with `flags` does: a built-in DLL,
/// one loaded already (its count raised), or the DLL file found on the
/// search path, mapped, and unless the flags say otherwise its imports
/// loaded and bound. Its base.
pub(super) fn load_module(
    l: &mut Loader,
    name: &str,
    flags: u32,
    importer: &str,
) -> Result<u32, LoadError> {
    // A relative path with a folder in it, as the mTropolis player loads
    // its plug-ins (`mPlugins\Basic.x32`, beside the program): the first
    // file it names along the search path, loaded by that full path. Its
    // file name is the one `module_file_name` gives, so `SUB\DEP` looks
    // for SUB\DEP.DLL, as a full path does (#2755).
    if relative_with_folder(name) {
        let relative = join(&directory_of(name), &module_file_name(name));
        if let Some(path) = search_path(l, &relative) {
            return load_module(l, &path, flags, importer);
        }
    }
    let file = module_file_name(name);
    let datafile = flags & LOAD_LIBRARY_AS_DATAFILE != 0;

    // A path names that file alone. One into the system directory can
    // name a built-in DLL, and one into the Windows directory a file
    // that Windows keeps there (TWAIN_32.DLL). A path anywhere else
    // names a file of the program's own, which no built-in DLL stands
    // in for: programs try optional DLLs this way, as LithTech games do
    // with a language DLL (CRESL.DLL) in the TEMP directory, and when
    // the file isn't there Windows fails the load just the same.
    let has_path = name.contains(['\\', '/', ':']);
    let qualified = if has_path {
        l.bus.disk.qualify_path(name.trim_end_matches(' '))
    } else {
        None
    };
    let directory = qualified.as_deref().map(directory_of);
    let in_directory = |dir: &str| {
        directory
            .as_deref()
            .is_some_and(|d| d.eq_ignore_ascii_case(dir))
    };
    let in_system = in_directory(SYSTEM_DIR);
    let own_file = has_path && !in_system && !in_directory(WINDOWS_DIR);
    let not_found = || LoadError {
        code: if datafile {
            ERROR_FILE_NOT_FOUND
        } else {
            ERROR_DLL_NOT_FOUND
        },
        message: if own_file {
            format!("{} needs {}, and there is no such file.", importer, name)
        } else if super::glide::is_glide(&file) {
            format!(
                "{} needs {}, which the built-in Windows has with a 3dfx card \
                 alone (the voodoo setting).",
                importer, name
            )
        } else if from_windows_98(&file) {
            format!(
                "{} needs {}, a DLL of Windows 98: windows_version=98 has it.",
                importer, name
            )
        } else {
            format!(
                "{} needs {}, which the built-in Windows doesn't have yet.",
                importer, name
            )
        },
    };
    if file.is_empty() {
        return Err(not_found());
    }

    // A known wrapper by its path, in the Windows directory too: the DLL
    // it stands in for, by its name. One in the system directory has that
    // DLL's own path, which finds the built-in one below.
    if has_path
        && !in_system
        && let Some(path) = module_path(&l.bus.disk, name)
        && let Some(wrapper) = crate::wrappers::at(l.bus, &path)
    {
        crate::wrappers::left_out(l.bus, &path, wrapper);
        // From the system directory: another file of that name, in some
        // other folder, isn't what the path names.
        return load_module(l, &join(SYSTEM_DIR, &file), flags, importer);
    }

    // A built-in DLL, by its name alone or in the system directory. Under
    // Windows 98 SE one that isn't in the process is mapped as data from
    // its file (`builtin_as_data`).
    // A supplied IPHLPAPI or URLMON can have other exports. For a bare name,
    // let the normal lookup below reuse a copy loaded by full path,
    // even from outside the search path.
    let builtin = builtin_for(l.bus, &file).filter(|_| {
        if file == super::mfc42::DLL.name {
            return use_mfc42_fallback(l, name, has_path, datafile);
        }
        if !supplied_wins(&file) {
            return true;
        }
        if !has_path && l.process.module(&file).is_some() {
            return false;
        }
        find_file(l, name, &file).is_none_or(|p| l.bus.disk.is_system_entry(&p))
    });
    if let Some(index) = builtin.filter(|_| !has_path || in_system) {
        let attached = l
            .process
            .modules
            .iter()
            .any(|m| m.base == stubs::DLLS[index].base);
        let applies = super::system_imports::applies(super::version::shown(&l.bus.win32));
        if datafile && !attached && applies {
            return builtin_as_data(l, index, &file, importer);
        }
        return load_builtin(l, index, flags).ok_or_else(|| out_of_memory(importer));
    }

    // One loaded already. A bare name is known by its file name, and
    // names the module of that name loaded last. A path names that file
    // alone: Windows 95 loads C:\B\X.DLL as a module of its own while
    // C:\A\X.DLL is loaded (#2681), as InstallShield 7 does with the
    // ISRT.DLL of its engine and then the one of the setup's script.
    let disk = &l.bus.disk;
    let named = has_path.then(|| module_path(disk, name)).flatten();
    let wanted = named.as_deref().map(|p| (p, disk.file_key(p)));
    let loaded = l.process.modules.iter_mut().rev().find(|m| {
        let at_path = wanted.is_some_and(|(p, key)| same_file(disk, p, key, &m.path));
        let by_name = !has_path && m.name.eq_ignore_ascii_case(&file);
        (at_path || by_name) && (datafile || m.flags & DATAFILE == 0)
    });
    if let Some(m) = loaded {
        if m.flags & STATIC == 0 {
            m.refs += 1;
            if !l.mapped.contains(&m.base) {
                l.raised.push(m.base);
            }
        }
        return Ok(m.base);
    }

    // On the disks, or else in the `windows_dll_folder` folder, as if it
    // were in the system directory.
    let (path, bytes, guest) = match find_file(l, name, &file) {
        Some(path) => {
            let bytes = read_file(l.bus, &path).ok_or_else(not_found)?;
            let patched = if datafile {
                None
            } else {
                patch_library(l.bus, &path, &bytes)
            };
            (path, patched.map_or(bytes, Into::into), false)
        }
        None if !has_path || in_system => {
            let host = guest_file(l.bus, &file).ok_or_else(not_found)?;
            let bytes = std::fs::read(&host).map_err(|_| not_found())?;
            l.bus.log_string(&format!(
                "[W32] {} loads {} from {}",
                importer,
                file,
                host.display()
            ));
            (join(SYSTEM_DIR, &file), bytes.into(), true)
        }
        None => return Err(not_found()),
    };
    let mut image = pe::Image::load(&bytes).map_err(|e| LoadError {
        code: bad_image_error(&bytes),
        message: format!("{} can't be loaded: {}.", file, e),
    })?;
    let (preferred, size) = (image.headers.image_base, image.headers.size_of_image);
    if size == 0 {
        return Err(LoadError {
            code: bad_image_error(&bytes),
            message: format!("{} can't be loaded: it is empty.", file),
        });
    }

    // As data: the image as it is, where there is room.
    if datafile {
        return map_as_data(l, &image, true, file, path, importer);
    }

    // Where it wants to be, in the private or the shared arena, or
    // relocated where there is room.
    let base = match l.memory.reserve_image(Some(preferred), size, PRIVATE, SYSTEM) {
        Some(base) => base,
        None if image.headers.relocatable() => {
            let base = l
                .memory
                .reserve_image(None, size, PRIVATE, SHARED)
                .ok_or_else(|| out_of_memory(importer))?;
            if let Err(e) = image.relocate(base) {
                l.memory.unreserve(base);
                return Err(LoadError {
                    code: ERROR_BAD_FORMAT,
                    message: format!("{} can't be relocated: {}.", file, e),
                });
            }
            base
        }
        None => {
            return Err(LoadError {
                code: ERROR_NOT_ENOUGH_MEMORY,
                message: format!(
                    "{} must be loaded at {:08X}h, where Windows 95 has no room for it.",
                    file, preferred
                ),
            });
        }
    };
    // Windows 98 SE loads a module's imports, and a DLL's entry point
    // runs, with DONT_RESOLVE_DLL_REFERENCES as without it: QUARTZ.DLL
    // and NOTEPAD.EXE bring their imports, and MSVCRT.DLL's entry point
    // sets its filter (fixtures/probe-system-imports).
    let ignored = super::system_imports::applies(super::version::shown(&l.bus.win32));
    let resolve = flags & DONT_RESOLVE_DLL_REFERENCES == 0 || ignored;
    let entry = if image.headers.is_dll() && image.headers.entry != 0 && resolve {
        base + image.headers.entry
    } else {
        0
    };
    let mut module_flags = if l.static_load { STATIC } else { 0 };
    let version = (image.headers.major_subsystem, image.headers.minor_subsystem);
    if version != (0, 0) && version.0 < 4 {
        module_flags |= WIN3_DLL;
    }
    if !resolve {
        module_flags |= UNRESOLVED;
    }
    if guest {
        module_flags |= GUEST;
    }
    l.process.modules.push(Module {
        name: file.clone(),
        path,
        base,
        size,
        entry,
        refs: 1,
        flags: module_flags,
        deps: Vec::new(),
    });
    map_image(l.bus, l.memory, &image, base, false).ok_or_else(|| out_of_memory(importer))?;

    if resolve {
        let imports = image.imports().map_err(|e| LoadError {
            code: ERROR_BAD_FORMAT,
            message: format!("{}'s imports can't be read: {}.", file, e),
        })?;
        let descriptors = image.import_descriptors();
        let deps = bind_imports(l, base, &imports, descriptors, &file)?;
        if let Some(m) = l.process.modules.iter_mut().find(|m| m.base == base) {
            m.deps = deps;
        }
        dll_tls(l, &image, &file)?;
    }

    // After the DLLs it imports from, which it needs first.
    if let Some(i) = l.process.modules.iter().position(|m| m.base == base) {
        let module = l.process.modules.remove(i);
        l.process.modules.push(module);
    }
    l.mapped.push(base);
    Ok(base)
}

/// Map the DLL `image`, the file `path`, as data for `l`: the image as it
/// is, at its preferred base if `preferred` and there is room there, as a
/// module of its own that runs nothing and that GetModuleHandle doesn't
/// find. Its base.
fn map_as_data(
    l: &mut Loader,
    image: &pe::Image,
    preferred: bool,
    file: String,
    path: String,
    importer: &str,
) -> Result<u32, LoadError> {
    let (wanted, size) = (image.headers.image_base, image.headers.size_of_image);
    let base = preferred
        .then(|| l.memory.reserve_image(Some(wanted), size, PRIVATE, SHARED))
        .flatten()
        .or_else(|| l.memory.reserve_image(None, size, PRIVATE, SHARED))
        .ok_or_else(|| out_of_memory(importer))?;
    map_image(l.bus, l.memory, image, base, true).ok_or_else(|| out_of_memory(importer))?;
    l.process.modules.push(Module {
        name: file,
        path,
        base,
        size,
        entry: 0,
        refs: 1,
        flags: DATAFILE,
        deps: Vec::new(),
    });
    Ok(base)
}

/// LoadLibraryEx of the built-in DLL `index`, the file `file`, with
/// LOAD_LIBRARY_AS_DATAFILE, while it isn't in the process: its file in
/// the system directory, the drive's own if it has one and else the one
/// the built-in Windows shows there (`stubs::file`), mapped as data, as
/// Windows maps a DLL loaded that way, with no imports and no entry point
/// (fixtures/probe-system-imports, the `data` step: QUARTZ.DLL brings
/// nothing, and GetModuleHandle doesn't find it). It goes elsewhere than
/// the built-in DLL's base, which a later plain load takes. One mapped as
/// data already gets a reference more. Its base.
fn builtin_as_data(
    l: &mut Loader,
    index: usize,
    file: &str,
    importer: &str,
) -> Result<u32, LoadError> {
    let path = join(SYSTEM_DIR, file);
    let mapped = l
        .process
        .modules
        .iter_mut()
        .rev()
        .find(|m| m.flags & DATAFILE != 0 && m.path.eq_ignore_ascii_case(&path));
    if let Some(m) = mapped {
        m.refs += 1;
        if !l.mapped.contains(&m.base) {
            l.raised.push(m.base);
        }
        return Ok(m.base);
    }
    let bytes = match read_file(l.bus, &path) {
        Some(bytes) => bytes,
        None => stubs::file(index, super::version::shown(&l.bus.win32)).into(),
    };
    let image = pe::Image::load(&bytes).map_err(|e| LoadError {
        code: ERROR_BAD_FORMAT,
        message: format!("{} can't be loaded: {}.", file, e),
    })?;
    map_as_data(l, &image, false, file.to_string(), path, importer)
}

/// Load the built-in DLL `index` for `l`: with the program it stays, and
/// for LoadLibrary it holds a reference more, as a DLL file does. Its base.
/// One that isn't in the process yet first gets the DLLs its Windows 98
/// SE counterpart imports (`system_imports`), as Windows loads a DLL's
/// imports with it: QUARTZ.DLL brings MSVCRT.DLL, whose entry point sets
/// the unhandled exception filter. It holds a reference on each, which
/// FreeLibrary gives back. Loaded as data (LOAD_LIBRARY_AS_DATAFILE)
/// while it is in the process, it only gets a reference more.
fn load_builtin(l: &mut Loader, index: usize, flags: u32) -> Option<u32> {
    let dll_base = stubs::DLLS[index].base;
    let there = l.process.modules.iter().any(|m| m.base == dll_base);
    let deps = if there {
        Vec::new()
    } else {
        load_system_imports(l, index)
    };
    if l.static_load {
        return map_builtin(l.bus, l.memory, l.process, index);
    }
    let base = attach_builtin(l.bus, l.memory, l.process, index)?;
    let module = l.process.modules.iter_mut().find(|m| m.base == base)?;
    if module.flags & STATIC == 0 {
        module.refs += 1;
        if there {
            l.raised.push(base);
        } else {
            module.deps = deps;
        }
    }
    // MSVCRT.DLL's filter: a load after one that didn't take the filter
    // does take it. A data load runs no entry point; one of MSVCRT.DLL
    // while it isn't in the process doesn't come here
    // (`builtin_as_data`).
    let data = flags & LOAD_LIBRARY_AS_DATAFILE != 0;
    let crt = Some(index) == stubs::find_dll("MSVCRT.DLL");
    if crt && there && !data && !l.forwarding {
        super::msvcrt::take_filter(l.bus, l.memory, l.process);
    }
    Some(base)
}

/// Load the DLLs that Windows 98's own copy of the built-in DLL `index`
/// imports, for `l`, as its import table names them: the built-in DLLs
/// and the system directory's forwarder files (CRTDLL.DLL) among them.
/// One that isn't built in is looked for as any import is, along the
/// search path and in the `windows_dll_folder` folder, and loaded if it is
/// there. One found nowhere (NETBIOS.DLL, WS2HELP.DLL), or that fails
/// to load, is left out (`load_or_undo`), where Windows would have it.
/// Under Windows 95 and the first edition of Windows 98, whose DLLs'
/// imports haven't been read yet (#4102), only the dependencies of
/// MFC42. The fallback models the same redistributable on all three
/// versions and shares MSVCRT's heap. Returns the bases it loaded.
fn load_system_imports(l: &mut Loader, index: usize) -> Vec<u32> {
    let dll = stubs::DLLS[index];
    if dll.name != "MFC42.DLL"
        && !super::system_imports::applies(super::version::shown(&l.bus.win32))
    {
        return Vec::new();
    }
    l.importing.push(index);
    let mut deps = Vec::new();
    for &name in super::system_imports::of(dll.name) {
        let busy = stubs::find_dll(name).is_some_and(|i| l.importing.contains(&i));
        if busy {
            continue;
        }
        if let Some(base) = load_or_undo(l, name, dll.name) {
            deps.push(base);
        }
    }
    if dll.name == super::iphlpapi::DLL.name {
        // The extra built-ins that the probe found at run time.
        // Only load built-ins directly here. Their own imports use
        // normal lookup, so WININET can load a supplied SHLWAPI.
        for name in ["WININET.DLL", "WSOCK32.DLL"] {
            if let Some(i) = builtin_for(l.bus, name)
                && !l.importing.contains(&i)
                && let Some(base) = load_builtin(l, i, 0)
            {
                deps.push(base);
            }
        }
    }
    l.importing.pop();
    deps
}

/// `load_module` of the DLL `name` that the built-in DLL `importer`
/// imports, which a failure leaves out. A load can fail after it has
/// added modules, raised counts and given TLS slots, for a DLL file
/// whose own imports fail, so all of that is undone then, as a failed
/// LoadLibrary's modules go (`roll_back`): nothing is left in the
/// process half loaded, with its imports unbound and no entry point
/// run. Its base, or None.
fn load_or_undo(l: &mut Loader, name: &str, importer: &str) -> Option<u32> {
    let before: Vec<(u32, u32)> = l.process.modules.iter().map(|m| (m.base, m.refs)).collect();
    let (mapped, raised) = (l.mapped.len(), l.raised.len());
    let (tls_used, dll_tls) = (l.process.tls_used, l.process.dll_tls.len());
    let filter = super::msvcrt::save_filter(l.bus, l.memory, l.process);
    let error = match load_module(l, name, 0, importer) {
        Ok(base) => return Some(base),
        Err(error) => error,
    };
    let bases: Vec<u32> = before.iter().map(|&(base, _)| base).collect();
    roll_back(l.bus, l.memory, l.process, &bases, &[]);
    super::msvcrt::restore_filter(l.bus, l.memory, l.process, &filter);
    for m in l.process.modules.iter_mut() {
        if let Some(&(_, refs)) = before.iter().find(|&&(base, _)| base == m.base) {
            m.refs = refs;
        }
    }
    l.mapped.truncate(mapped);
    l.raised.truncate(raised);
    l.process.tls_used = tls_used;
    l.process.dll_tls.truncate(dll_tls);
    l.bus.log_string(&format!(
        "[W32] {} is loaded without {}: {}",
        importer, name, error.message
    ));
    None
}

/// The static TLS of the DLL `image`, which `load_module` mapped: with the
/// program, a slot of the process's, whose number goes to its index
/// variable, and the main thread's copy of its template there; threads
/// that start later get theirs (`tls_blocks`). Windows 95 can't give one
/// to a DLL LoadLibrary loads, and fails the load.
fn dll_tls(l: &mut Loader, image: &pe::Image, file: &str) -> Result<(), LoadError> {
    let damaged = |e: pe::Error| LoadError {
        code: ERROR_BAD_FORMAT,
        message: format!("{}'s TLS directory is damaged: {}.", file, e),
    };
    let Some(tls) = image.tls().map_err(damaged)? else {
        return Ok(());
    };
    if !l.static_load {
        return Err(LoadError {
            code: ERROR_DLL_INIT_FAILED,
            message: format!("{} has static TLS, which LoadLibrary can't give it.", file),
        });
    }
    let template = image.tls_template(&tls).map_err(damaged)?;
    let used = l.process.tls_used;
    let Some(slot) = (0..TLS_SLOTS).find(|&i| used & 1 << i == 0) else {
        return Err(LoadError {
            code: ERROR_DLL_INIT_FAILED,
            message: format!("{} needs a TLS slot, and there are none left.", file),
        });
    };
    let (bus, memory) = (&mut *l.bus, &mut *l.memory);
    memory
        .write_32(bus, tls.index_address, slot)
        .ok_or_else(|| LoadError {
            code: ERROR_BAD_FORMAT,
            message: format!("{}'s TLS index is outside it.", file),
        })?;
    let tib = l.process.tib;
    tls_block(bus, memory, tib, slot, &template).ok_or_else(|| out_of_memory(file))?;
    l.process.tls_used |= 1 << slot;
    l.process.dll_tls.push((slot, template));
    Ok(())
}

/// A copy of the TLS template `template` for the thread whose TIB is at
/// `tib`, in its slot `slot`.
fn tls_block(
    bus: &mut Bus,
    memory: &mut Memory,
    tib: u32,
    slot: u32,
    template: &[u8],
) -> Option<()> {
    let len = (template.len() as u32).max(1).next_multiple_of(PAGE);
    let block = memory.reserve(None, len, PRIVATE, SHARED)?;
    memory.commit(bus, block, len, USER | WRITABLE)?;
    memory.write(bus, block, template)?;
    memory.write_32(bus, tib + TLS_ARRAY + 4 * slot, block)
}

/// The copies of the static TLS of the process's DLLs for a new thread,
/// whose TIB is at `tib`.
pub(super) fn tls_blocks(bus: &mut Bus, process: &mut Process, tib: u32) -> Option<()> {
    for (slot, template) in process.dll_tls.clone() {
        tls_block(bus, &mut process.memory, tib, slot, &template)?;
    }
    Some(())
}

/// Load the DLLs `imports` names for the module at `base` (`importer`),
/// and write the addresses of the functions it imports to its import
/// address table. The functions of the built-in DLLs that they don't have
/// yet get stubs that say so, as do those of the system directory's
/// forwarder files (`forwarders`); a DLL file without a function fails
/// the load, as does a built-in DLL's function of Windows 98 under 95.
/// The pages of the table and of the import descriptors (at
/// `descriptors`) are left writable (`open_import_pages`). The modules
/// it took a reference on.
fn bind_imports(
    l: &mut Loader,
    base: u32,
    imports: &[pe::ImportedDll],
    descriptors: Option<u32>,
    importer: &str,
) -> Result<Vec<u32>, LoadError> {
    let mut deps = Vec::new();
    let guest = l
        .process
        .modules
        .iter()
        .any(|m| m.base == base && m.flags & GUEST != 0);
    for (index, dll) in imports.iter().enumerate() {
        let dep = load_module(l, &dll.name, 0, importer)?;
        deps.push(dep);
        if let Some(descriptors) = descriptors {
            let at = base.wrapping_add(descriptors + pe::IMPORT_DESCRIPTOR_SIZE * index as u32);
            mark_bound(l, at, dep);
        }
        // A built-in DLL, or a forwarder file of the system directory,
        // whose functions the built-in DLL behind it lacks are as missing
        // as the built-in DLL's own.
        let builtin = l
            .process
            .modules
            .iter()
            .find(|m| m.base == dep)
            .filter(|m| m.flags & BUILTIN != 0 || forwarders::is_shown(l.bus, &m.path))
            .map(|m| m.name.clone());
        // The import library that says how many bytes of arguments the
        // stdcall functions guest code imports take.
        let mut library: Option<Vec<u8>> = None;
        for (slot, import) in &dll.functions {
            let wanted = match import {
                pe::Import::Name { name, .. } => Wanted::Name(name.clone()),
                pe::Import::Ordinal(ordinal) => Wanted::Ordinal(*ordinal),
            };
            let found = match resolve_export(l, dep, &wanted, importer, &mut deps, 0)? {
                Some(address) => Some(address),
                // A function an older image of a built-in DLL lacks, which
                // the load that mended it gave a stub (stub_tables.rs).
                None => super::stub_tables::lacking_export(l.bus, l.process, dep, &wanted),
            };
            // A function the built-in DLL has only under Windows 98 is
            // missing under 95 as on Windows 95, and the program doesn't
            // load.
            let withheld = match (&wanted, &builtin) {
                (Wanted::Name(name), Some(dll)) => {
                    !super::version::exports(l.bus.win32.os, dll, name)
                }
                _ => false,
            };
            let address = match (found, &builtin) {
                (Some(address), _) => address,
                (None, Some(builtin)) if !withheld => {
                    let what = wanted.to_string();
                    let arg_bytes = match &wanted {
                        Wanted::Name(name) if guest => {
                            let library = library
                                .get_or_insert_with(|| import_library(l.bus, &dll.name));
                            stdcall_arg_bytes(library, name).unwrap_or(0)
                        }
                        _ => 0,
                    };
                    missing_stub(l.bus, l.memory, l.process, importer, builtin, &what, arg_bytes)?
                }
                (None, _) => {
                    // Windows 95 says no more, but the setting that has
                    // the function is worth naming.
                    let hint = if withheld {
                        " It is a Windows 98 function: windows_version=98 has it."
                    } else {
                        ""
                    };
                    return Err(LoadError {
                        code: ERROR_PROC_NOT_FOUND,
                        message: format!(
                            "{} is linked to missing export {}:{}.{}",
                            importer,
                            module_file_name(&dll.name),
                            wanted,
                            hint
                        ),
                    });
                }
            };
            l.memory
                .write_32(l.bus, base.wrapping_add(*slot), address)
                .ok_or_else(|| LoadError {
                    code: ERROR_BAD_FORMAT,
                    message: format!("{}'s import table is damaged.", importer),
                })?;
        }
    }
    open_import_pages(l, base, imports, descriptors);
    Ok(deps)
}

/// Mark the import descriptor at `at` as bound to the DLL at `dll`, as
/// Windows 98's loader does when it binds the descriptor's address table:
/// its TimeDateStamp gets the DLL's time stamp, and its ForwarderChain the
/// DLL's base (fixtures/probe-suspended-process-win98). Carmageddon II's
/// SafeDisc 1 loader reads a descriptor whose TimeDateStamp is 0 as
/// unbound, and takes the address table's entries for names (#3636).
fn mark_bound(l: &mut Loader, at: u32, dll: u32) {
    let header = peek_32(l.bus, l.memory, dll.wrapping_add(0x3C));
    let stamp = header
        .and_then(|pe| peek_32(l.bus, l.memory, dll.wrapping_add(pe).wrapping_add(8)))
        .unwrap_or(0);
    // A damaged table fails the binding of its entries, which says so.
    let _ = l.memory.write_32(l.bus, at.wrapping_add(4), stamp);
    let _ = l.memory.write_32(l.bus, at.wrapping_add(8), dll);
}

/// Leave writable the pages of the module at `base` that hold its import
/// address table (each slot of `imports`) or its import descriptors (at
/// `descriptors`, one for each DLL and the empty one after them), when
/// they are in a read-only section, as Windows 98's loader leaves them
/// once it has bound the imports. MSVC's linker puts both in `.rdata`, with
/// the IAT at its start, so a program can write to a constant on the
/// IAT's page and go on there. Windows 98 SE's VirtualQuery gives those
/// pages PAGE_READWRITE and the section's other pages, the lookup tables'
/// and names' among them, PAGE_READONLY, and a write there faults.
fn open_import_pages(
    l: &mut Loader,
    base: u32,
    imports: &[pe::ImportedDll],
    descriptors: Option<u32>,
) {
    let slots = imports
        .iter()
        .flat_map(|dll| dll.functions.iter().map(|(slot, _)| (*slot, 4)));
    let table = (imports.len() as u32 + 1).saturating_mul(pe::IMPORT_DESCRIPTOR_SIZE);
    let ranges = slots.chain(descriptors.map(|rva| (rva, table)));
    for (rva, len) in ranges {
        let first = base.wrapping_add(rva) & !(PAGE - 1);
        let last = base.wrapping_add(rva).wrapping_add(len - 1) & !(PAGE - 1);
        let mut page = first;
        loop {
            if !l.memory.writable(l.bus, page, 1) {
                l.memory.set_protection(l.bus, page, PAGE_READWRITE);
            }
            if page == last {
                break;
            }
            page = page.wrapping_add(PAGE);
        }
    }
}

/// The built-in DLL the module `file` (as `module_file_name` gives it)
/// names. With the `windows_dll_folder` setting, UCRT's ucrtbase.dll and
/// api-ms-win-crt-*.dll are MSVCRT.DLL and KERNELBASE.DLL is KERNEL32.DLL,
/// which Wine's DLLs import; a DLL the setting replaces, which the folder
/// has, isn't. Nor is GLU32.DLL when the folder has one and the setting
/// replaces OPENGL32.DLL: the built-in GLU32 draws through the built-in
/// OPENGL32's contexts, which a program on another OpenGL32 doesn't have.
/// GLIDE2X.DLL and GLIDE3X.DLL are there with a 3dfx card alone, as 3dfx's
/// driver brings them, and the DLLs `from_windows_98` names from Windows
/// 98 on. The system directory shows the same DLLs as files
/// (dll_files.rs).
pub(crate) fn builtin_for(bus: &Bus, file: &str) -> Option<usize> {
    let index = stubs::find_dll(file);
    let win32 = &bus.win32;
    let found = if win32.guest_dlls.is_none() {
        index
    } else {
        let stem = file.strip_suffix(".DLL").unwrap_or(file).to_ascii_lowercase();
        let replaced = |stem: &str| win32.guest_replace.iter().any(|s| s == stem);
        let on_guest_gl =
            stem == "glu32" && replaced("opengl32") && guest_file(bus, "OPENGL32.DLL").is_some();
        // The fallback shares the built-in CRT heap. Do not mix it
        // with a separately configured allocator.
        if stem == "mfc42" && replaced("msvcrt") && guest_file(bus, "MSVCRT.DLL").is_some() {
            return None;
        }
        let fallback = supplied_wins(file) || stem == "mfc42";
        if (fallback || replaced(&stem) || on_guest_gl) && guest_file(bus, file).is_some() {
            return None;
        }
        match stem.as_str() {
            "ucrtbase" => stubs::find_dll("MSVCRT.DLL"),
            _ if stem.starts_with("api-ms-win-crt-") => stubs::find_dll("MSVCRT.DLL"),
            "kernelbase" => stubs::find_dll("KERNEL32.DLL"),
            _ => index,
        }
    };
    let version = super::version::shown(win32);
    found
        .filter(|&i| !super::glide::is_glide(stubs::DLLS[i].name) || bus.voodoo.is_some())
        .filter(|&i| !from_windows_98(stubs::DLLS[i].name) || version.is_98())
}

/// Whether a copy of the built-in DLL `file` on the drives or in the
/// `windows_dll_folder` folder is loaded in its place, since the built-in
/// one has only a few of the functions: IPHLPAPI.DLL, and URLMON.DLL,
/// which setups of Internet Explorer and DirectX Media bring.
pub(super) fn supplied_wins(file: &str) -> bool {
    [
        super::iphlpapi::DLL.name,
        super::urlmon::DLL.name,
        super::ctl3d32::DLL.name,
    ]
    .contains(&file)
}

/// Whether the built-in DLL `file` came with Windows 98, so that Windows 95
/// doesn't have it: MSIMG32.DLL; SHLWAPI.DLL and WININET.DLL, which a
/// Windows 95 machine has only once Internet Explorer is installed (4 or
/// later for SHLWAPI, 3 or later for WININET); SHFOLDER.DLL, which it has
/// only with Internet Explorer 5 or a program's setup that brings it;
/// MSXML.DLL, Internet Explorer's XML parser, which Windows 98 has from its
/// Internet Explorer 4.01 and Windows 98 SE from its Internet Explorer 5,
/// and a Windows 95 machine only with one of them; and RICHED20.DLL, Rich
/// Edit 2.0, which Windows 95 doesn't ship beside its Rich Edit 1.0
/// (RICHED32.DLL), so a Windows 95 machine has it only from another
/// product's setup. SETUPAPI.DLL and WINTRUST.DLL are Windows 98 SE's
/// under both Windows 98 settings; the first edition's weren't probed
/// (#4580). The registry of the built-in Windows 95 says that Internet
/// Explorer 4 is installed all the same (`registry::INTERNET_EXPLORER_95`),
/// as Windows 95 OSR2.5's does, while its DLLs stay under Windows 98.
/// MSVCIRT.DLL, a file of forwarders (forwarders.rs), is in Windows 98
/// SE's system directory; that Windows 95 lacks it wasn't probed
/// (#4854). So is STREAMCI.DLL, Windows 98's streaming class installer
/// (streamci.rs); whether Windows 95 has it wasn't probed either.
/// URLMON.DLL comes with Internet Explorer, as WININET.DLL does, and
/// whether Windows 95 has CTL3D32.DLL wasn't probed.
fn from_windows_98(file: &str) -> bool {
    [
        super::msimg32::DLL.name,
        super::shlwapi::DLL.name,
        super::riched32::DLL20.name,
        super::wininet::DLL.name,
        super::shfolder::DLL.name,
        super::msxml::DLL.name,
        super::shdocvw::DLL.name,
        super::setupapi::DLL.name,
        super::wintrust::DLL.name,
        super::iphlpapi::DLL.name,
        "MSVCIRT.DLL",
        super::streamci::DLL.name,
        super::urlmon::DLL.name,
        super::ctl3d32::DLL.name,
    ]
    .contains(&file)
}

/// The DLL `file` in the host folder the `windows_dll_folder` setting
/// names, whatever the case of its name there.
pub(super) fn guest_file(bus: &Bus, file: &str) -> Option<std::path::PathBuf> {
    let folder = bus.win32.guest_dlls.as_ref()?;
    std::fs::read_dir(folder)
        .ok()?
        .flatten()
        .find(|entry| entry.file_name().to_string_lossy().eq_ignore_ascii_case(file))
        .map(|entry| entry.path())
        .filter(|path| path.is_file())
}

/// The import library of the DLL `dll` in the `windows_dll_folder` folder
/// ("lib<name>.a", as Wine's i386-windows folder has one for each of its
/// DLLs), or nothing.
fn import_library(bus: &Bus, dll: &str) -> Vec<u8> {
    let file = module_file_name(dll);
    let stem = file.strip_suffix(".DLL").unwrap_or(&file);
    guest_file(bus, &format!("LIB{}.A", stem))
        .and_then(|path| std::fs::read(path).ok())
        .unwrap_or_default()
}

/// The bytes of arguments the stdcall function `name` takes, by its
/// decorated name "_name@bytes" in the import library `library`. None
/// for a cdecl function, whose name has no decoration.
fn stdcall_arg_bytes(library: &[u8], name: &str) -> Option<u16> {
    let wanted = format!("_{}@", name);
    let wanted = wanted.as_bytes();
    let mut from = 0;
    while let Some(at) = library[from..]
        .windows(wanted.len())
        .position(|w| w == wanted)
        .map(|i| from + i)
    {
        from = at + 1;
        // The whole name, alone or after "__imp_".
        let alone = at == 0 || library[at - 1] == 0 || library[..at].ends_with(b"__imp_");
        let digits: Vec<u8> = library[at + wanted.len()..]
            .iter()
            .copied()
            .take_while(u8::is_ascii_digit)
            .collect();
        let end = at + wanted.len() + digits.len();
        if alone && !digits.is_empty() && library.get(end) == Some(&0) {
            return std::str::from_utf8(&digits).ok()?.parse().ok();
        }
    }
    None
}

/// The address of the export `wanted` of the module at `base`, following
/// forwarders to other DLLs, which are loaded for it (and kept in
/// `deps`). None if there is no such export.
fn resolve_export(
    l: &mut Loader,
    base: u32,
    wanted: &Wanted,
    importer: &str,
    deps: &mut Vec<u32>,
    depth: u32,
) -> Result<Option<u32>, LoadError> {
    match export_target(l.bus, l.memory, base, wanted) {
        None => Ok(None),
        Some(Target::Address(address)) => Ok(Some(address)),
        Some(Target::Forward(forward)) => {
            let Some((dll, function)) = forward.rsplit_once('.').filter(|_| depth < 8) else {
                return Ok(None);
            };
            let crt_there = crt_there(l.process);
            let forwarding = std::mem::replace(&mut l.forwarding, true);
            let dep = load_module(l, dll, 0, importer);
            l.forwarding = forwarding;
            let dep = dep?;
            deps.push(dep);
            if !l.static_load {
                crt_for_forwarder(l.bus, l.memory, l.process, base, dep, crt_there);
            }
            resolve_export(l, dep, &forwarded(function), importer, deps, depth + 1)
        }
    }
}

/// The function a forwarder's "Function" or "#ordinal" names.
fn forwarded(function: &str) -> Wanted {
    match function.strip_prefix('#').and_then(|n| n.parse().ok()) {
        Some(ordinal) => Wanted::Ordinal(ordinal),
        None => Wanted::Name(function.to_string()),
    }
}

/// The address of the export `wanted` of the module at `base`, for
/// GetProcAddress: forwarders are followed to DLLs the process has
/// already, and to built-in ones, which are mapped for it with their
/// imports (`map_builtin_with_imports`).
pub(super) fn find_export(
    bus: &mut Bus,
    process: &mut Process,
    base: u32,
    wanted: &Wanted,
) -> Option<u32> {
    let (mut base, mut wanted) = (base, wanted.clone());
    for _ in 0..8 {
        let Some(target) = export_target(bus, &process.memory, base, &wanted) else {
            return super::stub_tables::lacking_export(bus, process, base, &wanted);
        };
        match target {
            Target::Address(address) => return Some(address),
            Target::Forward(forward) => {
                let (dll, function) = forward.rsplit_once('.')?;
                let forwarder = base;
                let crt_there = crt_there(process);
                let mut memory = std::mem::take(&mut process.memory);
                base = match process.module(dll) {
                    Some(base) => base,
                    None => {
                        let index = stubs::find_dll(&module_file_name(dll));
                        let mapped = index
                            .and_then(|i| map_builtin_with_imports(bus, &mut memory, process, i));
                        let Some(base) = mapped else {
                            process.memory = memory;
                            return None;
                        };
                        base
                    }
                };
                crt_for_forwarder(bus, &memory, process, forwarder, base, crt_there);
                process.memory = memory;
                wanted = forwarded(function);
            }
        }
    }
    None
}

/// Map the built-in DLL named `name` in the running process if it isn't
/// there: COM makes objects of DLLs that programs don't import, and the
/// objects' methods are in the DLL's image. One that isn't there yet
/// first gets the built-in DLLs its Windows 98 counterpart imports
/// (`map_system_imports`), as COM's LoadLibrary of it loads them:
/// CoCreateInstance of DirectShow's filter graph brings MSVCRT.DLL with
/// QUARTZ.DLL. Its base, or None.
pub(super) fn map_builtin_named(cpu: &mut crate::cpu::Cpu, name: &str) -> Option<u32> {
    let index = stubs::find_dll(name)?;
    super::with_process(cpu, |process, bus| {
        let mut memory = std::mem::take(&mut process.memory);
        let mapped = map_builtin_with_imports(bus, &mut memory, process, index);
        process.memory = memory;
        mapped
    })
}

/// `map_builtin` of the built-in DLL `index` for the system's own needs
/// (COM's objects, GetProcAddress's forwarders), after the built-in DLLs
/// its Windows 98 counterpart imports (`map_system_imports`), as the
/// LoadLibrary that Windows makes for them loads those. Its base.
fn map_builtin_with_imports(
    bus: &mut Bus,
    memory: &mut Memory,
    process: &mut Process,
    index: usize,
) -> Option<u32> {
    map_system_imports(bus, memory, process, index, &mut Vec::new());
    map_builtin(bus, memory, process, index)
}

/// Map, to stay as `map_builtin` maps a DLL, the built-in DLLs that
/// Windows 98's own copy of the built-in DLL `index` imports, each after
/// those it imports, when `index` isn't in the process yet: what
/// `load_system_imports` loads for LoadLibrary, for a DLL that the
/// system maps itself. The DLL files among them (CRTDLL.DLL) are left
/// out, since their entry points would have to run before the call that
/// maps the DLL returns, and so is a built-in DLL that can't be mapped.
/// `importing` has the DLLs whose imports are being mapped, as
/// `Loader::importing` does. Under Windows 95 and the first edition of
/// Windows 98, none (#4102).
fn map_system_imports(
    bus: &mut Bus,
    memory: &mut Memory,
    process: &mut Process,
    index: usize,
    importing: &mut Vec<usize>,
) {
    let dll = stubs::DLLS[index];
    let there = process.modules.iter().any(|m| m.base == dll.base);
    if there || !super::system_imports::applies(super::version::shown(&bus.win32)) {
        return;
    }
    importing.push(index);
    for &name in super::system_imports::of(dll.name) {
        let Some(dep) = builtin_for(bus, name).filter(|i| !importing.contains(i)) else {
            continue;
        };
        let dep_there = process.modules.iter().any(|m| m.base == stubs::DLLS[dep].base);
        map_system_imports(bus, memory, process, dep, importing);
        map_builtin(bus, memory, process, dep);
        if dep_there && Some(dep) == stubs::find_dll("MSVCRT.DLL") {
            super::msvcrt::take_filter(bus, memory, process);
        }
    }
    importing.pop();
}

/// Whether MSVCRT.DLL is in `process`.
fn crt_there(process: &Process) -> bool {
    let crt = stubs::find_dll("MSVCRT.DLL").map(|i| stubs::DLLS[i].base);
    process.modules.iter().any(|m| Some(m.base) == crt)
}

/// A forwarder file's export at `forwarder` led to the module at `dep`,
/// MSVCRT.DLL's built-in runtime among them, which was in `process`
/// before if `crt_there`. CRTDLL.DLL is a runtime of its own on Windows
/// 98 SE, which never touches the filter, so MSVCRT.DLL loaded for it
/// leaves the filter (`msvcrt::leave_filter`). MSVCRT20.DLL and
/// MSVCRT40.DLL are runtimes of their own there too, which take the
/// filter when they load (fixtures/probe-msvcrt-filter, `crtuef3.c`), so
/// MSVCRT.DLL loaded for their forwarders takes it
/// (`msvcrt::take_filter`). Loading one of those forwarder files alone
/// changes no filter, unlike on Windows 98 SE (#4641).
fn crt_for_forwarder(
    bus: &mut Bus,
    memory: &Memory,
    process: &mut Process,
    forwarder: u32,
    dep: u32,
    crt_there: bool,
) {
    let crt = stubs::find_dll("MSVCRT.DLL").map(|i| stubs::DLLS[i].base);
    if Some(dep) != crt {
        return;
    }
    let crtdll = process.modules.iter().any(|m| {
        m.base == forwarder
            && m.name.eq_ignore_ascii_case("CRTDLL.DLL")
            && forwarders::is_shown(bus, &m.path)
    });
    if crtdll && !crt_there {
        super::msvcrt::leave_filter(bus, memory, process);
    } else if !crtdll {
        super::msvcrt::take_filter(bus, memory, process);
    }
}

/// `len` bytes at `lin` in `memory`, read through its page tables
/// without a page fault: None where a page isn't there.
pub(crate) fn peek(bus: &Bus, memory: &Memory, lin: u32, len: usize) -> Option<Vec<u8>> {
    let mut bytes = vec![0; len];
    memory.read(bus, lin, &mut bytes)?;
    Some(bytes)
}

pub(super) fn peek_32(bus: &Bus, memory: &Memory, lin: u32) -> Option<u32> {
    let bytes = peek(bus, memory, lin, 4)?;
    Some(u32::from_le_bytes(bytes.try_into().ok()?))
}

/// The NUL-terminated string at `lin`, at most `max` bytes of it.
pub(crate) fn peek_string(bus: &Bus, memory: &Memory, lin: u32, max: usize) -> Option<Vec<u8>> {
    let mut bytes = Vec::new();
    while bytes.len() < max {
        let mut b = [0];
        memory.read(bus, lin.wrapping_add(bytes.len() as u32), &mut b)?;
        match b[0] {
            0 => break,
            b => bytes.push(b),
        }
    }
    Some(bytes)
}

/// The address a data directory of the image at `base` gives, and its
/// size: 0 for one it doesn't have.
pub(super) fn directory(bus: &Bus, memory: &Memory, base: u32, index: u32) -> Option<(u32, u32)> {
    let pe = base.wrapping_add(peek_32(bus, memory, base + 0x3C)?);
    let count = peek_32(bus, memory, pe + 0x74)?;
    if index >= count {
        return Some((0, 0));
    }
    let rva = peek_32(bus, memory, pe + 0x78 + 8 * index)?;
    let size = peek_32(bus, memory, pe + 0x7C + 8 * index)?;
    Some((rva, size))
}

/// Where the export `wanted` of the module at `base` leads, read from its
/// export directory in memory as Windows reads it.
fn export_target(bus: &Bus, memory: &Memory, base: u32, wanted: &Wanted) -> Option<Target> {
    let (dir, dir_size) = directory(bus, memory, base, 0)?;
    if dir == 0 {
        return None;
    }
    let field = |offset: u32| peek_32(bus, memory, base.wrapping_add(dir).wrapping_add(offset));
    let ordinal_base = field(16)?;
    let functions = field(20)?;
    let names = field(24)?;
    let function_table = base.wrapping_add(field(28)?);
    let name_table = base.wrapping_add(field(32)?);
    let ordinal_table = base.wrapping_add(field(36)?);
    let index = match wanted {
        Wanted::Ordinal(ordinal) => (*ordinal as u32).checked_sub(ordinal_base)?,
        Wanted::Name(name) => {
            let name = crate::dosstr::to_bytes(name);
            (0..names).find_map(|i| {
                let at = base.wrapping_add(peek_32(bus, memory, name_table + 4 * i)?);
                if peek_string(bus, memory, at, 256)? != name {
                    return None;
                }
                let index = peek(bus, memory, ordinal_table + 2 * i, 2)?;
                Some(u16::from_le_bytes([index[0], index[1]]) as u32)
            })?
        }
    };
    if index >= functions {
        return None;
    }
    let rva = peek_32(bus, memory, function_table + 4 * index)?;
    if rva == 0 {
        return None;
    }
    if (dir..dir.wrapping_add(dir_size)).contains(&rva) {
        let text = peek_string(bus, memory, base.wrapping_add(rva), 256)?;
        return Some(Target::Forward(crate::dosstr::from_bytes(&text)));
    }
    Some(Target::Address(base.wrapping_add(rva)))
}

/// The names the module at `base` exports and the addresses they point
/// at, forwarded ones left out.
pub(super) fn exports(bus: &Bus, memory: &Memory, base: u32) -> Vec<(Vec<u8>, u32)> {
    let Some((dir, dir_size)) = directory(bus, memory, base, 0).filter(|d| d.0 != 0) else {
        return Vec::new();
    };
    let field = |offset: u32| peek_32(bus, memory, base.wrapping_add(dir).wrapping_add(offset));
    let (Some(functions), Some(names), Some(function_table), Some(name_table), Some(ordinals)) =
        (field(20), field(24), field(28), field(32), field(36))
    else {
        return Vec::new();
    };
    let (function_table, name_table, ordinals) = (
        base.wrapping_add(function_table),
        base.wrapping_add(name_table),
        base.wrapping_add(ordinals),
    );
    (0..names)
        .filter_map(|i| {
            let name = peek_string(
                bus,
                memory,
                base.wrapping_add(peek_32(bus, memory, name_table + 4 * i)?),
                256,
            )?;
            let index = peek(bus, memory, ordinals + 2 * i, 2)?;
            let index = u16::from_le_bytes([index[0], index[1]]) as u32;
            if index >= functions {
                return None;
            }
            let rva = peek_32(bus, memory, function_table + 4 * index)?;
            // An address in the export directory is a forwarder's name.
            let forwarded = (dir..dir.wrapping_add(dir_size)).contains(&rva);
            (rva != 0 && !forwarded).then(|| (name, base.wrapping_add(rva)))
        })
        .collect()
}

/// Take a reference on the module at `base` away (FreeLibrary): the
/// modules whose last reference went, it first and then those it imported
/// from, are added to `freed`. The modules that stay while the program
/// runs (`STATIC`) lose nothing. A module in `freed` already, which a
/// load took again while it was going and a free let go of once more,
/// is there once, and the modules it imported from lost its references
/// the first time.
pub(super) fn release(process: &mut Process, base: u32, freed: &mut Vec<u32>) {
    let Some(module) = process.modules.iter_mut().find(|m| m.base == base) else {
        return;
    };
    if module.flags & STATIC != 0 || module.refs == 0 {
        return;
    }
    module.refs -= 1;
    if module.refs > 0 || freed.contains(&base) {
        return;
    }
    let deps = module.deps.clone();
    let ip_helper = module.flags & BUILTIN != 0 && module.name == super::iphlpapi::DLL.name;
    freed.push(base);
    for dep in deps {
        // On the last FreeLibrary of IPHLPAPI, the network modules
        // stay and the CRT still owns the filter. Keep one process
        // lifetime hold, even over reloads. This also keeps their
        // imports loaded. Only built-ins get the hold directly.
        // See tests/win32/data/getadaptersinfo/load.txt.
        if ip_helper
            && let Some(m) = process.modules.iter_mut().find(|m| m.base == dep)
            && m.flags & BUILTIN != 0
            && matches!(
                m.name.as_str(),
                "WS2_32.DLL" | "WININET.DLL" | "WSOCK32.DLL" | "MSVCRT.DLL"
            )
        {
            m.flags |= STATIC;
        }
        release(process, dep, freed);
    }
}

/// End what the built-in DLL at `base` has in the process, and write its
/// image again, so that nothing in it points at what `term` gave back.
fn term_builtin(bus: &mut Bus, memory: &mut Memory, process: &mut Process, base: u32) {
    let Some(index) = stubs::DLLS.iter().position(|d| d.base == base) else {
        return;
    };
    let Some(term) = stubs::DLLS[index].term else {
        return;
    };
    std::mem::swap(memory, &mut process.memory);
    term(bus, process);
    std::mem::swap(memory, &mut process.memory);
    let built = stubs::image(index, bus.win32.os);
    memory.write(bus, base, &built.data);
}

/// Take the module at `base` out of the process: its pages and address
/// space are given back. A built-in DLL's stay mapped, as a system DLL's
/// do in Windows 95's shared arena: its objects and the addresses of its
/// functions go on working, and `attach_builtin` finds it there. What its
/// `init` took goes.
pub(super) fn unmap(bus: &mut Bus, memory: &mut Memory, process: &mut Process, base: u32) {
    let Some(i) = process.modules.iter().position(|m| m.base == base) else {
        return;
    };
    let module = process.modules.remove(i);
    if module.flags & BUILTIN != 0 {
        term_builtin(bus, memory, process, base);
        return;
    }
    for page in (base..base + module.size.next_multiple_of(PAGE)).step_by(PAGE as usize) {
        memory.unmap(bus, page);
    }
    memory.unreserve(base);
}

/// Undo a LoadLibrary that failed: the modules it mapped (those not in
/// `before`) go, and the counts it raised go down again.
pub(super) fn roll_back(
    bus: &mut Bus,
    memory: &mut Memory,
    process: &mut Process,
    before: &[u32],
    raised: &[u32],
) {
    let new: Vec<u32> = process
        .modules
        .iter()
        .map(|m| m.base)
        .filter(|b| !before.contains(b))
        .collect();
    for base in new {
        unmap(bus, memory, process, base);
    }
    for &base in raised {
        if let Some(m) = process.modules.iter_mut().find(|m| m.base == base) {
            m.refs = m.refs.saturating_sub(1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{builtin_for, directory_of, pe, stubs};
    use crate::cpu::Cpu;

    #[test]
    fn stub_tables_reattach_d3drm_to_an_old_mapping_and_reuse_its_rx_page() {
        use super::super::memory::{Memory, Pool, SHARED, SYSTEM, USER};
        use super::super::memory::{PAGE_EXECUTE_READ, PAGE_READWRITE, protection};
        use super::super::version::WindowsVersion;

        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        let bus = &mut cpu.bus;
        bus.win32.pool = Pool::take(bus, 0x40_0000);
        bus.win32.os = WindowsVersion::Win98Se;
        let mut memory = Memory::new(bus).unwrap();
        let mut process = super::Process::default();
        let index = stubs::find_dll("D3DRM.DLL").unwrap();
        let base = stubs::DLLS[index].base;
        memory.reserve_image(Some(base), 0x4000, SHARED, SYSTEM).unwrap();
        memory.commit(bus, base, 0x4000, USER).unwrap();
        assert!(memory.set_protection(bus, base + 0x2000, PAGE_READWRITE));
        for offset in (0..0x4000).step_by(0x1000) {
            process.stub_pages.push(memory.translate(bus, base + offset).unwrap() >> 12);
        }
        for _ in 0..2 {
            let at = super::attach_builtin(bus, &mut memory, &mut process, index);
            assert_eq!(at, Some(base));
            assert_eq!(process.stub_pages.len(), 6);
            let protect = |offset| protection(memory.entry(bus, base + offset).unwrap());
            assert_eq!(protect(0x2000), Some(PAGE_READWRITE));
            assert_eq!(protect(0x4000), Some(PAGE_EXECUTE_READ));
            assert_eq!(protect(0x5000), Some(PAGE_EXECUTE_READ));
            assert_eq!(super::peek_32(bus, &memory, base + 0x2020), Some(0));
            let addr = stubs::vtable_address(index, 14);
            assert_eq!(super::peek_32(bus, &memory, addr), Some(base + 0x4000));
            process.modules.clear();
        }
    }

    /// The pages of KERNEL32's image that are zeros, most of the size it
    /// has as Windows' own has, take no physical memory from a process
    /// until its program reads them. They read as zeros, and no call is
    /// looked for in them.
    #[test]
    fn kernel32s_pages_of_zeros_take_no_memory_until_read() {
        use super::super::memory::{self, Memory, PAGE, PAGE_READONLY, PageIn, Pool, protection};
        use super::super::version::WindowsVersion;

        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        let bus = &mut cpu.bus;
        bus.win32.pool = Pool::take(bus, 0x40_0000);
        bus.win32.os = WindowsVersion::Win98Se;
        let mut memory = Memory::new(bus).unwrap();
        let mut process = super::Process::default();
        let before = bus.win32.pool.as_ref().unwrap().available();
        let base = super::attach_builtin(bus, &mut memory, &mut process, 0).unwrap();
        let taken = before - bus.win32.pool.as_ref().unwrap().available();

        let image = stubs::image(0, WindowsVersion::Win98Se).data;
        let pages: Vec<&[u8]> = image.chunks(PAGE as usize).collect();
        let zeros = |page: &&[u8]| page.iter().all(|&b| b == 0);
        let used = pages.iter().filter(|page| !zeros(page)).count();
        assert!(used < pages.len() / 4, "{used} pages used");
        // The image's pages that aren't zeros, and a page table.
        assert!(taken <= (used as u32 + 1) * PAGE, "{taken:X}h bytes taken");
        assert_eq!(process.stub_pages.len(), used);
        assert_eq!(process.modules[0].size, image.len() as u32);
        assert!(super::peek(bus, &memory, base, image.len()).unwrap() == image);

        let first = pages.iter().position(zeros).unwrap() as u32;
        let page = base + first * PAGE;
        let access =
            |bus: &crate::bus::Bus, memory: &Memory| protection(memory.entry(bus, page).unwrap());
        assert_eq!(access(bus, &memory), Some(PAGE_READONLY));
        assert_eq!(memory::page_in(bus, memory.cr3, page), PageIn::Done);
        assert_eq!(access(bus, &memory), Some(PAGE_READONLY));
        assert_eq!(super::peek_32(bus, &memory, page), Some(0));
    }

    /// The lines of fixtures/probe-dos-command-line on Windows 98 SE: a
    /// program started from DOS gets its short path, in quotes only when
    /// it is a GUI program, so that its C runtime finds the arguments.
    #[test]
    fn a_program_dos_starts_gets_its_short_path() {
        let root = crate::test_dir::path("win32-dos-command-line");
        let cyrillic = "\u{41f}\u{430}\u{43f}\u{43a}\u{430}";
        std::fs::create_dir_all(root.join("A B")).unwrap();
        std::fs::create_dir_all(root.join(cyrillic)).unwrap();
        for (name, subsystem) in [
            ("My Tool (1).exe", pe::SUBSYSTEM_GUI),
            ("A B/CHILD.EXE", pe::SUBSYSTEM_CONSOLE),
            ("\u{423}\u{441}\u{442}.exe", pe::SUBSYSTEM_GUI),
            ("Caf\u{e9}.exe", pe::SUBSYSTEM_CONSOLE),
        ] {
            let mut image = pe::Builder::exe(0x40_0000);
            image.subsystem(subsystem);
            std::fs::write(root.join(name), image.build()).unwrap();
        }
        std::fs::copy(root.join("My Tool (1).exe"), root.join(cyrillic).join("GUI.EXE")).unwrap();
        let mut cpu = Cpu::new(root);
        cpu.current_psp = 0x1000;
        for (typed, arguments, line) in [
            ("My Tool (1).exe", "/x", "\"C:\\MYTOOL~1.EXE\" /x"),
            ("MYTOOL~1.EXE", "/x", "\"C:\\MYTOOL~1.EXE\" /x"),
            ("My Tool (1).exe", "", "\"C:\\MYTOOL~1.EXE\" "),
            ("A B\\CHILD.EXE", "-a \"b c\"", "C:\\AB~1\\CHILD.EXE -a \"b c\""),
            ("A B\\CHILD.EXE", "", "C:\\AB~1\\CHILD.EXE "),
        ] {
            let path = cpu.program_path(typed);
            cpu.set_command_tail(0x1000, arguments);
            let given = super::dos_command_line(&mut cpu, &path, None);
            assert_eq!(given, line, "{typed}");
        }
        // Started with EXEC, by the names of the probe's DEXEC lines.
        for (name, arguments, line) in [
            ("C:\\MYTOOL~1.EXE", "   -a  b ", "\"C:\\MYTOOL~1.EXE\"   -a  b "),
            ("mytool~1.exe", "", "\"C:\\mytool~1.exe\" "),
            (".\\mytool~1.exe", " -a", "\"C:\\mytool~1.exe\" -a"),
            ("C:/A B/../mytool~1.exe", " -a", "\"C:\\mytool~1.exe\" -a"),
            ("C:\\AB~1\\CHILD.EXE", " -a", "C:\\AB~1\\CHILD.EXE -a"),
            ("AB~1\\child.exe", "", "AB~1\\child.exe "),
            ("Caf\u{e9}.exe", " -a", "\"Caf\u{e9}.exe\" -a"),
        ] {
            let path = cpu.program_path(name);
            cpu.set_command_tail(0x1000, arguments);
            let given = super::dos_command_line(&mut cpu, &path, Some(name));
            assert_eq!(given, line, "{name}");
        }
        for typed in ["MYTOOL~1.EXE", "my tool (1).exe"] {
            let path = cpu.program_path(typed);
            assert_eq!(super::dos_module_path(&mut cpu, path), "C:\\MY TOOL (1).EXE");
        }
        // A long name that the program couldn't open: the short one stays.
        let names = cpu.bus.disk.long_names("C:\\").unwrap();
        let (_, short) = names.iter().find(|(long, _)| long.starts_with('\u{423}')).unwrap();
        let path = cpu.program_path(short);
        assert_eq!(super::dos_module_path(&mut cpu, path.clone()), path);
        let path = cpu.program_path("AB~1\\CHILD.EXE");
        assert_eq!(super::dos_module_path(&mut cpu, path), "C:\\A B\\CHILD.EXE");
        // And so it does for a name that EXEC gets in such a folder.
        let (_, short) = names.iter().find(|(long, _)| long == cyrillic).unwrap();
        assert!(cpu.bus.disk.set_current_directory(&format!("C:\\{short}")));
        let path = cpu.program_path("gui.exe");
        cpu.set_command_tail(0x1000, " -a");
        let given = super::dos_command_line(&mut cpu, &path, Some("gui.exe"));
        assert_eq!(given, format!("\"C:\\{short}\\GUI.EXE\" -a"));
    }

    #[test]
    fn a_directory_ends_at_the_last_separator_of_either_kind() {
        assert_eq!(directory_of(r"C:\WINDOWS\SYSTEM\X.DLL"), r"C:\WINDOWS\SYSTEM");
        assert_eq!(directory_of("D:/METAL.EXE"), "D:");
        assert_eq!(directory_of(r"C:/WINDOWS\SYSTEM/X.DLL"), r"C:\WINDOWS\SYSTEM");
        assert_eq!(directory_of("X.DLL"), "");
    }

    /// The built-in GLU32 draws through the built-in OPENGL32, so an
    /// OPENGL32 from the `windows_dll_folder` folder takes the folder's
    /// GLU32 with it, when the folder has one.
    #[test]
    fn glu32_follows_a_replaced_opengl32() {
        let dir = std::env::temp_dir().join(format!("rust-dos-glu-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        cpu.bus.win32.guest_dlls = Some(dir.clone());
        cpu.bus.win32.guest_replace = vec!["opengl32".to_string()];
        let glu = stubs::find_dll("GLU32.DLL");
        // No OPENGL32 in the folder: both are built in.
        assert_eq!(builtin_for(&cpu.bus, "GLU32.DLL"), glu);
        std::fs::write(dir.join("opengl32.dll"), b"MZ").unwrap();
        // The folder's OPENGL32 but no GLU32: the built-in one is all
        // there is.
        assert_eq!(builtin_for(&cpu.bus, "OPENGL32.DLL"), None);
        assert_eq!(builtin_for(&cpu.bus, "GLU32.DLL"), glu);
        std::fs::write(dir.join("glu32.dll"), b"MZ").unwrap();
        assert_eq!(builtin_for(&cpu.bus, "GLU32.DLL"), None);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

