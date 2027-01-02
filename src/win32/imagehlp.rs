//! IMAGEHLP.DLL: the symbol and stack walking functions games of the
//! time call from their crash handlers, to write where they crashed into
//! a log (Grom and Zanzarah do). No module has debug symbols here, as
//! on a machine without the game's .DBG or .PDB files: modules are
//! found and described, symbols aren't, and a stack is walked by its
//! frame pointers. ReBaseImage moves a DLL file on disk to a new image
//! base, which MDK2 does to OPENGL32.DLL before it loads it, and
//! SearchTreeForFile looks for a file in a folder and those below it, as
//! the menu on Carmageddon II's Sold Out CD does for the Flash control.

use super::kernel32::files;
use super::kernel32::virtual_memory::allows;
use super::{call, process};
use super::stubs::{Api, Conv, Dll};
use crate::cpu::Cpu;

pub static DLL: Dll = Dll {
    name: "IMAGEHLP.DLL",
    base: 0xBF70_0000,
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
    stdcall("ImagehlpApiVersion", 22, 0, imagehlp_api_version),
    stdcall("StackWalk", 36, 9, stack_walk),
    stdcall("SymCleanup", 37, 1, true_),
    stdcall("SymFunctionTableAccess", 40, 2, null),
    stdcall("SymGetModuleBase", 41, 2, sym_get_module_base),
    stdcall("SymGetModuleInfo", 42, 3, sym_get_module_info),
    stdcall("SymGetOptions", 43, 0, sym_get_options),
    stdcall("SymGetSymFromAddr", 45, 4, sym_get_sym_from_addr),
    stdcall("SymInitialize", 49, 3, true_),
    stdcall("SymLoadModule", 50, 6, sym_load_module),
    stdcall("SymSetOptions", 52, 1, sym_set_options),
    stdcall("SymUnDName", 54, 3, sym_und_name),
    stdcall("SymUnloadModule", 55, 2, true_),
    stdcall("UnDecorateSymbolName", 57, 4, undecorate_symbol_name),
    stdcall("ImageNtHeader", 17, 1, image_nt_header),
    stdcall("ReBaseImage", 30, 11, rebase_image),
    stdcall("EnumerateLoadedModules", 4, 3, enumerate_loaded_modules),
    stdcall("SearchTreeForFile", 33, 3, search_tree_for_file),
];

const TRUE: u32 = 1;
const FALSE: u32 = 0;

/// The bytes of the longest path there is on Windows 98, with its 0, and
/// the least room that SearchTreeForFile's caller gives for one.
const MAX_PATH: usize = 260;

const ERROR_NO_MORE_FILES: u32 = 18;
const ERROR_INVALID_PARAMETER: u32 = 87;
const ERROR_MOD_NOT_FOUND: u32 = 126;
const ERROR_INVALID_ADDRESS: u32 = 487;

/// SymSetOptions' SYMOPT_UNDNAME, which the options start with.
const SYMOPT_UNDNAME: u32 = 2;

/// IMAGEHLP_MODULE's size, and where its names are: ModuleName (32
/// bytes), ImageName and LoadedImageName (256 each).
const IMAGEHLP_MODULE: u32 = 572;
const MODULE_NAME: u32 = 28;
const IMAGE_NAME: u32 = 60;
const LOADED_IMAGE_NAME: u32 = 316;

/// What a process has of IMAGEHLP: the options SymSetOptions set, None
/// until it does, and the API_VERSION ImagehlpApiVersion gives.
#[derive(Clone, Debug, Default)]
pub struct State {
    options: Option<u32>,
    api_version: u32,
}

crate::state_fields!(State {
    options,
    api_version
});

