//! The system's 16-bit modules: KERNEL, USER, GDI and the others, NE
//! images the emulator builds when the Win16 process starts and loads as
//! it loads any module (module.rs). Each has one code segment of stubs,
//! one for each function, of a service trap and the return that takes
//! the function's arguments off the stack:
//!
//! ```text
//! GetVersion:   FE 3E 03 00 00  service trap, function 0003h
//!               CB 90 90        retf      (no arguments)
//! IsWindow:     FE 3E 3E 04 00
//!               CA 02 00        retf 2    (Pascal, one word)
//! ```
//!
//! A function's id is its module's place in `MODULES` and its own in the
//! module's table; saved states keep the stubs, so the tables only grow
//! at their ends (`win32::stub_tables`). A function's arguments, read
//! from the 16-bit stack as its signature says (`Api16::args`), go to
//! Rust (`Run::Rust`), or go on to the function of a built-in DLL that
//! does what it does (`Run::Win32`), translated: 16:16 pointers become
//! flat ones, handles USER32's.

use super::thunk;
use crate::cpu::{Cpu, Seg};
use crate::dpmi::Context;
use rust_dos_ne as ne;

/// How a function takes its arguments.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Conv16 {
    /// Pushed first to last, taken off by the function.
    Pascal,
    /// Pushed last to first, left for the caller (wsprintf).
    Cdecl,
    /// In the registers, which it returns its results in (InitTask,
    /// DOS3Call).
    Register,
}

/// A function's Rust side: the arguments, converted as the signature
/// says; what it returns in DX:AX, or None for one that sets the
/// registers itself (or doesn't return).
pub type Handler16 = fn(&mut Cpu, &[u32]) -> Option<u32>;