/// SearchTreeForFile(root, name, buffer): TRUE with the path in the buffer
/// of the first file below the folder `root` that has the last part of
/// `name` as its long name. Wildcards, short names and folders don't
/// count, and hidden files do. Without one, FALSE with the buffer as it was.
///
/// The folders are gone through in the order of their entries, each
/// subfolder where it comes. The path has `root` as it was given and the
/// names as they are on the disk. On Windows 98 SE
/// (`fixtures/probe-search-tree`) the last error is that of its searches,
/// which also a found file leaves at ERROR_NO_MORE_FILES when a whole
/// subfolder was gone through before it. Windows faults where folders are
/// more than 31 deep, and here the search goes on.
fn search_tree_for_file(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    use super::user32::{set_error, string_at};
    let &[root, name, buffer] = args else {
        unreachable!()
    };
    let root = string_at(cpu, root)?;
    let name = string_at(cpu, name)?;
    // Windows writes to the buffer only what it found, but a null one is an
    // access violation either way.
    if !cpu.bus.guest_probe(buffer, 1, true) {
        return None;
    }
    let name = name.rsplit(['\\', '/', ':']).next().unwrap_or("");
    let mut searched = false;
    let found = match name {
        "" => Ok(None),
        name => search_tree(cpu, &root, name, &mut searched),
    };
    match found {
        Ok(Some(path)) => {
            let mut bytes = crate::dosstr::to_bytes(&path);
            bytes.push(0);
            if !cpu.bus.guest_probe(buffer, bytes.len(), true) {
                return None;
            }
            cpu.bus.guest_write_bytes(buffer, &bytes);
            if searched {
                set_error(cpu, ERROR_NO_MORE_FILES);
            }
            Some(TRUE)
        }
        Ok(None) => {
            set_error(cpu, ERROR_NO_MORE_FILES);
            Some(FALSE)
        }
        Err(error) => {
            set_error(cpu, error);
            Some(FALSE)
        }
    }
}

/// The path of the first file `name` below `folder`, or the error of a
/// folder that isn't there. `searched` is set once a whole folder was gone
/// through.
fn search_tree(
    cpu: &mut Cpu,
    folder: &str,
    name: &str,
    searched: &mut bool,
) -> Result<Option<String>, u32> {
    const DIRECTORY: u32 = 0x10;
    let start = match folder {
        "" => String::new(),
        folder if folder.ends_with('\\') => folder.to_string(),
        folder => format!("{folder}\\"),
    };
    for entry in files::find_spec(cpu, &format!("{start}*.*"))? {
        let path = format!("{start}{}", entry.name);
        // A host folder can have longer paths, and a link in it to a folder
        // above has them without end. A char is one of the path's bytes.
        if path.chars().count() >= MAX_PATH {
            continue;
        }
        if entry.attributes & DIRECTORY == 0 {
            if entry.name.eq_ignore_ascii_case(name) {
                return Ok(Some(path));
            }
        } else if entry.name != "." && entry.name != ".." {
            // A folder that can't be read has nothing to find.
            if let Ok(Some(found)) = search_tree(cpu, &path, name, searched) {
                return Ok(Some(found));
            }
        }
    }
    *searched = true;
    Ok(None)
}

fn true_(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(TRUE)
}

/// SymFunctionTableAccess(process, address): x86 code has no function
/// tables, and there are no FPO records without symbols.
fn null(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(0)
}

/// ImagehlpApiVersion(): an API_VERSION of 4.0, the version Windows 98's
/// IMAGEHLP reports, in a block of the process heap that stays.
fn imagehlp_api_version(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    let kept = super::process(cpu).imagehlp.api_version;
    if kept != 0 {
        return Some(kept);
    }
    let Some(at) = super::with_process(cpu, |p, bus| p.heap.alloc(&mut p.memory, bus, 8)) else {
        return Some(0);
    };
    super::process(cpu).imagehlp.api_version = at;
    // MajorVersion, MinorVersion, Revision, Reserved.
    for (i, v) in [4u16, 0, 5, 0].iter().enumerate() {
        cpu.bus.guest_write_16(at + 2 * i as u32, *v);
    }
    Some(at)
}

fn sym_get_options(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(
        super::process(cpu)
            .imagehlp
            .options
            .unwrap_or(SYMOPT_UNDNAME),
    )
}

fn sym_set_options(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    super::process(cpu).imagehlp.options = Some(args[0]);
    Some(args[0])
}

/// The module of the running process that `address` is in: its base,
/// size, file name and path. Images mapped as data files aren't modules
/// (as for GetModuleHandle).
fn module_at(cpu: &mut Cpu, address: u32) -> Option<(u32, u32, String, String)> {
    process(cpu)
        .modules
        .iter()
        .filter(|m| m.flags & super::loader::DATAFILE == 0)
        .find(|m| address >= m.base && address - m.base < m.size)
        .map(|m| (m.base, m.size, m.name.clone(), m.path.clone()))
}

/// SymGetModuleBase(process, address): the base of the module the
/// address is in, or 0.
fn sym_get_module_base(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(module_at(cpu, args[1]).map_or(0, |m| m.0))
}

/// SymLoadModule(process, file, image, module, base, size): the base of
/// the module, which is loaded already: `base`, or else the base of the
/// module loaded from the image's file, or of its name, as
/// GetModuleHandleA finds it. 0 for a module that isn't there.
fn sym_load_module(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[_, _, image, _, base, _] = args else {
        unreachable!()
    };
    if base != 0 {
        return Some(base);
    }
    let name = if image == 0 {
        String::new()
    } else {
        super::user32::string_at(cpu, image)?
    };
    let found = super::running_module_named(cpu, &name);
    if found.is_none() {
        super::set_last_error(cpu, ERROR_MOD_NOT_FOUND);
    }
    Some(found.unwrap_or(0))
}

/// Write `text` at `at` as a string of at most `room` bytes with its
/// zero.
fn write_string(cpu: &mut Cpu, at: u32, room: usize, text: &str) {
    write_bytes(cpu, at, room, crate::dosstr::to_bytes(text));
}

/// Write the string `bytes` at `at`, cut to at most `room` bytes with its
/// zero. How many bytes of it were written, without the zero.
fn write_bytes(cpu: &mut Cpu, at: u32, room: usize, mut bytes: Vec<u8>) -> usize {
    bytes.truncate(room - 1);
    let len = bytes.len();
    bytes.push(0);
    cpu.bus.guest_write_bytes(at, &bytes);
    len
}

/// SymGetModuleInfo(process, address, info): IMAGEHLP_MODULE of the
/// module the address is in, without symbols (SymNone).
fn sym_get_module_info(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[_, address, info] = args else {
        unreachable!()
    };
    if info == 0 || !allows(cpu, info, IMAGEHLP_MODULE, true) {
        super::set_last_error(cpu, ERROR_INVALID_PARAMETER);
        return Some(FALSE);
    }
    if cpu.bus.guest_read_32(info) < IMAGEHLP_MODULE {
        super::set_last_error(cpu, ERROR_INVALID_PARAMETER);
        return Some(FALSE);
    }
    let Some((base, size, name, path)) = module_at(cpu, address) else {
        super::set_last_error(cpu, ERROR_MOD_NOT_FOUND);
        return Some(FALSE);
    };
    cpu.bus
        .guest_fill(info + 4, (IMAGEHLP_MODULE - 4) as usize, 0);
    cpu.bus.guest_write_32(info + 4, base);
    cpu.bus.guest_write_32(info + 8, size);
    let stem = name.rsplit_once('.').map_or(name.as_str(), |(s, _)| s);
    write_string(cpu, info + MODULE_NAME, 32, stem);
    write_string(cpu, info + IMAGE_NAME, 256, &path);
    write_string(cpu, info + LOADED_IMAGE_NAME, 256, &path);
    Some(TRUE)
}

/// SymGetSymFromAddr(process, address, displacement, symbol): there are
/// no symbols to find.
fn sym_get_sym_from_addr(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    super::set_last_error(cpu, ERROR_INVALID_ADDRESS);
    Some(FALSE)
}

/// SymUnDName(symbol, name, length): the IMAGEHLP_SYMBOL's name (at 20,
/// after five DWORDs) as it is: names aren't undecorated (see
/// UnDecorateSymbolName).
fn sym_und_name(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[symbol, out, length] = args else {
        unreachable!()
    };
    if symbol == 0 || out == 0 || length == 0 {
        return Some(FALSE);
    }
    let name = super::user32::bytes_at(cpu, symbol.wrapping_add(20))?;
    write_bytes(cpu, out, length as usize, name);
    Some(TRUE)
}

/// UnDecorateSymbolName(name, out, length, flags): the name, copied as
/// it is. C++ names aren't undecorated: only crash logs read them. The
/// length of what was written.
fn undecorate_symbol_name(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[name, out, length, _] = args else {
        unreachable!()
    };
    if name == 0 || out == 0 || length == 0 {
        super::set_last_error(cpu, ERROR_INVALID_PARAMETER);
        return Some(0);
    }
    let text = super::user32::bytes_at(cpu, name)?;
    Some(write_bytes(cpu, out, length as usize, text) as u32)
}

/// ImageNtHeader(base): the PE header of the image at `base`, or NULL.
/// Memory the program can't read gives NULL, as it does on Windows,
/// which catches the fault.
fn image_nt_header(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let base = args[0];
    if base == 0 || !allows(cpu, base, 0x40, false) {
        return Some(0);
    }
    if cpu.bus.guest_read_16(base) != 0x5A4D {
        return Some(0);
    }
    let at = base.wrapping_add(cpu.bus.guest_read_32(base + 0x3C));
    if !allows(cpu, at, 4, false) || cpu.bus.guest_read_32(at) != 0x4550 {
        return Some(0);
    }
    Some(at)
}