#[derive(Clone, Copy)]
pub enum Run {
    Rust(Handler16),
    /// The built-in DLL's function that does the work, by the DLL's and
    /// its names, and what the 16-bit function returns (`ret` letters):
    /// w a word or long the 32-bit value's low part, b a BOOL, i an icon
    /// or cursor handle, m a menu handle, a an accelerator table's handle,
    /// n an instance handle.
    Win32(&'static str, &'static str, u8),
    /// A constant: its value (as __AHINCR is).
    Value(fn(&Cpu) -> u16),
    /// A variable in the module's data segment, its second: its bytes
    /// (as COMPOBJ's _IID_IUnknown, a GUID, is).
    Data(&'static [u8]),
    /// A function the module exports that the built-in Windows doesn't
    /// have yet: a call of it ends the program saying so, as a call of an
    /// import no module has does (`missing_address`).
    Missing,
}

/// A function of a system module.
///
/// The signature's letters, one for each argument, first to last:
/// w a word, s a signed word, l a long, p a 16:16 pointer the function
/// gets flat, S one it gets as it is, r a resource name (a 16:16
/// pointer, or a number when its selector is 0), i an icon or cursor
/// handle, m a menu handle, a an accelerator table's handle, n an
/// instance or module handle (the 32-bit functions get the image of its
/// resources), h a window to go after (HWND_TOPMOST and HWND_NOTOPMOST
/// widened to their 32-bit values), R a pointer to a RECT and P one to
/// a POINT, which the 32-bit functions get 32-bit copies of, written
/// back when they return.
pub struct Api16 {
    pub name: &'static str,
    /// Its ordinal, or 0 for the system's own stubs, which aren't
    /// exported.
    pub ordinal: u16,
    pub args: &'static str,
    pub conv: Conv16,
    pub run: Run,
}

pub const fn rust(name: &'static str, ordinal: u16, args: &'static str, h: Handler16) -> Api16 {
    Api16 {
        name,
        ordinal,
        args,
        conv: Conv16::Pascal,
        run: Run::Rust(h),
    }
}

pub const fn cdecl(name: &'static str, ordinal: u16, args: &'static str, h: Handler16) -> Api16 {
    Api16 {
        name,
        ordinal,
        args,
        conv: Conv16::Cdecl,
        run: Run::Rust(h),
    }
}

pub const fn register(name: &'static str, ordinal: u16, h: Handler16) -> Api16 {
    Api16 {
        name,
        ordinal,
        args: "",
        conv: Conv16::Register,
        run: Run::Rust(h),
    }
}

pub const fn win32(
    name: &'static str,
    ordinal: u16,
    args: &'static str,
    dll: &'static str,
    function: &'static str,
    ret: u8,
) -> Api16 {
    Api16 {
        name,
        ordinal,
        args,
        conv: Conv16::Pascal,
        run: Run::Win32(dll, function, ret),
    }
}

pub const fn win32_cdecl(
    name: &'static str,
    ordinal: u16,
    args: &'static str,
    dll: &'static str,
    function: &'static str,
    ret: u8,
) -> Api16 {
    Api16 {
        name,
        ordinal,
        args,
        conv: Conv16::Cdecl,
        run: Run::Win32(dll, function, ret),
    }
}

pub const fn value(name: &'static str, ordinal: u16, f: fn(&Cpu) -> u16) -> Api16 {
    Api16 {
        name,
        ordinal,
        args: "",
        conv: Conv16::Pascal,
        run: Run::Value(f),
    }
}

pub const fn variable(name: &'static str, ordinal: u16, data: &'static [u8]) -> Api16 {
    Api16 {
        name,
        ordinal,
        args: "",
        conv: Conv16::Pascal,
        run: Run::Data(data),
    }
}

pub const fn missing(name: &'static str, ordinal: u16) -> Api16 {
    Api16 {
        name,
        ordinal,
        args: "",
        conv: Conv16::Pascal,
        run: Run::Missing,
    }
}

/// A system module.
pub struct Def {
    /// Its module name, and its file's name.
    pub name: &'static str,
    pub file: &'static str,
    pub apis: &'static [Api16],
    /// Whether it is a library (all of them but KERNEL, USER and GDI,
    /// which Windows 3.1 has as programs).
    pub library: bool,
}

/// The system modules. Append only (see the module's notes).
pub static MODULES: &[&Def] = &[
    &super::kernel::MODULE,
    &super::user::MODULE,
    &super::gdi::MODULE,
    &super::misc::KEYBOARD,
    &super::misc::SOUND,
    &super::misc::SYSTEM,
    &super::misc::WIN87EM,
    &super::misc::TOOLHELP,
    &super::misc::SHELL,
    &super::misc::COMMDLG,
    &super::misc::MMSYSTEM,
    &super::misc::LZEXPAND,
    &super::misc::VER,
    &super::misc::WING,
    &super::ddeml::MODULE,
    &super::misc::DISPLAY,
    &super::setupx::MODULE,
    &super::ole2::COMPOBJ,
    &super::storage::STORAGE,
    &super::ole2::OLE2,
    &super::ole2::OLE2NLS,
    &super::ole2disp::OLE2DISP,
    &super::typelib::TYPELIB,
    &super::universal::WIN32S16,
    &super::vfw::AVIFILE,
    &super::vfw::MSVIDEO,
    &super::dispdib::MODULE,
    &super::olesvr::MODULE,
];

/// The place in `MODULES` of the module named `name` ("USER",
/// "USER.EXE", "user"), or whose file it is ("KRNL386.EXE").
pub fn find(name: &str) -> Option<usize> {
    let name = name.trim();
    let file = name.rsplit(['\\', '/', ':']).next().unwrap_or(name);
    // A file's name names its module even where the two differ, as
    // KRNL386.EXE names KERNEL.
    if let Some(i) = MODULES
        .iter()
        .position(|m| m.file.eq_ignore_ascii_case(file))
    {
        return Some(i);
    }
    let base = file.split('.').next().unwrap_or(file);
    MODULES
        .iter()
        .position(|m| m.name.eq_ignore_ascii_case(base))
}

/// The trap id of function `api` of the module `module` (its place in
/// `MODULES`): 6 bits of the module above 10 of the function.
pub fn id(module: usize, api: usize) -> u16 {
    assert!(module < 0x40 && api < 0x400, "no 16-bit trap id for {module}, {api}");
    (module << 10 | api) as u16
}

/// Bytes each function's stub takes.
pub const STUB: u32 = 8;

/// The bytes of a stub's trap.
const TRAP_LEN: usize = crate::win32::TRAP_LEN as usize;

// The trap and a RETF that takes the arguments off fit in a stub.
const _: () = assert!(TRAP_LEN + 3 <= STUB as usize);

/// The stubs at the end of KERNEL's code segment that imports nothing
/// has go to: one for each such import, calls of which end the program.
pub const MISSING: usize = 64;

/// The id, in KERNEL's, and the place in KERNEL's code segment of the
/// first stub for an import nothing has: the last `MISSING` of KERNEL's
/// 400h ids. The stubs of KERNEL's functions take the places before it,
/// the rest of them zeros until KERNEL's table grows into them, so a
/// function appended to the table takes a place and an id no missing
/// stub has, and a saved state's missing stubs keep theirs.
///
/// States saved before #1599 have the missing stubs right after
/// KERNEL's stubs, with the ids of those places: their KERNEL code
/// segment is that many stubs long (`mend`).
pub const FIRST_MISSING: usize = 0x400 - MISSING;

/// The stub of `api`, whose id is `id`.
fn stub(id: u16, api: &Api16) -> [u8; STUB as usize] {
    let mut code = [0x90; STUB as usize];
    code[..TRAP_LEN].copy_from_slice(&crate::win32::trap(id.into()));
    let bytes = arg_bytes(api.args);
    if api.conv == Conv16::Pascal && bytes > 0 {
        let [lo, hi] = bytes.to_le_bytes();
        code[TRAP_LEN..TRAP_LEN + 3].copy_from_slice(&[0xCA, lo, hi]);
    } else {
        code[TRAP_LEN] = 0xCB;
    }
    code
}

/// The stub with the trap id `id` (in KERNEL's) for an import nothing
/// has.
fn missing_stub(id: usize) -> [u8; STUB as usize] {
    let mut code = [0x90; STUB as usize];
    code[..TRAP_LEN].copy_from_slice(&crate::win32::trap(id as u32));
    code[TRAP_LEN] = 0xCB;
    code
}

/// The bytes of arguments the signature `args` says.
pub fn arg_bytes(args: &str) -> u16 {
    args.bytes()
        .map(|c| match c {
            b'l' | b'p' | b'S' | b'r' | b'R' | b'P' => 4,
            _ => 2,
        })
        .sum()
}

/// The NE image of the system module `index`: its code segment of stubs
/// and its entry table, the constants' values `cpu` has.
pub fn image(cpu: &Cpu, index: usize) -> Vec<u8> {
    builder(index, |f| f(cpu)).build()
}

/// The file of the system module `index` in the system directory
/// (win32/dll_files.rs): its image, with `version` (VS_VERSIONINFO in
/// the ANSI layout) as its version resource, so that a program that
/// reads the file finds the module's name, its exports and its version.
/// Its constants (KERNEL's __0040H, __AHINCR, __WINFLAGS) are all 0, as
/// their values come from a running machine (`Run::Value` takes the
/// CPU). Loading it binds the built-in module (module.rs), so its stubs
/// never run as a module of their own.
pub fn file(index: usize, version: &[u8]) -> Vec<u8> {
    let mut b = builder(index, |_| 0);
    b.resource(ne::ResId::Int(RT_VERSION), ne::ResId::Int(1), 0, version);
    b.build()
}

/// The resource type of a version resource.
const RT_VERSION: u16 = 16;

/// The description of the system module `def`'s image and file.
fn description(def: &Def) -> String {
    format!("{} (built-in)", def.file)
}

/// The system module whose file (`file`) the NE file `file` is a copy
/// of, known by its module name and its description, which no other
/// file has.
pub fn of_file(file: &[u8]) -> Option<usize> {
    let parsed = ne::Module::parse(file).ok()?;
    let text = &parsed.nonresident_names.first()?.0;
    MODULES
        .iter()
        .position(|def| parsed.name() == def.name && *text == description(def))
}

/// The size of USER's automatic data segment, its DGROUP. USER's
/// instance is that segment's selector, which Windows gives as the
/// desktop window's GWW_HINSTANCE. On Windows 3.1 a window's HWND is
/// the offset of its WND there, and programs written for it read and
/// write a window's WND at that offset: Civilization II's CIVJUMP.DLL
/// writes hwndOwner at hwnd+6. Windows 95 kept the WND elsewhere, and
/// its USER's DGROUP is a data segment where such a write changes no
/// window (a probe on Windows 95 OSR2.5: limit 21Fh, the write at +6
/// leaves GetWindow(GW_OWNER) as it was). Here it is 64 KB of zeros, so
/// every 16-bit HWND is an offset inside it.
const USER_DGROUP: u32 = 0x1_0000;

/// The size of GDI's automatic data segment, where a program can find its
/// bitmaps at their handles (`shims::win31::gdi_heap`).
const GDI_DGROUP: u32 = 0x1_0000;

/// The size of the other system modules' automatic data segments, zeros
/// here. Windows 98 SE gives each a data segment, whose handle is the
/// module's instance, but WIN87EM (fixtures/probe-win16-gdi-bitmap).
const DGROUP: u32 = 0x1000;

/// The NE image of the system module `index`, to build, the values of its
/// constants from `constant`.
fn builder(index: usize, constant: impl Fn(fn(&Cpu) -> u16) -> u16) -> ne::Builder {
    let def = MODULES[index];
    let flags = if def.library {
        ne::LIBMODULE | ne::SINGLEDATA | ne::PROTMODE
    } else {
        ne::SINGLEDATA | ne::PROTMODE
    };
    let mut b = ne::Builder::new(def.name, flags);
    let mut code: Vec<u8> = def
        .apis
        .iter()
        .enumerate()
        .flat_map(|(i, api)| stub(id(index, i), api))
        .collect();
    if index == 0 {
        code.resize(FIRST_MISSING * STUB as usize, 0);
        for k in 0..MISSING {
            code.extend_from_slice(&missing_stub(FIRST_MISSING + k));
        }
    }
    b.segment(ne::SegmentSpec {
        data: code,
        flags: ne::SEG_READONLY,
        alloc: 0,
        relocations: Vec::new(),
    });
    let data: Vec<u8> = def
        .apis
        .iter()
        .flat_map(|api| match api.run {
            Run::Data(bytes) => bytes,
            _ => &[],
        })
        .copied()
        .collect();
    // The module's variables, if it has any, start its DGROUP.
    let dgroup = match def.name {
        "WIN87EM" => 0,
        "USER" => USER_DGROUP,
        "GDI" => GDI_DGROUP,
        _ => DGROUP,
    };
    if !data.is_empty() || dgroup != 0 {
        let data_len = data.len() as u32;
        b.segment(ne::SegmentSpec {
            data,
            flags: ne::SEG_DATA,
            alloc: dgroup.max(data_len),
            relocations: Vec::new(),
        });
    }
    if dgroup != 0 {
        b.auto_data(2, 0, 0);
    }
    b.description(&description(def));
    b.expected_version(0x030A);
    for (i, api) in def.apis.iter().enumerate() {
        if api.ordinal == 0 {
            continue;
        }
        let entry = match api.run {
            Run::Value(f) => ne::Entry::Constant {
                value: constant(f),
                flags: ne::ENTRY_EXPORTED,
            },
            Run::Data(_) => ne::Entry::Code {
                segment: 2,
                offset: data_offset(def, i),
                flags: ne::ENTRY_EXPORTED,
                moveable: false,
            },
            _ => ne::Entry::Code {
                segment: 1,
                offset: (i as u32 * STUB) as u16,
                flags: ne::ENTRY_EXPORTED,
                moveable: false,
            },
        };
        b.entry(api.ordinal, entry);
        b.export(api.name, api.ordinal, true);
    }
    b
}

/// Where the variable `apis[i]` of the module `def` is in its data
/// segment: after the variables before it.
pub fn data_offset(def: &Def, i: usize) -> u16 {
    def.apis[..i]
        .iter()
        .map(|api| match api.run {
            Run::Data(bytes) => bytes.len() as u16,
            _ => 0,
        })
        .sum()
}

/// The module and function of the id `id`.
pub fn api(id: u16) -> Option<(&'static Def, &'static Api16)> {
    let def = MODULES.get((id >> 10) as usize)?;
    Some((def, def.apis.get((id & 0x3FF) as usize)?))
}

/// "USER.IsWindow", for the log and debuggers.
pub fn function_name(id: u16) -> Option<String> {
    let (def, api) = api(id)?;
    Some(format!("{}.{}", def.name, api.name))
}

/// What the stub with the trap id `id` in a system module's code runs,
/// for the disassembler and the profiler: "Win16 USER.IsWindow". KERNEL's
/// ids from `FIRST_MISSING` on are the stubs of functions the built-in
/// Windows doesn't have (`missing_address`), which `call` numbers from 0.
pub fn trap_name(id: u32) -> String {
    let Ok(id) = u16::try_from(id) else {
        return format!("Win16 {id:06X}h");
    };
    if let Some(name) = function_name(id) {
        return format!("Win16 {name}");
    }
    if let Some(k) = missing_index(id) {
        return format!("Win16 missing function {k}");
    }
    format!("Win16 {id:04X}h")
}

/// Which stub for an import nothing has the trap id `id` is, if it is
/// one.
fn missing_index(id: u16) -> Option<usize> {
    (id as usize)
        .checked_sub(FIRST_MISSING)
        .filter(|&k| k < MISSING)
}

/// How many stubs of its functions the loaded image of a system module
/// has room for at the start of its code segment. An image from an
/// older table lacks the stubs of the functions appended since: where
/// they would be, it has KERNEL's missing stubs (in a state from before
/// #1599) or nothing.
pub fn stubs_in(m: &super::Module16) -> usize {
    let size = (m.segments.first().map_or(0, |s| s.size) / STUB) as usize;
    match m.builtin {
        Some(0) => size.saturating_sub(MISSING),
        _ => size,
    }
}

/// The 16:16 address of the stub of the function `name` of the system
/// module `module`, once that is loaded.
pub fn stub_address(cpu: &Cpu, module: usize, name: &str) -> Option<u32> {
    let i = MODULES[module].apis.iter().position(|a| a.name == name)?;
    let m = loaded(cpu, module)?;
    let sel = m.segments.first()?.selector;
    Some(((sel as u32) << 16) | stub_offset(m, i)? as u32)
}

/// The offset of the stub of the entry `i` of the system module `m` in
/// its code segment, which every entry of the table has, constants and
/// variables too: its place in the table, or in the order of an older
/// table that a loaded state's segment has (`mend_order`). None when
/// that segment has no stub for it: one from an older table lacks the
/// entries put into the table's middle or appended since (`stubs_in`).
pub fn stub_offset(m: &super::Module16, i: usize) -> Option<u16> {
    match &m.older {
        Some(older) => older.get(i).copied().flatten(),
        None => (i < stubs_in(m)).then_some((i as u32 * STUB) as u16),
    }
}

/// Mend the system modules of a state just loaded whose code segments are
/// from an older table, of before an entry went into its middle or
/// functions were appended (`win32::stub_tables`): each stub traps with
/// the id its function has now, and `stub_offset` follows the segment's
/// order. Its entry table, which programs' imports were bound from, has
/// that order already. The segment ends with its stubs, so a function it
/// lacks has none, and the module doesn't export it, as the build that
/// made it didn't. A segment whose stubs are where no table had them
/// fails the load.
pub(crate) fn mend_order(bus: &mut crate::bus::Bus) -> crate::savestate::Result<()> {
    use crate::win32::stub_tables::{self as tables, Image, Of};
    for m in &mut bus.win32.win16.modules {
        m.older = None;
    }
    let pid = bus.win32.win16.pid;
    let Some(p) = bus.win32.processes.iter().position(|p| p.id == pid) else {
        return Ok(());
    };
    let process = std::mem::take(&mut bus.win32.processes[p]);
    let mut result = Ok(());
    for m in 0..bus.win32.win16.modules.len() {
        let module = &bus.win32.win16.modules[m];
        let Some(b) = module.builtin.map(usize::from) else {
            continue;
        };
        let def = MODULES[b];
        let arena = &bus.win32.win16.arena;
        let base = |sel: u16| arena.get(&super::ldt::index(sel)).map(|a| a.base);
        let code = module.segments.first().map(|s| (base(s.selector), s.size));
        let (true, Some(db), Some((Some(code), size))) = (
            tables::mended(Of::Module(def.name)),
            base(module.handle),
            code,
        ) else {
            continue;
        };
        let order = {
            let (bus, memory) = (&*bus, &process.memory);
            let read = |at: u32, len: usize| crate::win32::loader::peek(bus, memory, at, len);
            let word = |at: u32| read(at, 2).map(|w| u16::from_le_bytes([w[0], w[1]]));
            // The entry table of the module's database, which is a copy of
            // its header and tables.
            let entries = word(db + 4)
                .zip(word(db + 6))
                .and_then(|(at, len)| read(db + at as u32, len as usize))
                .and_then(|table| ne::entries(&table).ok())
                .unwrap_or_default();
            let exported = def
                .apis
                .iter()
                .filter(|api| api.ordinal != 0)
                .filter_map(|api| match entries.get(api.ordinal as usize - 1)? {
                    ne::Entry::Code {
                        segment: 1, offset, ..
                    } if (*offset as u32).is_multiple_of(STUB) => {
                        let place = (*offset as u32 / STUB) as usize;
                        Some((api.name.as_bytes().to_vec(), place))
                    }
                    _ => None,
                })
                .collect();
            let stub = |p: usize| {
                let at = p as u32 * STUB;
                if at + STUB > size {
                    return None;
                }
                read(code + at, STUB as usize)?.try_into().ok()
            };
            let names: Vec<&'static str> = def.apis.iter().map(|a| a.name).collect();
            tables::image_order(&Image {
                of: Of::Module(def.name),
                names: &names,
                exported,
                stub: &stub,
                id: &|api| id(b, api).into(),
                code: &|_| false,
            })
        };
        let Some(order) = order else {
            result = Err(crate::savestate::StateError::Invalid(format!(
                "the 16-bit {}'s stubs are in an order this rust-dos doesn't know, and \
                 would call other functions than the programs'",
                def.name
            )));
            break;
        };
        if order.len() == def.apis.len() {
            continue;
        }
        let mut offsets = vec![None; def.apis.len()];
        for (slot, &api) in order.iter().enumerate() {
            let at = code + slot as u32 * STUB;
            let (then, now) = (id(b, slot), id(b, api));
            let len = crate::win32::TRAP_LEN as usize;
            if let Some(bytes) = crate::win32::loader::peek(bus, &process.memory, at, len)
                && tables::rewrites(&bytes, then.into(), now.into())
            {
                let now = crate::win32::trap(now.into());
                process.memory.write(bus, at + 2, &now[2..]);
            }
            offsets[api] = Some((slot as u32 * STUB) as u16);
        }
        bus.win32.win16.modules[m].older = Some(offsets);
    }
    bus.win32.processes[p] = process;
    result
}

/// The system module `module` (its place in `MODULES`), once it is
/// loaded.
fn loaded(cpu: &Cpu, module: usize) -> Option<&super::Module16> {
    cpu.bus
        .win32
        .win16
        .modules
        .iter()
        .find(|m| m.builtin == Some(module as u16))
}

/// The 16:16 address of the stub that stands for the import `name`
/// nothing has: 0 when there are no more of them. The missing stubs are
/// the last `MISSING` of KERNEL's code segment: at `FIRST_MISSING`, or
/// right after KERNEL's own stubs in a state from before #1599.
pub fn missing_address(cpu: &mut Cpu, name: String) -> u32 {
    let missing = &mut cpu.bus.win32.win16.missing;
    let k = match missing.iter().position(|m| *m == name) {
        Some(k) => k,
        None => {
            missing.push(name);
            missing.len() - 1
        }
    };
    if k >= MISSING {
        return 0;
    }
    let Some(kernel) = loaded(cpu, 0) else {
        return 0;
    };
    let Some(code) = kernel.segments.first() else {
        return 0;
    };
    ((code.selector as u32) << 16) | ((stubs_in(kernel) + k) as u32 * STUB)
}

/// Replace only a complete, unmodified missing stub so a Pascal
/// return pops the caller's arguments even in an older image.
fn formerly_missing_stub(module: usize, i: usize, bytes: &[u8]) -> Option<[u8; STUB as usize]> {
    let trap = id(module, i);
    (bytes == missing_stub(trap as usize)).then(|| stub(trap, &MODULES[module].apis[i]))
}

fn mend_pascal_stubs(
    bus: &mut crate::bus::Bus,
    process: &crate::win32::Process,
    module_name: &str,
    ordinals: &[u16],
) {
    let win16 = &bus.win32.win16;
    let Some(m) = win16
        .modules
        .iter()
        .find(|m| m.builtin.is_some() && m.name == module_name)
    else {
        return;
    };
    let module = m.builtin.unwrap() as usize;
    let Some(code) = m.segments.first() else {
        return;
    };
    let Some(arena) = win16.arena.get(&super::ldt::index(code.selector)) else {
        return;
    };
    let base = arena.base;
    let mut patches = Vec::new();
    for (i, api) in MODULES[module].apis.iter().enumerate() {
        if ordinals.contains(&api.ordinal)
            && let Some(offset) = stub_offset(m, i)
        {
            let at = base.wrapping_add(offset as u32);
            if let Some(bytes) = crate::win32::loader::peek(bus, &process.memory, at, STUB as usize)
                && let Some(new) = formerly_missing_stub(module, i, &bytes)
            {
                patches.push((at, new));
            }
        }
    }
    for (at, bytes) in patches {
        process.memory.write(bus, at, &bytes);
    }
}

#[test]
fn old_stubs_pop_pascal_arguments_but_guest_edits_survive() {
    for (name, ordinal, pop) in [
        ("MSVIDEO", 201, 18),
        ("MSVIDEO", 202, 10),
        ("OLE2", 18, 8),
        ("OLE2", 19, 8),
        ("OLE2", 20, 8),
        ("OLE2", 21, 8),
        ("OLE2", 24, 8),
        ("OLE2", 26, 8),
        ("OLE2", 27, 12),
        ("OLE2", 28, 8),
        ("OLE2", 29, 12),
        ("OLE2", 30, 8),
        ("OLE2", 32, 4),
        ("OLE2", 49, 4),
        ("OLE2", 50, 4),
        ("OLE2", 51, 6),
        ("OLE2", 77, 4),
        ("OLE2", 84, 8),
        ("OLE2", 85, 8),
        ("OLE2", 54, 8),
        ("OLE2", 55, 8),
        ("OLE2", 89, 12),
        ("OLE2", 90, 12),
        ("OLE2DISP", 35, 16),
        ("OLE2DISP", 36, 8),
        ("OLE2DISP", 37, 12),
    ] {
        let module = MODULES.iter().position(|m| m.name == name).unwrap();
        let i = MODULES[module]
            .apis
            .iter()
            .position(|a| a.ordinal == ordinal)
            .unwrap();
        let mut old = missing_stub(id(module, i) as usize);
        let new = formerly_missing_stub(module, i, &old).unwrap();
        assert_eq!(&new[TRAP_LEN..], &[0xCA, pop, 0]);
        assert_eq!(formerly_missing_stub(module, i, &new), None);
        old[TRAP_LEN + 1] = 0xCC;
        assert_eq!(formerly_missing_stub(module, i, &old), None);
    }
}

/// Mend Win16 built-in stubs in a state just loaded.
///
/// In a state from before #1599, the stubs for imports nothing has
/// follow KERNEL's own and trap with the ids of their places, which a
/// function appended to KERNEL's table since then has. Each one traps
/// with its id of now instead, from `FIRST_MISSING` on, and stays where
/// it is, since the program's imports point at it. The KERNEL code
/// segment's size, which the state keeps, tells where they start.
///
/// In a state of now, the functions appended to KERNEL's table since it
/// was saved get their stubs in the zeros before `FIRST_MISSING`.
///
/// A stub is rewritten only while it has its older id, and a place
/// filled only while it is zeros, so a state the mended machine saves
/// loads again as it was.
pub(crate) fn mend(
    bus: &mut crate::bus::Bus,
    version: Option<u16>,
) -> crate::savestate::Result<()> {
    let win16 = &bus.win32.win16;
    let Some(kernel) = win16.modules.iter().find(|m| m.builtin == Some(0)) else {
        return Ok(());
    };
    let Some(code) = kernel.segments.first() else {
        return Ok(());
    };
    let first = stubs_in(kernel);
    if code.size % STUB != 0 || first > FIRST_MISSING {
        return Err(crate::savestate::StateError::Invalid(format!(
            "the Win16 KERNEL's code segment is {} bytes long, which no build of \
             KERNEL made",
            code.size
        )));
    }
    let Some(base) = win16
        .arena
        .get(&super::ldt::index(code.selector))
        .map(|a| a.base)
        .filter(|&b| b != 0)
    else {
        return Ok(());
    };
    let pid = win16.pid;
    let Some(index) = bus.win32.processes.iter().position(|p| p.id == pid) else {
        return Ok(());
    };
    let process = std::mem::take(&mut bus.win32.processes[index]);
    mend_pascal_stubs(
        bus,
        &process,
        "OLE2",
        &[18, 19, 21, 24, 26, 27, 28, 29, 30, 32, 49, 50, 51, 54, 55, 77, 84, 85, 89, 90],
    );
    if let Some(version) = version {
        if version < super::icm::SAVED {
            mend_pascal_stubs(bus, &process, "MSVIDEO", &[201, 202]);
        }
        if version < super::ole2::COM_HISTORY_SAVED {
            mend_pascal_stubs(bus, &process, "OLE2", &[20]);
        }
        if version < super::ole2::ACTIVE_OBJECTS_SAVED {
            mend_pascal_stubs(bus, &process, "OLE2DISP", &[35, 36, 37]);
        }
    }
    let at = |slot: usize| base + slot as u32 * STUB;
    let has = |bus: &crate::bus::Bus, slot: usize, bytes: &[u8]| {
        crate::win32::loader::peek(bus, &process.memory, at(slot), STUB as usize)
            .is_some_and(|b| b == bytes)
    };
    if first == FIRST_MISSING {
        for (i, api) in MODULES[0].apis.iter().enumerate() {
            if has(bus, i, &[0; STUB as usize]) {
                process.memory.write(bus, at(i), &stub(id(0, i), api));
            }
        }
    } else {
        let mut mended = 0;
        for k in 0..MISSING {
            if has(bus, first + k, &missing_stub(first + k)) {
                let now = missing_stub(FIRST_MISSING + k);
                process.memory.write(bus, at(first + k), &now);
                mended += 1;
            }
        }
        if mended > 0 {
            bus.log_string(&format!(
                "[W16] KERNEL's image has {first} functions and the missing-import \
                 stubs after them: {mended} of them trap with their ids of now"
            ));
        }
    }
    bus.win32.processes[index] = process;
    Ok(())
}

/// Where 16-bit code 32-bit code called returns to: KERNEL's
/// `CallReturn16`.
pub fn call_return16(cpu: &Cpu) -> u32 {
    stub_address(cpu, 0, "CallReturn16").unwrap_or(0)
}

/// The trap id of KERNEL's `Thunk16`, which the 16-bit slots have.
pub fn thunk16_id() -> u16 {
    let i = MODULES[0]
        .apis
        .iter()
        .position(|a| a.name == "Thunk16")
        .expect("Thunk16");
    id(0, i)
}

/// The address of the stub of the 32-bit function `function` of the
/// built-in DLL `dll` in the running process, whose image of the DLL may
/// be from an older table (`stub_tables::stub_address_in`).
pub fn win32_address(cpu: &Cpu, dll: &str, function: &str) -> Option<u32> {
    address_in(cpu, crate::win32::stubs::find_dll(dll)?, function)
}

/// `win32_address` of the DLL `index` of `stubs::DLLS`.
fn address_in(cpu: &Cpu, index: usize, function: &str) -> Option<u32> {
    let api = crate::win32::stubs::DLLS[index]
        .apis
        .iter()
        .position(|a| a.name == function)?;
    Some(crate::win32::stub_tables::address(cpu, index, api)).filter(|&a| a != 0)
}

/// Read the arguments of a function with the signature `args` from the
/// 16-bit stack, as the caller pushed them: the first at the highest
/// address for Pascal's convention, at the lowest for C's. Each one as it
/// is (the 16:16 pointers too).
pub fn read_args(cpu: &mut Cpu, args: &str, conv: Conv16) -> Vec<u32> {
    let base = cpu.seg_cache(Seg::SS).base;
    let sp = cpu.sp() as u32;
    let sizes: Vec<u32> = args.bytes().map(arg_bytes_of).collect();
    let mut values = vec![0u32; sizes.len()];
    let mut at = sp + 4;
    let order: Vec<usize> = match conv {
        Conv16::Cdecl => (0..sizes.len()).collect(),
        _ => (0..sizes.len()).rev().collect(),
    };
    for i in order {
        let lin = base.wrapping_add(at & 0xFFFF);
        values[i] = if sizes[i] == 4 {
            cpu.bus.guest_read_32(lin)
        } else {
            cpu.bus.guest_read_16(lin) as u32
        };
        at += sizes[i];
    }
    values
}

fn arg_bytes_of(c: u8) -> u32 {
    arg_bytes(std::str::from_utf8(&[c]).unwrap_or("w")) as u32
}

/// Whether a `Run::Win32` argument or return of the kind `c` (`arg_bytes`
/// letters, `ret` ones) is a handle converted between 16 and 32 bits,
/// which may make a new one. The other conversions change nothing but
/// RAM and registers.
pub fn converts_handle(c: u8) -> bool {
    matches!(c, b'i' | b'm' | b'a' | b'n')
}

/// Whether `post_auto` gives 16-bit code a return of the kind `c` as the
/// 32-bit function returned it, in DX:AX: neither a handle converted nor
/// a BOOL made 0 or 1.
pub fn returns_as_is(c: u8) -> bool {
    !converts_handle(c) && c != b'b'
}

/// Run the function the trap with id `id` is the stub of, called by 16-bit
/// code: its far return address on the stack, its arguments above.
pub fn call(cpu: &mut Cpu, id: u16) {
    if let Some(k) = missing_index(id) {
        let name = cpu
            .bus
            .win32
            .win16
            .missing
            .get(k)
            .cloned()
            .unwrap_or_default();
        let what = format!(
            "a call of {}, which the built-in Windows doesn't have yet",
            name
        );
        crate::win32::fatal(cpu, &what, None);
        return;
    }
    let Some((def, api)) = api(id) else {
        crate::win32::fatal(
            cpu,
            &format!("a call of the unknown 16-bit function {:04X}h", id),
            None,
        );
        return;
    };
    cpu.set_eip(cpu.eip().wrapping_add(crate::win32::TRAP_LEN));
    if *cpu.bus.observe.on {
        crate::idle::arguments16(cpu, arg_bytes(api.args) as u32);
    }
    let raw = read_args(cpu, api.args, api.conv);
    if cpu.bus.guest_faulted() {
        return;
    }
    let logs = crate::win32::trace::on(cpu);
    let caller = if logs {
        let base = cpu.seg_cache(Seg::SS).base;
        cpu.bus.guest_read_32(base.wrapping_add(cpu.sp() as u32))
    } else {
        0
    };
    if matches!(api.run, Run::Missing | Run::Data(_)) {
        let what = format!(
            "a call of {}.{}, which the built-in Windows doesn't have yet",
            def.name, api.name
        );
        crate::win32::fatal(cpu, &what, None);
        return;
    }
    let result = match api.run {
        Run::Rust(handler) => {
            let args = convert_plain(cpu, api.args, &raw);
            handler(cpu, &args)
        }
        Run::Win32(dll, function, ret) => {
            let Some(index) = super::task::map_dll(cpu, dll) else {
                crate::win32::fatal(
                    cpu,
                    &format!("{}.{} goes on to {}, which isn't there", def.name, api.name, dll),
                    None,
                );
                return;
            };
            match address_in(cpu, index, function) {
                Some(target) => {
                    auto_thunk(cpu, target, api.args, &raw, ret);
                    // Converting no handle, the stub changes nothing but
                    // RAM, registers and the frame the function's return
                    // takes off again (`thunk::win16_return`): an idle
                    // proof follows it, and the function says for itself
                    // whether it can go on (`idle::pure_call`), as
                    // GetTickCount does for GetCurrentTime.
                    // It reads its arguments and the structures it
                    // copies (`auto_thunk`).
                    if !api.args.bytes().any(converts_handle) {
                        crate::idle::pure_call(cpu, None);
                        crate::idle::reads_arguments(cpu);
                    }
                }
                None => {
                    crate::win32::fatal(
                        cpu,
                        &format!(
                            "{}.{} goes on to {}.{}, which isn't there",
                            def.name, api.name, dll, function
                        ),
                        None,
                    );
                }
            }
            None
        }
        Run::Value(f) => Some(f(cpu) as u32),
        Run::Data(_) | Run::Missing => unreachable!(),
    };
    if !cpu.bus.win32.win16.comm.is_empty() {
        super::comm::service(cpu);
    }
    crate::win32::object::close_files(&mut cpu.bus);
    if cpu.bus.guest_faulted() {
        return;
    }
    if let Some(value) = result {
        cpu.set_ax(value as u16);
        cpu.set_dx((value >> 16) as u16);
    }
    let call = crate::win32::trace::Call {
        kind: crate::win32::trace::Kind::W16,
        caller,
        id: id.into(),
        module: def.name,
        name: api.name,
    };
    if logs && crate::win32::trace::admit(cpu, call) {
        let args: Vec<String> = raw.iter().map(|a| format!("{:X}", a)).collect();
        let result = result.map_or("...".to_string(), |r| format!("{:X}", r));
        cpu.bus.log_string(&format!(
            "[W16] {:04X}:{:04X}: {}.{}({}) = {}",
            caller >> 16,
            caller & 0xFFFF,
            def.name,
            api.name,
            args.join(", "),
            result
        ));
    }
}

/// The arguments for a Rust handler: the pointers flat, handles as they
/// are, signed words widened.
fn convert_plain(cpu: &Cpu, args: &str, raw: &[u32]) -> Vec<u32> {
    args.bytes()
        .zip(raw)
        .map(|(c, &v)| match c {
            b's' => v as u16 as i16 as i32 as u32,
            b'p' | b'R' | b'P' => super::linear(cpu, v),
            b'r' => {
                if v >> 16 == 0 {
                    v
                } else {
                    super::linear(cpu, v)
                }
            }
            _ => v,
        })
        .collect()
}

/// The structures a 32-bit function gets copies of, to write back.
const COPY_RECT: u32 = 1;
const COPY_POINT: u32 = 2;

/// Call the 32-bit function at `target` for a 16-bit function with the
/// signature `args`, called with `raw`.
fn auto_thunk(cpu: &mut Cpu, target: u32, args: &str, raw: &[u32], ret: u8) {
    let copies = args.bytes().filter(|c| matches!(c, b'R' | b'P')).count() as u32;
    let top = thunk::scratch32(cpu, 16 * copies);
    let mut scratch = top;
    let mut data = vec![ret as u32];
    let mut out = Vec::new();
    for (c, &v) in args.bytes().zip(raw) {
        out.push(match c {
            b's' => v as u16 as i16 as i32 as u32,
            b'p' => super::linear(cpu, v),
            b'r' => {
                if v >> 16 == 0 {
                    v
                } else {
                    super::linear(cpu, v)
                }
            }
            b'i' => {
                super::shapes::changed(cpu, v as u16);
                super::handles::icon32(v as u16)
            }
            b'm' => super::handles::menu32(v as u16),
            b'a' => super::handles::accel32(v as u16),
            b'n' => super::handles::instance32(cpu, v as u16),
            b'h' if v as u16 >= 0xFFFE => v as u16 as i16 as i32 as u32,
            b'R' | b'P' => {
                let lin = super::linear(cpu, v);
                if lin == 0 {
                    0
                } else {
                    let words = if c == b'R' { 4 } else { 2 };
                    crate::idle::reads_also(cpu, lin, 2 * words);
                    for k in 0..words {
                        let w = cpu.bus.guest_read_16(lin + 2 * k) as i16 as i32 as u32;
                        cpu.bus.guest_write_32(scratch + 4 * k, w);
                    }
                    data.extend_from_slice(&[
                        if c == b'R' { COPY_RECT } else { COPY_POINT },
                        lin,
                        scratch,
                    ]);
                    let at = scratch;
                    scratch += 16;
                    at
                }
            }
            _ => v,
        });
    }
    let ctx = Context::of(cpu);
    thunk::enter32_at(cpu, ctx, top, target, &out, thunk::POST_AUTO, data);
}

/// An automatic thunk's 32-bit function returned `value`: the copies
/// written back, the value converted as `data[0]` says.
pub fn post_auto(cpu: &mut Cpu, value: u32, data: &[u32], _: &mut Context) -> Option<u32> {
    // Last first: where an output (which comes first, as in IntersectRect)
    // is an input too, the result is what stays.
    for copy in data[1..].as_chunks::<3>().0.iter().rev() {
        let words = if copy[0] == COPY_RECT { 4 } else { 2 };
        crate::idle::reads_also(cpu, copy[2], 4 * words);
        for k in 0..words {
            let v = cpu.bus.guest_read_32(copy[2] + 4 * k);
            cpu.bus.guest_write_16(copy[1] + 2 * k, v as u16);
        }
    }
    Some(match data[0] as u8 {
        b'i' => super::handles::icon16(value) as u32,
        b'm' => super::handles::menu16(value) as u32,
        b'a' => super::handles::accel16(value) as u32,
        b'n' => super::handles::instance16(cpu, value) as u32,
        b'b' => (value != 0) as u32,
        _ => value,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_two_exports_of_a_module_share_an_ordinal_or_a_name() {
        for def in MODULES {
            let exported = def.apis.iter().filter(|a| a.ordinal != 0);
            let mut ordinals = std::collections::HashMap::new();
            let mut names = std::collections::HashMap::new();
            for api in exported {
                if let Some(other) = ordinals.insert(api.ordinal, api.name) {
                    panic!("{}: {} and {} are both #{}", def.name, other, api.name, api.ordinal);
                }
                if names.insert(api.name.to_ascii_uppercase(), api.ordinal).is_some() {
                    panic!("{}: {} is exported twice", def.name, api.name);
                }
            }
        }
    }

    #[test]
    fn names_are_windows_98s() {
        // GetProcAddress finds a name as Windows 98 SE's modules have it:
        // GDI's RECTVISIBLE is #104 and #465 RECTVISIBLE_EHH, and
        // WIN87EM's functions are __WIN87EMINFO and the like.
        let ordinal = |module: &str, name: &str| {
            let def = MODULES[find(module).unwrap()];
            let api = def.apis.iter().find(|a| a.name.eq_ignore_ascii_case(name));
            api.map(|a| a.ordinal)
        };
        assert_eq!(ordinal("GDI", "RECTVISIBLE"), Some(104));
        assert_eq!(ordinal("GDI", "RECTINREGION"), Some(181));
        assert_eq!(ordinal("GDI", "RECTVISIBLE_EHH"), Some(465));
        assert_eq!(ordinal("GDI", "RECTINREGION_EHH"), Some(466));
        assert_eq!(ordinal("WIN87EM", "__WIN87EMINFO"), Some(3));
        assert_eq!(ordinal("WIN87EM", "__WIN87EMRESTORE"), Some(4));
        assert_eq!(ordinal("WIN87EM", "__WIN87EMSAVE"), Some(5));
    }

    /// KERNEL's functions take the ids and places before its missing
    /// stubs, and every module's fit in a module's 400h ids.
    #[test]
    fn kernel_leaves_the_missing_stubs_their_ids() {
        assert!(MODULES[0].apis.len() <= FIRST_MISSING);
        assert!(MODULES.iter().all(|m| m.apis.len() <= 0x400));
        let image = ne::Module::parse(&image(&Cpu::new(".".into()), 0)).unwrap();
        let code = &image.segments[0];
        assert_eq!(code.size() as usize, 0x400 * STUB as usize);
    }
}