/// STACKFRAME's ADDRESSes (12 bytes each: offset, segment, mode), and
/// where its Params are.
const ADDR_PC: u32 = 0;
const ADDR_RETURN: u32 = 12;
const ADDR_FRAME: u32 = 24;
const ADDR_STACK: u32 = 36;
const PARAMS: u32 = 52;
/// STACKFRAME's size up to and with Reserved (KdHelp follows).
const STACKFRAME: u32 = 88;
/// ADDRESS's AddrModeFlat.
const ADDR_MODE_FLAT: u32 = 3;
const IMAGE_FILE_MACHINE_I386: u32 = 0x14C;

/// StackWalk(machine, process, thread, frame, context, read, table,
/// base, translate): the next frame of a stack, by its frame pointers.
/// The first call takes the PC, frame and stack the program set in the
/// STACKFRAME, and gives the return address and parameters of that
/// frame; each later one moves to the frame the saved EBP points to.
/// FALSE at the end of the chain, or when a frame can't be read, which
/// it checks without touching the memory: the chain of a crashed
/// program may lead anywhere. The program's memory callbacks aren't
/// called: the memory is the process's own.
fn stack_walk(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[machine, _, _, frame, ..] = args else {
        unreachable!()
    };
    if machine != IMAGE_FILE_MACHINE_I386
        || frame == 0
        || !allows(cpu, frame, STACKFRAME, true)
    {
        super::set_last_error(cpu, ERROR_INVALID_PARAMETER);
        return Some(FALSE);
    }
    let mut ebp = cpu.bus.guest_read_32(frame + ADDR_FRAME);
    let ret = cpu.bus.guest_read_32(frame + ADDR_RETURN);
    if ret != 0 {
        // A later call: the caller's frame.
        if !allows(cpu, ebp, 4, false) {
            return Some(FALSE);
        }
        let next = cpu.bus.guest_read_32(ebp);
        if next <= ebp {
            return Some(FALSE);
        }
        cpu.bus.guest_write_32(frame + ADDR_PC, ret);
        cpu.bus
            .guest_write_32(frame + ADDR_STACK, ebp.wrapping_add(8));
        ebp = next;
        cpu.bus.guest_write_32(frame + ADDR_FRAME, ebp);
    }
    if ebp == 0 || !allows(cpu, ebp, 24, false) {
        return Some(FALSE);
    }
    let ret = cpu.bus.guest_read_32(ebp + 4);
    if ret == 0 {
        return Some(FALSE);
    }
    cpu.bus.guest_write_32(frame + ADDR_RETURN, ret);
    for at in [ADDR_PC, ADDR_RETURN, ADDR_FRAME, ADDR_STACK] {
        cpu.bus.guest_write_32(frame + at + 8, ADDR_MODE_FLAT);
    }
    for i in 0..4 {
        let p = cpu.bus.guest_read_32(ebp + 8 + 4 * i);
        cpu.bus.guest_write_32(frame + PARAMS + 4 * i, p);
    }
    Some(TRUE)
}

const GENERIC_READ: u32 = 0x8000_0000;
const GENERIC_WRITE: u32 = 0x4000_0000;
const FILE_SHARE_READ: u32 = 1;
const OPEN_EXISTING: u32 = 3;

const ERROR_FILE_NOT_FOUND: u32 = 2;
const ERROR_BAD_EXE_FORMAT: u32 = 193;
/// The last error ReBaseImage of Windows 98 SE fails with on a file that
/// isn't a PE image: none.
const NOT_AN_IMAGE: u32 = 0;

/// What an image's place in the address space is rounded to.
const ALLOCATION_GRANULARITY: u32 = 0x1_0000;

/// What a ReBaseImage call asks for: whether to move the file or only
/// work out where it goes, and which way; the time stamp; the base it
/// goes to (or below); and where the old size, old base, new size and
/// new base go.
struct Request {
    rebase: bool,
    going_down: bool,
    stamp: u32,
    target: u32,
    outputs: [u32; 4],
}

/// ReBaseImage(name, symbol path, rebase, system files too, going down,
/// most size, old size, old base, new size, new base, time stamp): move
/// the PE file `name` to a new image base, as Windows 98 SE's IMAGEHLP
/// does: the programs of `tests/win32/win32_imagehlp_tests.rs` gave the
/// results those tests expect on a booted Windows 98 SE, and left the
/// same files. The file is found as MapAndLoad finds it, with
/// SearchPathA's directories and ".EXE" added to a name without an
/// extension. Its size in the address space is SizeOfImage rounded up to
/// 64 KB, and its new base the one `*new_base` has, or that size below it
/// when it goes down. Moving it adds the distance to each address its
/// base relocations name, writes the new image base, the time stamp if
/// it isn't 0, and the checksum CheckSumMappedFile gives. A file that is
/// where it is to go stays as it is.
///
/// `*new_base` is read first: a NULL `new_base` faults, and a base that
/// isn't a multiple of 64 KB fails with ERROR_INVALID_ADDRESS. The old
/// size and base and the new size are written once the file is read as
/// a PE image, and the new base once it is worked out: the image's new
/// base when it goes down, and the address after it when it goes up, for
/// the next image. A NULL for one of those faults only when it is
/// written. Without `rebase` only the sizes and the old base are worked
/// out, and the file is opened for reading alone. A file without base
/// relocations can't be moved and fails with ERROR_INVALID_ADDRESS.
/// Windows 98 SE moves a file whose header says IMAGE_FILE_SYSTEM even
/// when `system files too` is FALSE, and one larger than `most size`;
/// .DBG files on the symbol path aren't updated. The last error is 0 when
/// it succeeds.
///
/// A file a process has loaded can't be written, which fails with
/// ERROR_SHARING_VIOLATION. The built-in DLLs' files in the system
/// directory have no base relocations, so moving one fails with
/// ERROR_INVALID_ADDRESS. MDK2 moves OPENGL32.DLL (to just below
/// 64500000h) before it loads it: on Windows 98 that is the system's
/// OPENGL32.DLL; here the built-in one, which isn't loaded from its
/// file, can't be moved, and the game goes on, as it ignores the result.
fn rebase_image(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[
        name,
        _,
        rebase,
        _,
        going_down,
        _,
        old_size,
        old_base,
        new_size,
        new_base,
        stamp,
    ] = args
    else {
        unreachable!()
    };
    if !cpu.bus.guest_probe(new_base, 4, false) {
        return None;
    }
    let request = Request {
        rebase: rebase != 0,
        going_down: going_down != 0,
        stamp,
        target: cpu.bus.guest_read_32(new_base),
        outputs: [old_size, old_base, new_size, new_base],
    };
    let name = if name == 0 {
        String::new()
    } else {
        super::user32::string_at(cpu, name)?
    };
    let done = if !request.target.is_multiple_of(ALLOCATION_GRANULARITY) {
        Err(ERROR_INVALID_ADDRESS)
    } else {
        match super::kernel32::search_file_with_extension(cpu, &name, ".EXE") {
            Some(full) => rebase_path(cpu, &full, &request)?,
            None => Err(ERROR_FILE_NOT_FOUND),
        }
    };
    super::set_last_error(cpu, done.err().unwrap_or(0));
    Some(done.is_ok() as u32)
}

/// ReBaseImage on the file at the full path `full`: done, or the error.
/// None if writing what it gives back faults.
fn rebase_path(cpu: &mut Cpu, full: &str, request: &Request) -> Option<Result<(), u32>> {
    let access = if request.rebase {
        GENERIC_READ | GENERIC_WRITE
    } else {
        GENERIC_READ
    };
    let handle =
        match super::kernel32::open_handle(cpu, full, access, FILE_SHARE_READ, OPEN_EXISTING) {
            Ok(handle) => handle,
            Err(error) => return Some(Err(error)),
        };
    let done = rebase_open(cpu, handle, request);
    super::object::close(cpu, handle);
    done
}

/// ReBaseImage on the open file `handle`, as `rebase_path`.
fn rebase_open(cpu: &mut Cpu, handle: u32, request: &Request) -> Option<Result<(), u32>> {
    use super::kernel32::{read_file, seek_file, write_file};
    let mut file = Vec::new();
    loop {
        match read_file(cpu, handle, 0x8000) {
            Ok(bytes) if bytes.is_empty() => break,
            Ok(bytes) => file.extend(bytes),
            Err(error) => return Some(Err(error)),
        }
    }
    let Ok(headers) = rust_dos_pe::Headers::parse(&file) else {
        return Some(Err(NOT_AN_IMAGE));
    };
    let [old_size, old_base, new_size, new_base] = request.outputs;
    let size = headers
        .size_of_image
        .next_multiple_of(ALLOCATION_GRANULARITY);
    for (at, value) in [
        (old_size, headers.size_of_image),
        (old_base, headers.image_base),
        (new_size, size),
    ] {
        if !cpu.bus.guest_probe(at, 4, true) {
            return None;
        }
        cpu.bus.guest_write_32(at, value);
    }
    if !request.rebase {
        return Some(Ok(()));
    }
    if !headers.relocatable() {
        return Some(Err(ERROR_INVALID_ADDRESS));
    }
    let (base, next) = if request.going_down {
        let base = request.target.wrapping_sub(size);
        (base, base)
    } else {
        (request.target, request.target.wrapping_add(size))
    };
    if !cpu.bus.guest_probe(new_base, 4, true) {
        return None;
    }
    cpu.bus.guest_write_32(new_base, next);
    if base == headers.image_base {
        return Some(Ok(()));
    }
    if rust_dos_pe::rebase_file(&mut file, base).is_err() {
        return Some(Err(ERROR_BAD_EXE_FORMAT));
    }
    if request.stamp != 0 {
        rust_dos_pe::set_time_stamp(&mut file, request.stamp);
    }
    rust_dos_pe::set_checksum(&mut file);
    let written = seek_file(cpu, handle, 0, 0).and_then(|_| {
        file.chunks(0x8000)
            .try_for_each(|chunk| write_file(cpu, handle, chunk).map(|_| ()))
    });
    Some(written)
}

/// Windows 98 SE accepts zero and the current process ID. Its
/// OpenProcess handle gives TRUE with error 87 and no callbacks.
/// A live child's ID works, but its handle and expired ID do not.
/// Earlier OS versions follow this 98 SE behavior by choice.
/// See tests/win32/data/enumerate-loaded-modules.
fn enumerate_loaded_modules(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let pid = if args[0] == 0 {
        process(cpu).id
    } else {
        args[0]
    };
    let Some(target) = cpu.bus.win32.processes.iter().find(|p| p.id == pid) else {
        super::set_last_error(cpu, ERROR_INVALID_PARAMETER);
        return Some(TRUE);
    };

    // Save the list before entering guest code. A callback can change
    // the module list or save the machine in the middle of a walk.
    // Stack the names in reverse visit order after callback and context.
    let mut data = vec![args[1], args[2]];
    let modules = target
        .modules
        .iter()
        .filter(|m| m.flags & super::loader::DATAFILE == 0);
    let (fixed, dynamic): (Vec<_>, Vec<_>) =
        modules.partition(|m| m.flags & super::loader::STATIC != 0);
    for m in fixed
        .iter()
        .filter(|m| m.base != target.image_base)
        .chain(fixed.iter().filter(|m| m.base == target.image_base))
        .chain(dynamic.iter())
    {
        let mut name = crate::dosstr::to_bytes(&m.name);
        name.push(0);
        name.resize(name.len().next_multiple_of(4), 0);
        data.extend(name.as_chunks::<4>().0.iter().copied().map(u32::from_le_bytes));
        data.extend([name.len() as u32, m.base, m.size]);
    }
    let resume = call::here(cpu);
    next_module(cpu, resume, data);
    None
}

fn next_module(cpu: &mut Cpu, resume: (u32, u32), mut data: Vec<u32>) {
    if data.len() == 2 {
        super::set_last_error(cpu, 0);
        call::finish(cpu, resume, TRUE);
        return;
    }
    let [_, _, .., len, base, size] = data[..] else {
        call::finish(cpu, resume, FALSE);
        return;
    };
    data.truncate(data.len() - 3);
    if !len.is_multiple_of(4) || (len / 4) as usize > data.len() - 2 {
        call::finish(cpu, resume, FALSE);
        return;
    }
    let at = resume.1.wrapping_sub(len);
    if !cpu.bus.guest_probe(at, len as usize, true) {
        call::finish(cpu, resume, FALSE);
        return;
    }
    for i in (0..len / 4).rev() {
        cpu.bus.guest_write_32(at + 4 * i, data.pop().unwrap());
    }
    cpu.set_esp(at);
    let args = [at, base, size, data[1]];
    if !call::call(cpu, data[0], &args, call::ENUM_MODULES, resume, data) {
        call::finish(cpu, resume, FALSE);
    }
}

/// Windows 98 SE visits the remaining modules even on FALSE.
pub(super) fn module_returned(cpu: &mut Cpu, _: u32, call: call::Call) {
    next_module(cpu, call.resume, call.data);
}
