//! The order of the built-in function tables, which saved states depend
//! on.
//!
//! A built-in DLL's function traps with its id: the DLL's place in
//! `stubs::DLLS` and the function's in the DLL's table (`stubs::id`), and
//! its stub sits at that place in the DLL's image. A 16-bit system
//! module's functions are the same with `win16::builtin::MODULES`. A
//! saved state keeps the stubs in memory with their ids, and the program
//! keeps their addresses in its import table and wherever it put what
//! GetProcAddress gave it. An entry put before others moves every later
//! entry to the next id and the next stub, so a state saved before it
//! calls the function in front of the one it was bound to. The tables
//! therefore only grow at their ends: `stub_tables.txt` holds the order
//! each table has had, and `tables_only_grow_at_their_ends` fails on an
//! entry inserted, moved or taken out. It holds the DLLs' variables the
//! same way, with their sizes: programs keep their addresses too, and a
//! variable put before others or grown moves every later one.
//!
//! So a new function, variable, DLL or module goes at the end of its
//! table or list, and this command adds it to `stub_tables.txt`:
//! `RUST_DOS_BLESS_STUB_TABLES=1 cargo test --lib stub_tables`. Without
//! it, the test fails naming each line to add and the line it goes
//! after; on a move, it names the entry to move to the end or to keep.
//! CI runs these tests early in its linux-aarch64 test job, so the
//! failure shows within minutes, and there they also compare the tables
//! with main's `stub_tables.txt`, which finds an entry put into the
//! middle of both ("Function tables only grow at their ends" in
//! docs/builtin-windows-architecture.md).
//!
//! Entries went into the middle of tables before that test was there.
//! Those merged before the W32 section's version 71 (2026-11-15) can't
//! reach a state this rust-dos loads, since it refuses older versions.
//! The ones merged since are in `INSERTED`. A state saved before one of
//! them has an image of the table in an older order, and often a shorter
//! one, since functions were appended after it too. Its program holds
//! addresses in that order, and so does what the older build's Rust left
//! in the state: the system's window classes' procedures, scripts and
//! steps of tasks, return addresses and exception handlers on stacks.
//!
//! So the image keeps its order when the state loads (`mend`): each of
//! its stubs traps with the id its function has now, the functions it
//! lacks get stubs after its code, and the process records the image's
//! order (`OlderImage`). Every address Rust works out for a function of
//! such a DLL follows the image of the running process (`address`), and a
//! process started after the load gets the same image (`shared`): the
//! system's window classes, which all processes share, hold its
//! addresses, as Windows 9x has one image of its system DLLs for all
//! processes. The 16-bit system modules are mended the same way through
//! their entry tables (`win16::builtin::mend_order`).
//!
//! Three entries went in while the test failed on main, and went back to
//! their tables' ends in #3736: MSVCRT's `_getdiskfree` (8d3909ac0),
//! GDI32's `GetCharABCWidthsW` (d30a3f9c8) and USER32's
//! `AttachThreadInput` (a78d00505). No release had them in the middle. A
//! state saved by a build of main between those merges and #3736 has a
//! GDI32 or USER32 image in no order `mend` knows, so its load fails,
//! and its MSVCRT stubs from `_getdrive` on are one entry off.

use super::{Process, TRAP, TRAP_LEN, loader, stubs};
use crate::bus::Bus;
use crate::cpu::Cpu;
use crate::savestate::{Result, StateError};
use std::collections::HashMap;

/// What a table is the table of: a built-in DLL, by its file name, or a
/// 16-bit system module, by its module name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Of {
    Dll(&'static str),
    Module(&'static str),
}

/// Entries one change put into the middle of a table: images made before
/// it don't have them, and have each entry after one of them a place
/// earlier.
struct Inserted {
    of: Of,
    names: &'static [&'static str],
}

/// The entries put into the middle of tables since the W32 section's
/// version 71 (93c3c549, #1143, 2026-11-15 21:45 +0200), in the order
/// main merged them. An image of a table has the table's groups up to
/// some point and none after it.
const INSERTED: &[Inserted] = &[
    // 4606b228 (#1173), 2026-11-16 08:34.
    Inserted {
        of: Of::Dll("KERNEL32.DLL"),
        names: &["LoadModule"],
    },
    // 565d1c81 (#1237), 2026-11-17 00:45.
    Inserted {
        of: Of::Dll("USER32.DLL"),
        names: &[
            "DlgDirListW",
            "DlgDirSelectExW",
            "DlgDirListComboBoxW",
            "DlgDirSelectComboBoxExW",
        ],
    },
    Inserted {
        of: Of::Module("USER"),
        names: &["DlgDirSelectComboBox"],
    },
    // d34ee52d (#1231), 2026-11-17 02:25.
    Inserted {
        of: Of::Dll("USER32.DLL"),
        names: &["DdeQueryConvInfo", "DdemlWndProc"],
    },
    // 236f17e3 (#1497), 2026-11-20 00:09.
    Inserted {
        of: Of::Dll("USER32.DLL"),
        names: &[
            "CloseDesktop",
            "CloseWindowStation",
            "CreateDesktopA",
            "CreateDesktopW",
            "CreateWindowStationA",
            "CreateWindowStationW",
            "EnumDesktopWindows",
            "EnumDesktopsA",
            "EnumDesktopsW",
            "EnumWindowStationsA",
            "EnumWindowStationsW",
            "GetInputDesktop",
            "GetUserObjectInformationW",
            "GetUserObjectSecurity",
            "LockWindowStation",
            "OpenDesktopA",
            "OpenDesktopW",
            "OpenInputDesktop",
            "OpenWindowStationA",
            "OpenWindowStationW",
            "SetProcessWindowStation",
            "SetThreadDesktop",
            "SetUserObjectInformationA",
            "SetUserObjectInformationW",
            "SetUserObjectSecurity",
            "SwitchDesktop",
            "UnlockWindowStation",
        ],
    },
    // 73150cd8 (#1498), 2026-11-20 00:10.
    Inserted {
        of: Of::Dll("USER32.DLL"),
        names: &["ChangeDisplaySettingsExA"],
    },
    // 63e70b5d (#1500), 2026-11-20 00:12.
    Inserted {
        of: Of::Dll("GDI32.DLL"),
        names: &["CreateScalableFontResourceA"],
    },
];

/// Whether `mend` looks at the images of the table `of`: those that
/// had entries put into their middle.
pub(crate) fn mended(of: Of) -> bool {
    INSERTED.iter().any(|e| e.of == of)
}

/// The orders an image of the table `of`, whose entries are `names` now,
/// may have, each as the places in the table now of its entries: the
/// table's own first, then without the last group merged into it, without
/// the last two, and so on.
fn orders(of: Of, names: &[&str]) -> Vec<Vec<usize>> {
    let groups: Vec<&Inserted> = INSERTED.iter().filter(|e| e.of == of).collect();
    (0..=groups.len())
        .rev()
        .map(|kept| {
            let without: Vec<&str> = groups[kept..]
                .iter()
                .flat_map(|g| g.names.iter().copied())
                .collect();
            (0..names.len())
                .filter(|&i| !without.contains(&names[i]))
                .collect()
        })
        .collect()
}

/// What `image_order` reads of an image of a table.
pub(crate) struct Image<'a> {
    pub of: Of,
    /// The table's entries now.
    pub names: &'a [&'static str],
    /// The place of the stub each export points at, by the export's name.
    /// An export that points elsewhere, as one a program hooked by
    /// rewriting it does, isn't in it.
    pub exported: HashMap<Vec<u8>, usize>,
    /// The bytes of the stub at a place.
    pub stub: &'a dyn Fn(usize) -> Option<[u8; 8]>,
    /// The id of a place in the table now, which the stub there traps
    /// with.
    pub id: &'a dyn Fn(usize) -> u32,
    /// Whether the function at a place in the table now is code its stub
    /// jumps to (`stubs::Conv::Code`).
    pub code: &'a dyn Fn(usize) -> bool,
}

/// The image's order: the place in the table now of the function of each
/// of its stubs, as many as it has. None when no order the table had puts
/// its exports where they are.
pub(crate) fn image_order(image: &Image) -> Option<Vec<usize>> {
    let mut order = orders(image.of, image.names)
        .into_iter()
        .find(|order| fits(image, order))?;
    // It has the stubs up to its last export, and those after it that
    // are stubs of the order's functions: the functions appended after
    // the image was made, and those not exported, aren't in it.
    let exported = |(p, &api): (usize, &usize)| {
        let name = image.names[api].as_bytes();
        (!(image.code)(api) && image.exported.get(name) == Some(&p)).then_some(p + 1)
    };
    let mut len = order
        .iter()
        .enumerate()
        .filter_map(exported)
        .max()
        .unwrap_or(0);
    while len < order.len() && is_stub_of(image, len, order[len]) {
        len += 1;
    }
    order.truncate(len);
    Some(order)
}

/// Whether the image's exports are where `order` has their functions, and
/// it exports none `order` lacks. The export of a function given as code
/// points at its code, which follows the image's stubs: in an image with
/// fewer stubs than the table has now, that is where a later stub would
/// be now, so it says nothing of the order.
fn fits(image: &Image, order: &[usize]) -> bool {
    let mut place = vec![None; image.names.len()];
    for (p, &api) in order.iter().enumerate() {
        place[api] = Some(p);
    }
    image.names.iter().enumerate().all(|(api, name)| {
        (image.code)(api)
            || image
                .exported
                .get(name.as_bytes())
                .is_none_or(|&at| place[api] == Some(at))
    })
}

/// Whether the image's stub at place `p` is that of the function `api`
/// of the table now: a trap with the place's id, as the build that made
/// the image wrote it, or with the function's, as `mend` leaves it; or a
/// jump to the function's code.
fn is_stub_of(image: &Image, p: usize, api: usize) -> bool {
    match (image.stub)(p) {
        Some(b) if b[0] == 0xFE && b[1] == TRAP => {
            let id = super::trap_id([b[2], b[3], b[4]]);
            id == (image.id)(p) || id == (image.id)(api)
        }
        Some(b) if b[0] == 0xE9 => (image.code)(api),
        _ => false,
    }
}

/// Whether `mend` rewrites the stub that starts with `bytes`, at a place
/// whose id is `then`, of a function whose id is `now`: a trap with the
/// place's id that isn't the function's, as the build that made the image
/// wrote it. One `mend` rewrote already traps with `now`.
pub(crate) fn rewrites(bytes: &[u8], then: u32, now: u32) -> bool {
    then != now && bytes.get(..TRAP_LEN as usize) == Some(&super::trap(then)[..])
}

/// A process's image of a built-in DLL made from an older table, which
/// keeps that table's order (`mend`).
#[derive(Clone, Debug, Default)]
pub(crate) struct OlderImage {
    dll: usize,
    /// The address of the stub of each function of the table now, by its
    /// place there: None when the image has none for it.
    stubs: Vec<Option<u32>>,
}

/// An older image a state that was loaded had, which processes started
/// since get too: its bytes as the load left them.
#[derive(Clone, Debug, Default)]
pub(crate) struct SharedImage {
    older: OlderImage,
    bytes: Vec<u8>,
}

/// The address of the stub of function `api` of the built-in DLL `dll` in
/// `process`: where `stubs::stub_address` puts it, or where the process's
/// older image has it. None when that image has none for it.
pub(crate) fn stub_address_in(process: &Process, dll: usize, api: usize) -> Option<u32> {
    stub_in(process.older_images.iter(), dll, api)
}

fn stub_in<'a>(
    mut images: impl Iterator<Item = &'a OlderImage>,
    dll: usize,
    api: usize,
) -> Option<u32> {
    match images.find(|o| o.dll == dll) {
        Some(older) => older.stubs.get(api).copied().flatten(),
        None => Some(stubs::stub_address(dll, api)),
    }
}

/// The stub of the function `wanted` of the built-in DLL at `base` in the
/// process's older image of it, which lacks the function and so doesn't
/// export it: `mend` gave it a stub after the image's code, and a program
/// bound or a GetProcAddress made after the load gets that, as it would
/// get the function of the image of the table now. None when the process
/// has no older image of that DLL or no stub for the function in it, and
/// for a function the running version of Windows doesn't export.
pub(super) fn lacking_export(
    bus: &Bus,
    process: &Process,
    base: u32,
    wanted: &loader::Wanted,
) -> Option<u32> {
    let d = stubs::DLLS.iter().position(|dll| dll.base == base)?;
    let older = process.older_images.iter().find(|o| o.dll == d)?;
    let dll = stubs::DLLS[d];
    let api = dll.apis.iter().position(|a| {
        a.ordinal != 0
            && match wanted {
                loader::Wanted::Name(name) => a.name == name,
                loader::Wanted::Ordinal(ordinal) => a.ordinal == *ordinal,
            }
    })?;
    if !super::version::exports(bus.win32.os, dll.name, dll.apis[api].name) {
        return None;
    }
    older.stubs.get(api).copied().flatten()
}

/// The address of the stub of function `api` of the built-in DLL `dll`,
/// for Rust to call or to give the program: in the running process's
/// image, or, with no process running, in the image a process gets (both
/// are those of the state that was loaded, if it had an older one). 0
/// when that image has no stub for it, which a call faults on.
pub(crate) fn address(cpu: &Cpu, dll: usize, api: usize) -> u32 {
    match super::running(cpu) {
        Some(process) => {
            let first = stub_address_in(process, dll, api).unwrap_or(0);
            export_in(&cpu.bus, process, dll, api, first).unwrap_or(first)
        }
        None => address_for_new(&cpu.bus, dll, api),
    }
}

/// The stub that the export of function `api` of the built-in DLL `dll`
/// points at in `process`, where that isn't the one at `first`, in the
/// first section (`stubs::exported_stub`). Rust calls the exported one, so
/// that a call goes through what a program wrote over it to hook the
/// function. None for a function without one: one not exported, one given
/// as code, or one in an image from before the exports had stubs of their
/// own or before the function was added.
fn export_in(bus: &Bus, process: &Process, dll: usize, api: usize, first: u32) -> Option<u32> {
    let d = stubs::DLLS[dll];
    let at = stubs::exported_stub(d, first)?;
    let function = &d.apis[api];
    if function.ordinal == 0 || !function.conv.is_trap() {
        return None;
    }
    let module = process.modules.iter().find(|m| m.base == d.base)?;
    let inside = (d.base..d.base + module.size).contains(&at);
    let there = inside && loader::peek(bus, &process.memory, at, 1)? != [0];
    there.then_some(at)
}

/// The address of the stub of function `api` of the built-in DLL `dll` in
/// the image a process started now gets (`shared`). 0 when that image has
/// no stub for it.
pub(crate) fn address_for_new(bus: &Bus, dll: usize, api: usize) -> u32 {
    let shared = bus.win32.older_images.iter().map(|s| &s.older);
    stub_in(shared, dll, api).unwrap_or(0)
}

/// The address of the stub of function `api` of the built-in DLL `dll`,
/// one of the system's own stubs, which Rust works out where no process
/// is at hand. The place is before every place an entry went into the
/// table, so every image of it, older or not, has the stub there.
pub(crate) fn fixed_address(dll: usize, api: usize) -> u32 {
    debug_assert!(
        api < first_inserted(dll),
        "{} has an entry inserted before {api}",
        stubs::DLLS[dll].name
    );
    stubs::stub_address(dll, api)
}

/// The first place in the table of the built-in DLL `dll` that an entry of
/// `INSERTED` went into: where older images start to differ.
fn first_inserted(dll: usize) -> usize {
    let d = stubs::DLLS[dll];
    INSERTED
        .iter()
        .filter(|e| e.of == Of::Dll(d.name))
        .flat_map(|e| e.names)
        .filter_map(|name| d.apis.iter().position(|a| a.name == *name))
        .min()
        .unwrap_or(d.apis.len())
}

/// The older image of the built-in DLL `dll` a process that maps it gets
/// in place of the one `stubs::image` builds, if the state that was loaded
/// had one: its bytes.
pub(crate) fn shared(bus: &Bus, dll: usize) -> Option<&[u8]> {
    let shared = bus.win32.older_images.iter().find(|s| s.older.dll == dll)?;
    Some(&shared.bytes)
}

/// The process's image of the built-in DLL `dll` was written again
/// (`loader::attach_builtin`), from the shared older image if there is one
/// (`shared`), else from the table as it is now.
pub(crate) fn attached(bus: &Bus, process: &mut Process, dll: usize) {
    process.older_images.retain(|o| o.dll != dll);
    if let Some(shared) = bus.win32.older_images.iter().find(|s| s.older.dll == dll) {
        process.older_images.push(shared.older.clone());
    }
}

/// Mend the images of the built-in DLLs and 16-bit system modules that a
/// state just loaded has from before an entry of `INSERTED`, or from
/// before functions were appended to their tables: each stub of such an
/// image traps with the id its function has now, and the image gets stubs
/// for the functions it lacks after its code. The DLLs that
/// `stubs::legacy_layouts` lists keep their legacy vtables before the
/// appended code. An image whose stubs are where no table had them fails
/// the load, where it would call other functions than its program was
/// bound to.
pub(crate) fn mend(bus: &mut Bus, w32_version: Option<u16>) -> Result<()> {
    bus.win32.older_images.clear();
    for i in 0..bus.win32.processes.len() {
        let mut process = std::mem::take(&mut bus.win32.processes[i]);
        let mended = mend_process(bus, &mut process, w32_version);
        bus.win32.processes[i] = process;
        mended?;
    }
    crate::win16::builtin::mend_order(bus)
}

/// Add the sections it lacks to a mapped D3DRM image of three or four:
/// the viewports' and the mesh builders'. Earlier versions have different
/// .text and .data sizes. Preserve their section records, exports, hooks
/// and live variables.
fn mend_d3drm(
    bus: &mut Bus,
    process: &mut Process,
    image: &rust_dos_pe::Image,
    size: u32,
) -> Option<()> {
    let base = image.headers.image_base;
    let memory = &mut process.memory;
    let bytes = loader::peek(bus, memory, base, 0x1000)?;
    let old = rust_dos_pe::Headers::parse(&bytes).ok()?;
    let pe = image.u32_at(0x3c).ok()?;
    let opt = pe + 24;
    let optional = image.u16_at(pe + 20).ok()?;
    let table = opt + u32::from(optional);
    let has = match size {
        stubs::RM_TEXT2 => 3,
        stubs::RM_TEXT3 => 4,
        _ => return None,
    };
    let sections = image.headers.sections.get(has..)?;
    let extra = table as usize + has * 40;
    let records = extra..extra + sections.len() * 40;
    if old.size_of_image != size
        || old.image_base != base
        || old.sections.len() != has
        || bytes[0x3c..0x40] != image.data[0x3c..0x40]
        || bytes[pe as usize + 20..pe as usize + 22] != optional.to_le_bytes()
        || old.sections.iter().zip(&image.headers.sections).any(|(a, b)| {
            a.name != b.name || a.rva != b.rva || a.mapped_size() > 0x1000
        })
        || bytes.get(records.clone())?.iter().any(|&b| b != 0)
    {
        return None;
    }
    let more = sections.iter().map(|s| s.raw_size).sum();
    let code_size = loader::peek_32(bus, memory, base + opt + 4)?.checked_add(more)?;
    loader::extend_d3drm(bus, memory, &mut process.stub_pages, base, &image.data)?;
    memory.write(bus, base + extra as u32, &image.data[records])?;
    let count = image.headers.sections.len() as u16;
    memory.write(bus, base + pe + 6, &count.to_le_bytes())?;
    memory.write_32(bus, base + opt + 4, code_size)?;
    memory.write_32(bus, base + opt + 56, image.headers.size_of_image)?;
    process.modules.iter_mut().find(|m| m.base == base)?.size = image.headers.size_of_image;
    Some(())
}

fn mend_process(bus: &mut Bus, process: &mut Process, w32_version: Option<u16>) -> Result<()> {
    process.older_images.clear();
    for (d, dll) in stubs::DLLS.iter().enumerate() {
        let module = process
            .modules
            .iter()
            .find(|m| m.base == dll.base && m.flags & loader::BUILTIN != 0);
        let Some(size) = module.map(|m| m.size) else {
            continue;
        };
        if dll.name == "D3DRM.DLL" && size <= stubs::RM_TEXT3 {
            let image = stubs::image(d, bus.win32.os);
            mend_d3drm(bus, process, &image, size)
                .ok_or_else(|| StateError::Invalid("cannot extend D3DRM image".into()))?;
        }
        if dll.name == "MFC42.DLL" {
            mend_mfc42_callbacks(bus, process, d)?;
        }
        if dll.name == "DSOUND.DLL" {
            let since = super::dsound::DIRECTSOUND8_SAVED;
            mend_appended_code(bus, process, d, w32_version, since)?;
        }
        if dll.name == "DMUSIC.DLL" {
            let since = super::dmusic::EFFECTS_SAVED;
            mend_appended_code(bus, process, d, w32_version, since)?;
        }
        if dll.name == "SHELL32.DLL" {
            let since = super::shell32::SHORTCUT_SAVED;
            mend_appended_code(bus, process, d, w32_version, since)?;
        }
        if matches!(
            dll.name,
            "OLE32.DLL"
                | "D3DRM.DLL"
                | "AVIFIL32.DLL"
                | "DPNET.DLL"
                | "DINPUT.DLL"
                | "DPLAYX.DLL"
                | "RPCRT4.DLL"
                | "QUARTZ.DLL"
                | "AMSTREAM.DLL"
                | "RICHED32.DLL"
                | "RICHED20.DLL"
                | "OLEAUT32.DLL"
        ) {
            mend_extra_tables(bus, process, d);
        }
        if !mended(Of::Dll(dll.name)) {
            continue;
        }
        let names: Vec<&'static str> = dll.apis.iter().map(|a| a.name).collect();
        let order = {
            let (bus, memory) = (&*bus, &process.memory);
            let stub = |p: usize| {
                let bytes = loader::peek(bus, memory, stubs::stub_address(d, p), 8)?;
                bytes.try_into().ok()
            };
            image_order(&Image {
                of: Of::Dll(dll.name),
                names: &names,
                exported: exported(bus, memory, d),
                stub: &stub,
                id: &|api| stubs::id(d, api),
                code: &|api| !dll.apis[api].conv.is_trap(),
            })
        };
        let Some(order) = order else {
            return Err(StateError::Invalid(format!(
                "{}'s image in {} has its functions in an order this rust-dos doesn't \
                 know, and its stubs would call other functions than the program's",
                dll.name, process.name
            )));
        };
        if order.len() == dll.apis.len() {
            continue;
        }
        let older = OlderImage {
            dll: d,
            stubs: mend_image(bus, process, d, &order),
        };
        if !bus.win32.older_images.iter().any(|s| s.older.dll == d)
            && let Some(mut bytes) = loader::peek(bus, &process.memory, dll.base, size as usize)
        {
            unpatched(&mut bytes, d, &older);
            bus.win32.older_images.push(SharedImage {
                older: older.clone(),
                bytes,
            });
        }
        process.older_images.push(older);
    }
    Ok(())
}

/// A built-in DLL's appended stubs and vtables fit in the original code
/// page. Leave all existing code, including guest hooks, in place. An
/// image saved before the W32 version `since`, whose code ends where the
/// appended code starts (or before it, for SHELL32), gets that code
/// written there.
fn mend_appended_code(
    bus: &mut Bus,
    process: &mut Process,
    d: usize,
    w32_version: Option<u16>,
    since: u16,
) -> Result<()> {
    let dll = stubs::DLLS[d];
    let (at, code) = stubs::appended_code(d).expect("a DLL with appended code");
    let invalid = || {
        StateError::Invalid(format!(
            "cannot fit {}'s appended code in its saved image",
            dll.name
        ))
    };
    let (free, end) = free_space(bus, &process.memory, dll.base).ok_or_else(invalid)?;
    if free >= at + code.len() as u32 {
        // A full image already exports both sets of functions.
        return Ok(());
    }
    let older = w32_version.is_none_or(|v| v < since);
    // An older image can end before `at`: SHELL32's from before #3048,
    // which appended Control_RunDLL and DisplayDialogProc, has 104 stubs,
    // and its vtables are where those two have their stubs now. Such a
    // state loaded before SHELL32 took a legacy layout, so it still does.
    // Zeros fill the gap, and the image keeps its length in the states
    // saved after it. DSOUND's and DMUSIC's shorter images fail, as on
    // main.
    let shorter = dll.name == "SHELL32.DLL";
    if free > at || (free < at && !shorter) || at + code.len() as u32 > end {
        return Err(invalid());
    }
    let gap = (at - free) as usize;
    if older || gap > 0 {
        let len = gap + code.len();
        let bytes = loader::peek(bus, &process.memory, free, len).ok_or_else(invalid)?;
        let (zeros, bytes) = bytes.split_at(gap);
        if zeros.iter().any(|&b| b != 0) {
            return Err(invalid());
        }
        if older && bytes != code.as_slice() {
            if bytes.iter().any(|&b| b != 0) {
                return Err(invalid());
            }
            process.memory.write(bus, at, &code).ok_or_else(invalid)?;
        }
    }
    remember_appended_exports(process, d);
    Ok(())
}

/// Constructors in an older MFC42 image can install callbacks
/// added after that image was built. The DLL has only ordinary
/// stubs in .text and no trailing vtables. Fill the unused slots
/// in that page without touching hooks or adding exports to the
/// old image (which also lacks the new data objects).
fn mend_mfc42_callbacks(bus: &mut Bus, process: &mut Process, d: usize) -> Result<()> {
    let dll = stubs::DLLS[d];
    let invalid = || StateError::Invalid("no room for MFC42 callbacks".into());
    let (free, end) = free_space(bus, &process.memory, dll.base).ok_or_else(invalid)?;
    for (i, api) in dll.apis.iter().enumerate() {
        let at = stubs::stub_address(d, i);
        if at < free {
            continue;
        }
        if at + stubs::STUB > end {
            return Err(invalid());
        }
        let code = stubs::stub(stubs::id(d, i), api.args, api.conv);
        let bytes = loader::peek(bus, &process.memory, at, code.len()).ok_or_else(invalid)?;
        if bytes.iter().all(|&b| b == 0) {
            process.memory.write(bus, at, &code).ok_or_else(invalid)?;
        }
    }
    Ok(())
}

/// Give a saved OLE32, D3DRM, AVIFIL32, DPNET, DINPUT, DPLAYX, RPCRT4,
/// QUARTZ, AMSTREAM, RICHED32, RICHED20 or OLEAUT32 image its appended
/// stubs and vtables. Leave an earlier code layout alone. A later load
/// of a mended image has the same section size, so leave a stub's bytes
/// if already set. The code is written a stub's length at a time, the
/// last piece shorter where a vtable's length isn't a multiple of it
/// (IOleAdviseHolder's nine methods take 36 bytes).
fn mend_extra_tables(bus: &mut Bus, process: &mut Process, d: usize) {
    let dll = stubs::DLLS[d];
    let Some((free, end)) = free_space(bus, &process.memory, dll.base) else {
        return;
    };
    if dll.name == "D3DRM.DLL" {
        // Images with viewports or mesh builders already have those
        // sections. Only fill their unused suffix at a known layout
        // boundary. No exports were added there, so leave the export
        // lookup alone.
        for (i, name, rva) in [(3, ".text2", stubs::RM_TEXT2), (4, ".text3", stubs::RM_TEXT3)] {
            if let Some((tail, limit)) = section_tail(bus, process, dll.base, i, name, rva) {
                fill_extra_tables(bus, process, d, tail, limit);
            }
        }
    }
    if fill_extra_tables(bus, process, d, free, end) {
        remember_appended_exports(process, d);
    }
}

/// The unused rest of the page of a D3DRM image's section `i` of code, which
/// is `name` at `rva`.
fn section_tail(
    bus: &Bus,
    process: &Process,
    base: u32,
    i: usize,
    name: &str,
    rva: u32,
) -> Option<(u32, u32)> {
    let bytes = loader::peek(bus, &process.memory, base, 0x1000)?;
    let headers = rust_dos_pe::Headers::parse(&bytes).ok()?;
    let section = headers.sections.get(i)?;
    if section.name != name
        || section.rva != rva
        || section.mapped_size() > 0x1000
        || section.writable()
        || section.characteristics & rust_dos_pe::SCN_EXECUTE == 0
    {
        return None;
    }
    let at = base + rva;
    let used = section.mapped_size().next_multiple_of(stubs::STUB);
    (used != 0 && used < 0x1000).then_some((at + used, at + 0x1000))
}

fn fill_extra_tables(bus: &mut Bus, process: &mut Process, d: usize, free: u32, end: u32) -> bool {
    let Some(code) = stubs::appended_at(d, free) else {
        return false;
    };
    if free + code.len() as u32 > end {
        return false;
    }
    for (i, stub) in code.chunks(stubs::STUB as usize).enumerate() {
        let at = free + i as u32 * stubs::STUB;
        let Some(bytes) = loader::peek(bus, &process.memory, at, stub.len()) else {
            return false;
        };
        if bytes.iter().all(|&b| b == 0) && process.memory.write(bus, at, stub).is_none() {
            return false;
        }
    }
    true
}

/// A mended image still has its original export table. Look up the
/// missing exports through their new stubs.
fn remember_appended_exports(process: &mut Process, d: usize) {
    process.older_images.push(OlderImage {
        dll: d,
        stubs: (0..stubs::DLLS[d].apis.len())
            .map(|api| Some(stubs::stub_address(d, api)))
            .collect(),
    });
}

/// Give each function of the copy `bytes` of an older image of the
/// built-in DLL `d` that traps the stub the image builder writes for it,
/// with its id now. The copy is of a process's image, whose program may
/// have hooked functions by writing jumps over their stubs: a process
/// started later would jump into memory it doesn't have, where on main it
/// gets an image of its own, as the builder made it.
fn unpatched(bytes: &mut [u8], d: usize, older: &OlderImage) {
    let dll = stubs::DLLS[d];
    for (api, function) in dll.apis.iter().enumerate() {
        let Some(at) = older.stubs.get(api).copied().flatten() else {
            continue;
        };
        // And the stub its export points at, in an image that has those
        // (`stubs::exported_stub`). One from before that ends where they
        // start.
        let both = [Some(at), stubs::exported_stub(dll, at)];
        for at in both.into_iter().flatten() {
            let at = (at - dll.base) as usize;
            if function.conv.is_trap()
                && let Some(stub) = bytes.get_mut(at..at + stubs::STUB as usize)
            {
                let id = stubs::id(d, api);
                stub.copy_from_slice(&stubs::stub(id, function.args, function.conv));
            }
        }
    }
}

/// The place of the stub each export of the image of the built-in DLL `d`
/// points at, by the export's name: one of the stubs in the first section,
/// or of those the exports have of their own (`stubs::exported_stub`),
/// which are in the same order.
fn exported(bus: &Bus, memory: &super::memory::Memory, d: usize) -> HashMap<Vec<u8>, usize> {
    let dll = stubs::DLLS[d];
    let first = stubs::stub_address(d, 0);
    let len = stubs::stub_address(d, dll.apis.len()) - first;
    let starts = [Some(first), stubs::exported_stub(dll, first)];
    let place = |at: u32| {
        let mut offsets = starts.iter().flatten().map(|&start| at.wrapping_sub(start));
        let offset = offsets.find(|&offset| offset < len)?;
        offset
            .is_multiple_of(stubs::STUB)
            .then_some((offset / stubs::STUB) as usize)
    };
    loader::exports(bus, memory, dll.base)
        .into_iter()
        .filter_map(|(name, at)| Some((name, place(at)?)))
        .collect()
}

/// Mend the process's image of the DLL `d`, whose stubs are those of the
/// functions `order` (places in the table now): the address of each
/// function's stub in it.
fn mend_image(bus: &mut Bus, process: &Process, d: usize, order: &[usize]) -> Vec<Option<u32>> {
    let dll = stubs::DLLS[d];
    let mut found = vec![None; dll.apis.len()];
    for (p, &api) in order.iter().enumerate() {
        let at = stubs::stub_address(d, p);
        // And the stub its export points at, in an image that has those.
        let both = [Some(at), stubs::exported_stub(dll, at)];
        for at in both.into_iter().flatten() {
            if let Some(bytes) = loader::peek(bus, &process.memory, at, TRAP_LEN as usize)
                && rewrites(&bytes, stubs::id(d, p), stubs::id(d, api))
            {
                let trap = super::trap(stubs::id(d, api));
                process.memory.write(bus, at + 2, &trap[2..]);
            }
        }
        found[api] = Some(at);
    }
    // The functions it lacks: stubs after its code, in the rest of the
    // code section's last page, where nothing else is. A function given
    // as code is never lacking (`no_image_lacks_a_function_given_as_code`).
    let Some((mut at, end)) = free_space(bus, &process.memory, dll.base) else {
        return found;
    };
    for (api, function) in dll.apis.iter().enumerate() {
        if found[api].is_some() || !function.conv.is_trap() {
            continue;
        }
        if at + stubs::STUB > end {
            break;
        }
        let stub = stubs::stub(stubs::id(d, api), function.args, function.conv);
        match loader::peek(bus, &process.memory, at, stubs::STUB as usize) {
            Some(bytes) if bytes == stub => found[api] = Some(at),
            Some(bytes) if bytes.iter().all(|&b| b == 0) => {
                process.memory.write(bus, at, &stub);
                found[api] = Some(at);
            }
            _ => {}
        }
        at += stubs::STUB;
    }
    found
}

/// Where the code in the first section of the image at `base`, the one
/// with the stubs, ends, and where the section's last page does.
fn free_space(bus: &Bus, memory: &super::memory::Memory, base: u32) -> Option<(u32, u32)> {
    let header = base.wrapping_add(loader::peek_32(bus, memory, base + 0x3C)?);
    let optional = loader::peek(bus, memory, header + 20, 2)?;
    let section = header + 24 + u16::from_le_bytes([optional[0], optional[1]]) as u32;
    let size = loader::peek_32(bus, memory, section + 8)?;
    let start = base + loader::peek_32(bus, memory, section + 12)?;
    Some((
        start + size.next_multiple_of(stubs::STUB),
        start + size.next_multiple_of(0x1000),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::win16::builtin::MODULES;
    use std::path::PathBuf;

    #[test]
    fn old_mfc42_image_gets_new_dialog_callback_stubs_without_moving_hooks() {
        // Original table through CDataExchange_Fail.
        let d = stubs::find_dll("MFC42.DLL").unwrap();
        let first = 0x1000 + 29 * stubs::STUB as usize;
        let end = 0x1000 + stubs::DLLS[d].apis.len() * stubs::STUB as usize;
        check_appended_image(d, first, end, false);
    }

    /// A program's vtable from an older state holds the stub that reports
    /// a missing function. SelDisp.exe's list box has #4401 there, which
    /// a color message now calls.
    #[test]
    fn a_function_added_since_the_state_runs_instead_of_ending_the_program() {
        let d = stubs::find_dll("MFC42.DLL").unwrap();
        let first = 0x1000 + 29 * stubs::STUB as usize;
        let end = 0x1000 + stubs::DLLS[d].apis.len() * stubs::STUB as usize;
        let (mut cpu, mut process) = check_appended_image(d, first, end, false);
        process.missing.push(("MFC42.DLL".into(), "#4401".into()));
        cpu.bus.win32.processes.push(process);
        cpu.bus.win32.running = cpu.bus.win32.processes.len() - 1;
        let apis = stubs::DLLS[d].apis;
        let i = apis.iter().position(|a| a.ordinal == 4401).unwrap();
        cpu.set_eip(0x1234);
        super::super::missing(&mut cpu, 0);
        assert_eq!(cpu.eip(), stubs::stub_address(d, i));
    }

    #[test]
    fn d3drm_only_version_three_pops_the_surface_flags_word() {
        use super::super::version::WindowsVersion;

        let d = stubs::find_dll("D3DRM.DLL").unwrap();
        let base = stubs::DLLS[d].base;
        let image = stubs::image(d, WindowsVersion::Win98Se);
        // See fixtures/probe-d3drm-identity/surf.c for slot 15.
        for (i, bytes) in [20, 20, 24].into_iter().enumerate() {
            let at = (stubs::vtable_address(d, i) - base) as usize + 15 * 4;
            let address = u32::from_le_bytes(image.data[at..at + 4].try_into().unwrap());
            let ret = (address - base) as usize + 5;
            assert_eq!(image.data[ret..ret + 3], [0xc2, bytes, 0]);
        }
    }

    #[test]
    fn old_d3drm_layouts_keep_their_addresses_and_gain_device_tables() {
        let d = stubs::find_dll("D3DRM.DLL").unwrap();
        let base = stubs::DLLS[d].base;
        let original = base + 0x1000 + 56 * stubs::STUB;
        assert_eq!(stubs::vtable_address(d, 0), original);
        let first = (original - base) as usize + 35 * 4;
        let second = 0x1000 + 56 * 8 + 144 + 8 * 8;
        assert_eq!(stubs::vtable_address(d, 1) - base, second);
        assert_eq!(stubs::vtable_address(d, 2) - base, second + 36 * 4);
        let frames = (stubs::vtable_address(d, 7) - base) as usize + 3 * 4;
        let end = (stubs::vtable_address(d, 13) - base) as usize + 3 * 4;
        assert_eq!(end, 0x1000 + 3788);
        assert_eq!(stubs::stub_address(d, 215), base + 0x4000);
        assert_eq!(stubs::var_address(d, 4), base + 0x2020);
        let current = stubs::image(d, super::super::version::WindowsVersion::Win98Se);
        let sections = &current.headers.sections;
        assert_eq!(sections[1].rva, 0x2000);
        assert!(sections[1].writable());
        assert_eq!(sections[1].characteristics & rust_dos_pe::SCN_EXECUTE, 0);
        assert_eq!(sections[2].rva, 0x3000);
        assert_eq!(sections[3].rva, 0x4000);
        assert!(!sections[3].writable());
        assert_ne!(sections[3].characteristics & rust_dos_pe::SCN_EXECUTE, 0);
        assert_eq!(&current.data[0x2020..0x2024], &[0; 4]);
        check_appended_image(d, end, end, false);
        check_appended_image(d, frames, end, false);
        check_appended_image(d, second as usize + 77 * 4, end, false);
        check_appended_image(d, first, end, false);
        // The image of 1.11.0, which has no mesh builders.
        assert_eq!(stubs::stub_address(d, 385), base + 0x5000);
        assert_eq!(sections[3].mapped_size(), 2904);
        check_appended_image(d, end, end, true);
    }

    #[test]
    fn mapped_viewport_page_gains_light_tables_without_replacing_hooks() {
        use super::super::memory::{PAGE_EXECUTE_READ, protection};

        let d = stubs::find_dll("D3DRM.DLL").unwrap();
        let base = stubs::DLLS[d].base;
        let (mut cpu, mut process) = check_appended_image(d, 0x1000 + 3788, 0x1000 + 3788, false);
        let image = stubs::image(d, cpu.bus.win32.os);
        let pe = image.u32_at(0x3c).unwrap();
        let table = pe + 24 + u32::from(image.u16_at(pe + 20).unwrap());
        let page = base + 0x4000;
        // The previous page held 42 methods and four tables of 39, 41,
        // 12 and 3 pointers. The next stub starts at the aligned end.
        let old = 42 * 8 + (39 + 41 + 12 + 3) * 4;
        let tail = page + 720;
        assert_eq!(stubs::vtable_address(d, 14), page + 42 * 8);
        assert_eq!(stubs::stub_address(d, 257), tail);
        let expected = loader::peek(&cpu.bus, &process.memory, tail, 4096 - 720).unwrap();
        let memory = &process.memory;
        memory
            .write_32(&mut cpu.bus, base + table + 3 * 40 + 8, old)
            .unwrap();
        memory.write(&mut cpu.bus, tail, &[0; 4096 - 720]).unwrap();
        memory.write(&mut cpu.bus, page, &[0xcc]).unwrap();
        let before = loader::peek(&cpu.bus, memory, page, 720).unwrap();
        for _ in 0..2 {
            mend_process(&mut cpu.bus, &mut process, None).unwrap();
            let memory = &process.memory;
            assert_eq!(loader::peek(&cpu.bus, memory, page, 720).unwrap(), before);
            assert_eq!(loader::peek(&cpu.bus, memory, tail, 4096 - 720).unwrap(), expected);
            let entry = memory.entry(&cpu.bus, page).unwrap();
            assert_eq!(protection(entry), Some(PAGE_EXECUTE_READ));
            let light = stubs::vtable_address(d, 18);
            assert_eq!(loader::peek_32(&cpu.bus, memory, light), Some(tail));
        }
    }

    /// The mesh builders of a state saved before user visuals point at the
    /// vtables behind the 459th stub.
    #[test]
    fn mapped_builder_page_gains_user_visuals_and_keeps_its_tables() {
        let d = stubs::find_dll("D3DRM.DLL").unwrap();
        let page = stubs::DLLS[d].base + stubs::RM_TEXT3;
        // 74 methods, and then the first vtable.
        assert_eq!(stubs::vtable_address(d, 39), page + 74 * stubs::STUB);
        let tail = stubs::stub_address(d, 459);
        assert!(tail > stubs::vtable_address(d, 43));
        let (cpu, process) = check_builder_page(d, tail);
        let user = stubs::vtable_address(d, 44);
        assert_eq!(loader::peek_32(&cpu.bus, &process.memory, user), Some(tail));
    }

    /// The image of 1.11.2 ends behind the vtables of the faces. The array
    /// that GetFaces gives has its vtable there.
    #[test]
    fn mapped_builder_page_gains_the_array_of_faces() {
        let d = stubs::find_dll("D3DRM.DLL").unwrap();
        let page = stubs::DLLS[d].base + stubs::RM_TEXT3;
        let array = stubs::vtable_address(d, 51);
        // Where that image ends, which later tables can't move.
        assert_eq!(array, page + 0x820);
        let (cpu, process) = check_builder_page(d, array);
        let frames = stubs::vtable_address(d, 21);
        let [query, frames] =
            [array, frames].map(|at| loader::peek_32(&cpu.bus, &process.memory, at));
        assert!(query.is_some_and(|query| query != 0));
        assert_eq!(query, frames);
    }

    /// Mend a D3DRM image whose third page of code ends at `tail`, and look
    /// at what that page has then.
    fn check_builder_page(d: usize, tail: u32) -> (Box<Cpu>, Process) {
        let base = stubs::DLLS[d].base;
        let (mut cpu, mut process) = check_appended_image(d, 0x1000 + 3788, 0x1000 + 3788, false);
        let image = stubs::image(d, cpu.bus.win32.os);
        let pe = image.u32_at(0x3c).unwrap();
        let table = pe + 24 + u32::from(image.u16_at(pe + 20).unwrap());
        let page = base + stubs::RM_TEXT3;
        let rest = (page + 0x1000 - tail) as usize;
        let expected = loader::peek(&cpu.bus, &process.memory, tail, rest).unwrap();
        let memory = &process.memory;
        memory
            .write_32(&mut cpu.bus, base + table + 4 * 40 + 8, tail - page)
            .unwrap();
        memory.write(&mut cpu.bus, tail, &vec![0; rest]).unwrap();
        let used = (tail - page) as usize;
        let before = loader::peek(&cpu.bus, memory, page, used).unwrap();
        mend_process(&mut cpu.bus, &mut process, None).unwrap();
        let memory = &process.memory;
        assert_eq!(loader::peek(&cpu.bus, memory, page, used).unwrap(), before);
        assert_eq!(loader::peek(&cpu.bus, memory, tail, rest).unwrap(), expected);
        (cpu, process)
    }

    #[test]
    fn restored_avifil32_keeps_its_interfaces_and_binds_the_wide_open() {
        let d = stubs::find_dll("AVIFIL32.DLL").unwrap();
        let base = stubs::DLLS[d].base;
        // IAVIFile, IAVIStream and IGetFrame in the image before AVIFileOpenW.
        for (i, offset) in [0x1268, 0x1290, 0x12c8].into_iter().enumerate() {
            assert_eq!(stubs::vtable_address(d, i), base + offset);
            assert_eq!(stubs::vtable_at(d, base + offset), Some(i));
        }
        let (mut cpu, mut process) = check_appended_image(d, 0x12e4, 0x12f0, false);
        for wanted in [
            loader::Wanted::Name("AVIFileOpenW".to_owned()),
            loader::Wanted::Ordinal(18),
        ] {
            assert_eq!(
                loader::find_export(&mut cpu.bus, &mut process, base, &wanted),
                Some(base + 0x12e8)
            );
        }
    }

    /// Mend an image whose code ends at `first`, and look at what it has
    /// then. `viewports` gives D3DRM's the section that they are in.
    fn check_appended_image(
        d: usize,
        first: usize,
        end: usize,
        viewports: bool,
    ) -> (Box<Cpu>, Process) {
        use super::super::memory::{Memory, Pool, SHARED, SYSTEM, USER};
        use super::super::version::WindowsVersion;
        use rust_dos_pe::{Builder, Image as PeImage, SCN_CODE, SCN_EXECUTE, SCN_READ};

        let name = stubs::DLLS[d].name;
        let base = stubs::DLLS[d].base;
        let version = WindowsVersion::Win98Se;
        let current = stubs::image(d, version);
        let mut original_code = current.data[0x1000..first].to_vec();
        original_code[0] = 0xcc;
        let mut old = Builder::dll(base, name);
        assert_eq!(
            old.section(".text", &original_code, SCN_CODE | SCN_EXECUTE | SCN_READ),
            0x1000,
        );
        if name == "D3DRM.DLL" {
            use rust_dos_pe::{SCN_INITIALIZED_DATA, SCN_WRITE};
            old.section(".data", &[0x35; 32], SCN_INITIALIZED_DATA | SCN_WRITE | SCN_READ);
            old.export(Some("Direct3DRMCreate"), 1, 0x1000);
            if viewports {
                old.finish_exports();
                let section = &current.headers.sections[3];
                let code = &current.data[0x4000..0x4000 + section.mapped_size() as usize];
                let flags = SCN_CODE | SCN_EXECUTE | SCN_READ;
                assert_eq!(old.section(".text2", code, flags), 0x4000);
            }
        }
        let old = PeImage::load(&old.build()).unwrap();
        let mut cpu = Cpu::new(PathBuf::from("."));
        cpu.bus.win32.pool = Pool::take(&mut cpu.bus, 0x40_0000);
        cpu.bus.win32.os = version;
        let mut process = Process {
            memory: Memory::new(&mut cpu.bus).unwrap(),
            ..Default::default()
        };
        let size = old.headers.size_of_image;
        process
            .memory
            .reserve_image(Some(base), size, SHARED, SYSTEM)
            .unwrap();
        process.memory.commit(&mut cpu.bus, base, size, USER).unwrap();
        process.memory.write(&mut cpu.bus, base, &old.data).unwrap();

        if name == "D3DRM.DLL" {
            use super::super::memory::{PAGE_EXECUTE_READ, PAGE_READWRITE};
            let memory = &mut process.memory;
            assert!(memory.set_protection(&mut cpu.bus, base + 0x2000, PAGE_READWRITE));
            if viewports {
                let page = base + 0x4000;
                assert!(memory.set_protection(&mut cpu.bus, page, PAGE_EXECUTE_READ));
                process.stub_pages.push(memory.translate(&cpu.bus, page).unwrap() >> 12);
            }
        }
        process.modules.push(super::super::Module {
            name: name.into(),
            base,
            size,
            flags: loader::BUILTIN,
            ..Default::default()
        });
        let at = base + first as u32;
        let missing = loader::peek(&cpu.bus, &process.memory, at, end - first).unwrap();
        assert!(missing.iter().all(|&b| b == 0));
        for _ in 0..2 {
            mend_process(&mut cpu.bus, &mut process, None).unwrap();
            let start = base + 0x1000;
            let bytes = loader::peek(&cpu.bus, &process.memory, start, original_code.len());
            assert_eq!(bytes.unwrap(), original_code);
            let suffix = loader::peek(&cpu.bus, &process.memory, at, end - first).unwrap();
            assert_eq!(suffix, &current.data[first..end]);
            if name == "D3DRM.DLL" {
                use super::super::memory::{PAGE_EXECUTE_READ, PAGE_READONLY, PAGE_READWRITE};
                use super::super::memory::protection;

                let bytes = loader::peek(&cpu.bus, &process.memory, base, 0x4000).unwrap();
                let header = rust_dos_pe::Headers::parse(&bytes).unwrap();
                assert_eq!(header.size_of_image, 0x6000);
                assert_eq!(process.modules[0].size, header.size_of_image);
                assert_eq!(header.sections.len(), 5);
                let had = old.headers.sections.len();
                assert_eq!(&header.sections[..had], old.headers.sections.as_slice());
                assert_eq!(&header.sections[had..], &current.headers.sections[had..]);
                assert_eq!(&bytes[0x2000..], &old.data[0x2000..0x4000]);
                let access = |at| protection(process.memory.entry(&cpu.bus, base + at).unwrap());
                assert_eq!(access(0x1000), Some(PAGE_READONLY));
                assert_eq!(access(0x2000), Some(PAGE_READWRITE));
                assert_eq!(access(0x3000), Some(PAGE_READONLY));

                assert_eq!(process.stub_pages.len(), 2);
                for at in [0x4000, 0x5000] {
                    assert_eq!(access(at), Some(PAGE_EXECUTE_READ));
                    let page = loader::peek(&cpu.bus, &process.memory, base + at, 4096);
                    let at = at as usize;
                    assert_eq!(page.unwrap(), &current.data[at..at + 0x1000]);
                }
            }
        }
        (cpu, process)
    }

    /// A DDRAW that a program freed is still mapped in an older state,
    /// without its last page and with its exports where the second page of
    /// variables is now. Loading it again gives the whole image.
    #[test]
    fn a_freed_older_image_grows_when_it_is_loaded_again() {
        use super::super::memory::{Memory, PAGE_READONLY, PAGE_READWRITE, Pool, protection};

        let d = stubs::find_dll("DDRAW.DLL").unwrap();
        let base = stubs::DLLS[d].base;
        let mut cpu = Cpu::new(PathBuf::from("."));
        cpu.bus.win32.pool = Pool::take(&mut cpu.bus, 0x40_0000);
        let mut memory = Memory::new(&mut cpu.bus).unwrap();
        let mut process = Process::default();
        loader::map_builtin(&mut cpu.bus, &mut memory, &mut process, d).unwrap();
        let size = process.modules[0].size;
        let variables = stubs::var_address(d, 1);
        let last = base + size - 0x1000;
        assert!(last > variables);
        process.modules.clear();
        memory.take_entry(&mut cpu.bus, last).unwrap();
        process.stub_pages.pop();
        assert!(memory.set_protection(&mut cpu.bus, variables, PAGE_READONLY));

        loader::map_builtin(&mut cpu.bus, &mut memory, &mut process, d).unwrap();
        let access = |at| protection(memory.entry(&cpu.bus, at).unwrap());
        assert_eq!(access(variables), Some(PAGE_READWRITE));
        assert_eq!(access(last), Some(PAGE_READONLY));
        let image = stubs::image(d, cpu.bus.win32.os);
        let bytes = loader::peek(&cpu.bus, &memory, base, image.data.len()).unwrap();
        assert!(bytes == image.data, "the image isn't whole");
        assert_eq!(process.stub_pages.len(), (size / 0x1000) as usize);
    }

    /// A KERNEL32 image of the functions `order` (their places in the table
    /// now), whose exports point at the stubs from `first` on: those in the
    /// first section, or stubs of their own (`stubs::exported_stub`).
    fn kernel32_image(first: u32, order: &[usize]) -> Vec<u8> {
        use rust_dos_pe::{Builder, Image as PeImage, SCN_CODE, SCN_EXECUTE, SCN_READ};

        let dll = stubs::DLLS[0];
        let flags = SCN_CODE | SCN_EXECUTE | SCN_READ;
        let mut code = Vec::new();
        for (p, &api) in order.iter().enumerate() {
            let f = &dll.apis[api];
            let mut stub = stubs::stub(stubs::id(0, p), f.args, f.conv);
            if !f.conv.is_trap() {
                stub[0] = 0xE9;
            }
            code.extend_from_slice(&stub);
        }
        let mut b = Builder::dll(dll.base, dll.name);
        b.section("_FREQASM", &code, flags);
        if first != 0x1000 {
            b.skip_to(first);
            b.section(".text", &code, flags);
        }
        for (p, &api) in order.iter().enumerate() {
            let f = &dll.apis[api];
            if f.ordinal != 0 && f.conv.is_trap() {
                b.export(Some(f.name), f.ordinal, first + p as u32 * stubs::STUB);
            }
        }
        PeImage::load(&b.build()).unwrap().data
    }

    /// A process that has the KERNEL32 image `data`.
    fn process_with_kernel32(data: &[u8]) -> (Box<Cpu>, Process) {
        use super::super::memory::{Memory, Pool, SHARED, SYSTEM, USER};
        use super::super::version::WindowsVersion;

        let dll = stubs::DLLS[0];
        let size = data.len() as u32;
        let mut cpu = Cpu::new(PathBuf::from("."));
        cpu.bus.win32.pool = Pool::take(&mut cpu.bus, 0x40_0000);
        cpu.bus.win32.os = WindowsVersion::Win98Se;
        let mut process = Process {
            memory: Memory::new(&mut cpu.bus).unwrap(),
            ..Default::default()
        };
        let memory = &mut process.memory;
        memory
            .reserve_image(Some(dll.base), size, SHARED, SYSTEM)
            .unwrap();
        memory.commit(&mut cpu.bus, dll.base, size, USER).unwrap();
        memory.write(&mut cpu.bus, dll.base, data).unwrap();
        process.modules.push(super::super::Module {
            name: dll.name.into(),
            base: dll.base,
            size,
            flags: loader::BUILTIN,
            ..Default::default()
        });
        (cpu, process)
    }

    /// A KERNEL32 image whose exports point at the first section's stubs,
    /// as in states saved before they had stubs of their own, and one
    /// whose exports have those both keep their layout and their program's
    /// hooks. Each export runs its function, in the image of a table from
    /// before an entry went into its middle too, and a function the image
    /// lacks gets a stub after the others. The copy for processes started
    /// later is without the hooks.
    #[test]
    fn a_kernel32_image_of_either_layout_loads() {
        let dll = stubs::DLLS[0];
        let of = Of::Dll(dll.name);
        let all: Vec<usize> = (0..dll.apis.len()).collect();
        let before_insert = orders(of, &names_of(of)).pop().unwrap();
        assert_eq!(before_insert.len(), all.len() - 1);
        let stub_now = |api: usize| {
            let f = &dll.apis[api];
            stubs::stub(stubs::id(0, api), f.args, f.conv)
        };
        for first in [0x1000, 0x9000] {
            for order in [&all[..], &all[..all.len() - 1], &before_insert[..]] {
                let hooked = order
                    .iter()
                    .position(|&api| dll.apis[api].name == "GetTickCount")
                    .unwrap();
                let place = |p: usize| (first + p as u32 * stubs::STUB) as usize;
                let mut data = kernel32_image(first, order);
                data[place(hooked)] = 0xE9;
                let (mut cpu, mut process) = process_with_kernel32(&data);
                mend_process(&mut cpu.bus, &mut process, None).unwrap();

                let what = format!("exports at {first:X}, {} functions", order.len());
                let bytes = loader::peek(&cpu.bus, &process.memory, dll.base, data.len()).unwrap();
                assert_eq!(bytes[place(hooked)], 0xE9, "{what}: the hook stays");
                for (p, &api) in order.iter().enumerate() {
                    let f = &dll.apis[api];
                    if p != hooked && f.ordinal != 0 && f.conv.is_trap() {
                        let stub = stub_now(api);
                        assert_eq!(bytes[place(p)..][..stub.len()], stub, "{what}: {}", f.name);
                    }
                }
                let lacked = all.iter().copied().find(|api| !order.contains(api));
                let older = lacked.is_some() as usize;
                assert_eq!(process.older_images.len(), older, "{what}");
                assert_eq!(cpu.bus.win32.older_images.len(), older, "{what}");
                let Some(lacked) = lacked else {
                    continue;
                };
                let at = 0x1000 + order.len() as u32 * stubs::STUB;
                assert_eq!(
                    stub_address_in(&process, 0, lacked),
                    Some(dll.base + at),
                    "{what}"
                );
                let stub = stub_now(lacked);
                assert_eq!(bytes[at as usize..][..stub.len()], stub, "{what}");
                let shared = &cpu.bus.win32.older_images[0];
                assert_eq!(shared.bytes[place(hooked)], 0xFE, "{what}: the copy's hook");
            }
        }
        // The image processes get now is of the table as it is.
        let now = stubs::image(0, super::super::version::WindowsVersion::Win98Se);
        let (mut cpu, mut process) = process_with_kernel32(&now.data);
        mend_process(&mut cpu.bus, &mut process, None).unwrap();
        assert!(process.older_images.is_empty());
    }

    /// Rust calls a KERNEL32 function where its export points, so that a
    /// program's hook there sees the call. An older image's exports point
    /// at the stubs in the first section.
    #[test]
    fn rust_calls_kernel32_where_its_exports_point() {
        let dll = stubs::DLLS[0];
        let place = |name: &str| dll.apis.iter().position(|a| a.name == name).unwrap();
        let version = super::super::version::WindowsVersion::Win98Se;
        let now = stubs::image(0, version);
        let last = dll.apis.len() - 1;
        let all: Vec<usize> = (0..last).collect();
        for (data, own) in [
            (now.data.clone(), true),
            (kernel32_image(0x9000, &all), true),
            (kernel32_image(0x1000, &all), false),
        ] {
            let whole = data == now.data;
            let (mut cpu, mut process) = process_with_kernel32(&data);
            mend_process(&mut cpu.bus, &mut process, None).unwrap();
            let exports: HashMap<Vec<u8>, u32> =
                loader::exports(&cpu.bus, &process.memory, dll.base)
                    .into_iter()
                    .collect();
            cpu.bus.win32.processes.push(process);
            cpu.bus.win32.running = 0;
            for name in ["LoadLibraryExA", "WaitForSingleObject", "GetProcAddress"] {
                let at = address(&cpu, 0, place(name));
                assert_eq!(at, exports[name.as_bytes()], "{name}");
                assert_eq!(at >= dll.base + 0x9000, own, "{name} at {at:X}");
            }
            // The system's own functions, those given as code, and one the
            // image lacked, have the stub in the first section.
            for api in [place("CallReturn"), place("GetLastError")] {
                assert_eq!(address(&cpu, 0, api), stubs::stub_address(0, api));
            }
            if !whole {
                assert_eq!(address(&cpu, 0, last), stubs::stub_address(0, last));
            }
        }
    }

    /// A KERNEL32 image of either layout whose exports are in an order no
    /// table had fails the load, where its stubs would call other functions
    /// than its program was bound to.
    #[test]
    fn a_kernel32_image_in_an_unknown_order_fails_the_load() {
        let mut order: Vec<usize> = (0..stubs::DLLS[0].apis.len()).collect();
        // ExitProcess and GetStdHandle.
        order.swap(1, 2);
        for first in [0x1000, 0x9000] {
            let (mut cpu, mut process) = process_with_kernel32(&kernel32_image(first, &order));
            let mended = mend_process(&mut cpu.bus, &mut process, None);
            assert!(mended.is_err(), "exports at {first:X}");
        }
    }

    #[test]
    fn old_dsound_vtables_and_hooks_stay_in_place_and_ordinal_11_can_be_bound() {
        use super::super::memory::{Memory, Pool, SHARED, SYSTEM, USER};
        use super::super::version::WindowsVersion;
        use rust_dos_pe::{Builder, Image as PeImage, SCN_CODE, SCN_EXECUTE, SCN_READ};

        let d = stubs::find_dll("DSOUND.DLL").unwrap();
        let since = super::super::dsound::DIRECTSOUND8_SAVED;
        let base = stubs::DLLS[d].base;
        let version = WindowsVersion::Win98Se;
        let current = stubs::image(d, version);
        let (at, appended) = stubs::appended_code(d).unwrap();
        // These are the addresses handed to programs by the original
        // image, including a guest hook we install in a legacy stub.
        let vtables = [0x1268, 0x1294, 0x12e8, 0x133c, 0x1384, 0x1394, 0x13ac];
        for (i, offset) in vtables.into_iter().enumerate() {
            assert_eq!(stubs::vtable_address(d, i), base + offset);
        }
        assert_eq!(at, base + 0x13c8);
        let mut original_code = current.data[0x1000..0x13c4].to_vec();
        original_code[0] = 0xcc;
        let mut old = Builder::dll(base, "DSOUND.DLL");
        assert_eq!(
            old.section(".text", &original_code, SCN_CODE | SCN_EXECUTE | SCN_READ),
            0x1000,
        );
        let old = PeImage::load(&old.build()).unwrap();
        let mut cpu = Cpu::new(PathBuf::from("."));
        cpu.bus.win32.pool = Pool::take(&mut cpu.bus, 0x40_0000);
        cpu.bus.win32.os = version;
        let mut process = Process {
            memory: Memory::new(&mut cpu.bus).unwrap(),
            ..Default::default()
        };
        let size = old.headers.size_of_image;
        process
            .memory
            .reserve_image(Some(base), size, SHARED, SYSTEM)
            .unwrap();
        process.memory.commit(&mut cpu.bus, base, size, USER).unwrap();
        process.memory.write(&mut cpu.bus, base, &old.data).unwrap();

        mend_appended_code(&mut cpu.bus, &mut process, d, Some(152), since).unwrap();
        assert_eq!(
            loader::peek(&cpu.bus, &process.memory, base + 0x1000, original_code.len()).unwrap(),
            original_code,
        );
        assert_eq!(
            loader::peek(&cpu.bus, &process.memory, at, appended.len()).unwrap(),
            appended,
        );
        let ordinal = loader::Wanted::Ordinal(11);
        assert_eq!(
            loader::find_export(&mut cpu.bus, &mut process, base, &ordinal),
            Some(at),
        );
        // A later restore of this same image still looks up appended
        // exports, without removing a hook installed since the lift.
        process.memory.write(&mut cpu.bus, at, &[0xcc]).unwrap();
        process.older_images.clear();
        mend_appended_code(&mut cpu.bus, &mut process, d, Some(153), since).unwrap();
        assert_eq!(loader::peek(&cpu.bus, &process.memory, at, 1).unwrap(), [0xcc]);
        assert_eq!(
            loader::find_export(&mut cpu.bus, &mut process, base, &ordinal),
            Some(at),
        );
    }

    /// A state saved before IKsControl has DMUSIC.DLL's image with 63
    /// stubs and nine vtables, whose addresses its DirectMusic objects
    /// hold. They stay where they were, and IKsControl's stubs and vtable
    /// are written after them.
    #[test]
    fn old_dmusic_vtables_stay_in_place_and_ikscontrol_goes_after_them() {
        use super::super::memory::{Memory, Pool, SHARED, SYSTEM, USER};
        use super::super::version::WindowsVersion;
        use rust_dos_pe::{Builder, Image as PeImage, SCN_CODE, SCN_EXECUTE, SCN_READ};

        let d = stubs::find_dll("DMUSIC.DLL").unwrap();
        let since = super::super::dmusic::EFFECTS_SAVED;
        let base = stubs::DLLS[d].base;
        let version = WindowsVersion::Win98Se;
        let current = stubs::image(d, version);
        let (at, appended) = stubs::appended_code(d).unwrap();
        // The vtables of the image W32 167 saved.
        let vtables = [
            0x11f8, 0x122c, 0x127c, 0x12bc, 0x12d8, 0x12ec, 0x1300, 0x130c, 0x1324,
        ];
        for (i, offset) in vtables.into_iter().enumerate() {
            assert_eq!(stubs::vtable_address(d, i), base + offset);
        }
        assert_eq!(at, base + 0x1348);
        // The old code ends at 0x1344, and the stubs start at the next
        // multiple of 8. IKsControl's vtable is after its three stubs.
        assert_eq!(stubs::vtable_address(d, 9), base + 0x1360);
        let original_code = &current.data[0x1000..0x1344];
        let mut old = Builder::dll(base, "DMUSIC.DLL");
        old.section(".text", original_code, SCN_CODE | SCN_EXECUTE | SCN_READ);
        let old = PeImage::load(&old.build()).unwrap();
        let mut cpu = Cpu::new(PathBuf::from("."));
        cpu.bus.win32.pool = Pool::take(&mut cpu.bus, 0x40_0000);
        cpu.bus.win32.os = version;
        let mut process = Process {
            memory: Memory::new(&mut cpu.bus).unwrap(),
            ..Default::default()
        };
        let size = old.headers.size_of_image;
        process
            .memory
            .reserve_image(Some(base), size, SHARED, SYSTEM)
            .unwrap();
        process
            .memory
            .commit(&mut cpu.bus, base, size, USER)
            .unwrap();
        process.memory.write(&mut cpu.bus, base, &old.data).unwrap();

        mend_appended_code(&mut cpu.bus, &mut process, d, Some(since - 1), since).unwrap();
        assert_eq!(
            loader::peek(
                &cpu.bus,
                &process.memory,
                base + 0x1000,
                original_code.len()
            )
            .unwrap(),
            original_code,
        );
        assert_eq!(
            loader::peek(&cpu.bus, &process.memory, at, appended.len()).unwrap(),
            appended,
        );
        assert_eq!(&current.data[0x1348..0x1348 + appended.len()], appended);
    }

    /// A state saved before Internet shortcuts has SHELL32.DLL's image
    /// with 106 stubs and four vtables, whose addresses its shell links
    /// and folders hold. They stay where they were, and the
    /// IUniformResourceLocator stubs and vtables are written after them.
    #[test]
    fn old_shell32_vtables_stay_in_place_and_url_locators_go_after_them() {
        use super::super::memory::{Memory, Pool, SHARED, SYSTEM, USER};
        use super::super::version::WindowsVersion;
        use rust_dos_pe::{Builder, Image as PeImage, SCN_CODE, SCN_EXECUTE, SCN_READ};

        let d = stubs::find_dll("SHELL32.DLL").unwrap();
        let since = super::super::shell32::SHORTCUT_SAVED;
        let dll = stubs::DLLS[d];
        let base = dll.base;
        let version = WindowsVersion::Win98Se;
        let current = stubs::image(d, version);
        let (at, appended) = stubs::appended_code(d).unwrap();
        // The image W32 175 saved: 106 stubs, then the four vtables.
        let mut offset = 0x1000 + 106 * stubs::STUB;
        for (i, vtable) in dll.vtables[..4].iter().enumerate() {
            assert_eq!(stubs::vtable_address(d, i), base + offset);
            offset += 4 * vtable.methods.len() as u32;
        }
        assert_eq!(at, base + offset.next_multiple_of(stubs::STUB));
        let original_code = &current.data[0x1000..offset as usize];
        let mut old = Builder::dll(base, "SHELL32.DLL");
        old.section(".text", original_code, SCN_CODE | SCN_EXECUTE | SCN_READ);
        let old = PeImage::load(&old.build()).unwrap();
        let mut cpu = Cpu::new(PathBuf::from("."));
        cpu.bus.win32.pool = Pool::take(&mut cpu.bus, 0x40_0000);
        cpu.bus.win32.os = version;
        let mut process = Process {
            memory: Memory::new(&mut cpu.bus).unwrap(),
            ..Default::default()
        };
        let size = old.headers.size_of_image;
        process
            .memory
            .reserve_image(Some(base), size, SHARED, SYSTEM)
            .unwrap();
        process
            .memory
            .commit(&mut cpu.bus, base, size, USER)
            .unwrap();
        process.memory.write(&mut cpu.bus, base, &old.data).unwrap();

        mend_appended_code(&mut cpu.bus, &mut process, d, Some(since - 1), since).unwrap();
        assert_eq!(
            loader::peek(
                &cpu.bus,
                &process.memory,
                base + 0x1000,
                original_code.len()
            )
            .unwrap(),
            original_code,
        );
        assert_eq!(
            loader::peek(&cpu.bus, &process.memory, at, appended.len()).unwrap(),
            appended,
        );
        let start = (at - base) as usize;
        assert_eq!(&current.data[start..start + appended.len()], appended);
    }

    /// A state saved before #3048 appended Control_RunDLL and
    /// DisplayDialogProc (W32 141 or older) has SHELL32.DLL's image with
    /// 104 stubs and the four vtables after them, so its code ends before
    /// the appended code's place. It loads, as it did before SHELL32 took
    /// a legacy layout, and gets the IUniformResourceLocator stubs and
    /// vtables at that place.
    #[test]
    fn shorter_old_shell32_images_load_and_get_the_url_locators() {
        use super::super::memory::{Memory, Pool, SHARED, SYSTEM, USER};
        use super::super::version::WindowsVersion;
        use rust_dos_pe::{Builder, Image as PeImage, SCN_CODE, SCN_EXECUTE, SCN_READ};

        let d = stubs::find_dll("SHELL32.DLL").unwrap();
        let since = super::super::shell32::SHORTCUT_SAVED;
        let dll = stubs::DLLS[d];
        let base = dll.base;
        let version = WindowsVersion::Win98Se;
        let current = stubs::image(d, version);
        let (at, appended) = stubs::appended_code(d).unwrap();
        let stub = stubs::STUB as usize;
        let methods: usize = dll.vtables[..4].iter().map(|v| 4 * v.methods.len()).sum();
        let vtables = 0x1000 + 106 * stub;
        let mut original_code = current.data[0x1000..0x1000 + 104 * stub].to_vec();
        let old_vtables = &current.data[vtables..vtables + methods];
        original_code.extend_from_slice(old_vtables);
        let old_end = base + 0x1000 + original_code.len() as u32;
        assert!(old_end < at);
        let mut old = Builder::dll(base, "SHELL32.DLL");
        old.section(".text", &original_code, SCN_CODE | SCN_EXECUTE | SCN_READ);
        let old = PeImage::load(&old.build()).unwrap();
        let mut cpu = Cpu::new(PathBuf::from("."));
        cpu.bus.win32.pool = Pool::take(&mut cpu.bus, 0x40_0000);
        cpu.bus.win32.os = version;
        let mut process = Process {
            memory: Memory::new(&mut cpu.bus).unwrap(),
            ..Default::default()
        };
        let size = old.headers.size_of_image;
        process
            .memory
            .reserve_image(Some(base), size, SHARED, SYSTEM)
            .unwrap();
        process
            .memory
            .commit(&mut cpu.bus, base, size, USER)
            .unwrap();
        process.memory.write(&mut cpu.bus, base, &old.data).unwrap();

        mend_appended_code(&mut cpu.bus, &mut process, d, Some(140), since).unwrap();
        assert_eq!(
            loader::peek(
                &cpu.bus,
                &process.memory,
                base + 0x1000,
                original_code.len()
            )
            .unwrap(),
            original_code,
        );
        assert_eq!(
            loader::peek(&cpu.bus, &process.memory, at, appended.len()).unwrap(),
            appended,
        );
        // A state saved after the load has the image as it is now, its
        // code section as short as before, and loads too.
        process.older_images.clear();
        mend_appended_code(&mut cpu.bus, &mut process, d, Some(since), since).unwrap();
        assert_eq!(
            loader::peek(&cpu.bus, &process.memory, at, appended.len()).unwrap(),
            appended,
        );
    }

    #[test]
    fn restored_ole32_can_bind_menu_exports_without_moving_its_vtables() {
        use super::super::memory::{Memory, Pool, SHARED, SYSTEM, USER};
        use super::super::version::WindowsVersion;
        use rust_dos_pe::{Builder, Image as PeImage, SCN_CODE, SCN_EXECUTE, SCN_READ};

        let d = stubs::find_dll("OLE32.DLL").unwrap();
        let base = stubs::DLLS[d].base;
        let version = WindowsVersion::Win98Se;
        let current = stubs::image(d, version);
        let original_code = &current.data[0x1000..0x1740];
        let mut old = Builder::dll(base, "OLE32.DLL");
        old.section(".text", original_code, SCN_CODE | SCN_EXECUTE | SCN_READ);
        let old = PeImage::load(&old.build()).unwrap();

        let mut cpu = Cpu::new(PathBuf::from("."));
        cpu.bus.win32.pool = Pool::take(&mut cpu.bus, 0x40_0000);
        cpu.bus.win32.os = version;
        let mut process = Process {
            memory: Memory::new(&mut cpu.bus).unwrap(),
            ..Default::default()
        };
        let size = old.headers.size_of_image;
        process
            .memory
            .reserve_image(Some(base), size, SHARED, SYSTEM)
            .unwrap();
        process.memory.commit(&mut cpu.bus, base, size, USER).unwrap();
        process.memory.write(&mut cpu.bus, base, &old.data).unwrap();

        mend_extra_tables(&mut cpu.bus, &mut process, d);
        assert_eq!(
            loader::peek(&cpu.bus, &process.memory, base + 0x1000, original_code.len()).unwrap(),
            original_code
        );
        // All of the appended code: the stubs, and the vtables after them
        // to their last method.
        let (at, appended) = stubs::appended_code(d).unwrap();
        assert_eq!(at, base + 0x1740);
        assert_eq!(
            loader::peek(&cpu.bus, &process.memory, at, appended.len()).unwrap(),
            &current.data[0x1740..0x1740 + appended.len()]
        );
        let create = loader::Wanted::Name("OleCreateMenuDescriptor".to_owned());
        assert_eq!(
            loader::find_export(&mut cpu.bus, &mut process, base, &create),
            Some(base + 0x1740)
        );
        let destroy = loader::Wanted::Ordinal(183);
        assert_eq!(
            loader::find_export(&mut cpu.bus, &mut process, base, &destroy),
            Some(base + 0x1748)
        );

        process
            .memory
            .write(&mut cpu.bus, base + 0x1740, &[0xcc])
            .unwrap();
        process.older_images.clear();
        mend_extra_tables(&mut cpu.bus, &mut process, d);
        assert_eq!(loader::peek(&cpu.bus, &process.memory, base + 0x1740, 1).unwrap(), [0xcc]);
        assert_eq!(
            loader::find_export(&mut cpu.bus, &mut process, base, &create),
            Some(base + 0x1740)
        );
    }

    /// A state saved before DPNET had the NAT helpers' functions keeps its
    /// image's code, vtables included, and gets the NAT helpers' stubs and
    /// vtable after it, where the helpers' files call them.
    #[test]
    fn restored_dpnet_gets_the_nat_helper_functions_after_its_vtables() {
        use super::super::memory::{Memory, Pool, SHARED, SYSTEM, USER};
        use super::super::version::WindowsVersion;
        use rust_dos_pe::{Builder, Image as PeImage, SCN_CODE, SCN_EXECUTE, SCN_READ};

        let d = stubs::find_dll("DPNET.DLL").unwrap();
        let base = stubs::DLLS[d].base;
        let version = WindowsVersion::Win98Se;
        let current = stubs::image(d, version);
        // Main's 120 stubs and the server's vtable's last method.
        let original_code = &current.data[0x1000..0x15BC];
        let mut old = Builder::dll(base, "DPNET.DLL");
        old.section(".text", original_code, SCN_CODE | SCN_EXECUTE | SCN_READ);
        let old = PeImage::load(&old.build()).unwrap();

        let mut cpu = Cpu::new(PathBuf::from("."));
        cpu.bus.win32.pool = Pool::take(&mut cpu.bus, 0x40_0000);
        cpu.bus.win32.os = version;
        let mut process = Process {
            memory: Memory::new(&mut cpu.bus).unwrap(),
            ..Default::default()
        };
        let size = old.headers.size_of_image;
        process
            .memory
            .reserve_image(Some(base), size, SHARED, SYSTEM)
            .unwrap();
        process.memory.commit(&mut cpu.bus, base, size, USER).unwrap();
        process.memory.write(&mut cpu.bus, base, &old.data).unwrap();

        mend_extra_tables(&mut cpu.bus, &mut process, d);
        assert_eq!(
            loader::peek(&cpu.bus, &process.memory, base + 0x1000, original_code.len()).unwrap(),
            original_code
        );
        let (at, appended) = stubs::appended_code(d).unwrap();
        assert_eq!(at, base + 0x15C0);
        assert_eq!(
            loader::peek(&cpu.bus, &process.memory, at, appended.len()).unwrap(),
            &current.data[0x15C0..0x15C0 + appended.len()]
        );
        // NatHelpCreate's stub, which the helpers' files call, is there.
        let api = stubs::DLLS[d]
            .apis
            .iter()
            .position(|a| a.name == "NatHelpCreate")
            .unwrap();
        let at = stubs::stub_address(d, api);
        assert_eq!(
            loader::peek(&cpu.bus, &process.memory, at, stubs::STUB as usize).unwrap(),
            stubs::stub(stubs::id(d, api), 3, stubs::Conv::Stdcall)
        );
    }

    /// A process restored from a state saved before DINPUT and DPLAYX had
    /// DllRegisterServer, before RPCRT4 had UuidEqual, before OLE32 had
    /// CreateBindCtx, before OLEAUT32 had OleCreatePropertyFrame or
    /// VarDateFromStr, or before QUARTZ had IEnumFilters and IOverlay and
    /// AMSTREAM the Layer-3 transform, keeps its images' code and vtables
    /// and gets the new functions after them. It finds exports through
    /// GetProcAddress, as DirectX 9's setup asks for the registration
    /// functions from a process that may have mapped the DLL before the
    /// save. QUARTZ and AMSTREAM add only methods, which aren't exported.
    #[test]
    fn restored_dlls_get_the_functions_added_since() {
        use super::super::memory::{Memory, Pool, SHARED, SYSTEM, USER};
        use super::super::version::WindowsVersion;
        use rust_dos_pe::{Builder, Image as PeImage, SCN_CODE, SCN_EXECUTE, SCN_READ};

        let register: &[&str] = &["DllRegisterServer", "DllUnregisterServer"];
        let uuid_equal: &[&str] = &["UuidEqual"];
        let ole: &[&str] = &["CreateBindCtx", "OleLockRunning", "CreateDataCache"];
        let property_frame: &[&str] = &["OleCreatePropertyFrame", "VarDateFromStr"];
        let date: &[&str] = &["VarDateFromStr"];
        let methods: &[&str] = &[];
        for (name, added) in [
            ("DINPUT.DLL", register),
            ("DPLAYX.DLL", register),
            ("RPCRT4.DLL", uuid_equal),
            ("OLE32.DLL", ole),
            ("OLEAUT32.DLL", property_frame),
            ("OLEAUT32.DLL", date),
            ("QUARTZ.DLL", methods),
            ("AMSTREAM.DLL", methods),
        ] {
            let d = stubs::find_dll(name).unwrap();
            let base = stubs::DLLS[d].base;
            let version = WindowsVersion::Win98Se;
            let current = stubs::image(d, version);
            // The stubs and vtables a state saved before the added
            // functions has: OLE32 has an older layout too, whose image
            // the test above restores.
            let apis = stubs::DLLS[d].apis;
            let at = match added.first() {
                Some(name) => {
                    let first = apis.iter().position(|a| a.name == *name).unwrap();
                    stubs::stub_address(d, first)
                }
                None => stubs::appended_code(d).unwrap().0,
            };
            let appended = stubs::appended_at(d, at).unwrap();
            let original_code = &current.data[0x1000..(at - base) as usize];
            let mut old = Builder::dll(base, name);
            old.section(".text", original_code, SCN_CODE | SCN_EXECUTE | SCN_READ);
            let old = PeImage::load(&old.build()).unwrap();

            let mut cpu = Cpu::new(PathBuf::from("."));
            cpu.bus.win32.pool = Pool::take(&mut cpu.bus, 0x40_0000);
            cpu.bus.win32.os = version;
            let mut process = Process {
                memory: Memory::new(&mut cpu.bus).unwrap(),
                ..Default::default()
            };
            let size = old.headers.size_of_image;
            process
                .memory
                .reserve_image(Some(base), size, SHARED, SYSTEM)
                .unwrap();
            process.memory.commit(&mut cpu.bus, base, size, USER).unwrap();
            process.memory.write(&mut cpu.bus, base, &old.data).unwrap();
            process.modules.push(super::super::Module {
                name: name.into(),
                base,
                size,
                flags: loader::BUILTIN,
                ..Default::default()
            });

            mend_process(&mut cpu.bus, &mut process, None).unwrap();
            assert_eq!(
                loader::peek(&cpu.bus, &process.memory, base + 0x1000, original_code.len())
                    .unwrap(),
                original_code,
                "{name}"
            );
            let offset = (at - base) as usize;
            assert_eq!(
                loader::peek(&cpu.bus, &process.memory, at, appended.len()).unwrap(),
                &current.data[offset..offset + appended.len()],
                "{name}"
            );
            for &function in added {
                let api = stubs::DLLS[d]
                    .apis
                    .iter()
                    .position(|a| a.name == function)
                    .unwrap();
                let wanted = loader::Wanted::Name(function.to_owned());
                assert_eq!(
                    loader::find_export(&mut cpu.bus, &mut process, base, &wanted),
                    Some(stubs::stub_address(d, api)),
                    "{name} {function}"
                );
            }
        }
    }

    /// A table: what it is the table of ("DLL GDI32.DLL" or "MODULE
    /// GDI"), and its entries' names in order.
    type Table = (String, Vec<String>);

    /// The tables as they are: the built-in DLLs' in `DLLS` order, then
    /// the 16-bit system modules' in `MODULES` order.
    fn tables_now() -> Vec<Table> {
        let dlls = stubs::DLLS.iter().map(|dll| {
            let names = dll.apis.iter().map(|a| a.name.to_string()).collect();
            (format!("DLL {}", dll.name), names)
        });
        let modules = MODULES.iter().map(|m| {
            let names = m.apis.iter().map(|a| a.name.to_string()).collect();
            (format!("MODULE {}", m.name), names)
        });
        let vars = stubs::DLLS
            .iter()
            .filter(|dll| !dll.vars.is_empty())
            .map(|dll| {
                let vars = dll.vars.iter().map(|v| format!("{} {}", v.name, v.size));
                (format!("VARS {}", dll.name), vars.collect())
            });
        dlls.chain(modules).chain(vars).collect()
    }

    fn file() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src/win32/stub_tables.txt")
    }

    /// The tables `text`, as `write` has them.
    fn read(text: &str) -> Vec<Table> {
        let mut tables: Vec<Table> = Vec::new();
        for line in text.lines().map(str::trim) {
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if KINDS.iter().any(|kind| line.starts_with(kind)) {
                tables.push((line.to_string(), Vec::new()));
            } else {
                let table = tables.last_mut().expect("a name before its table's line");
                table.1.push(line.to_string());
            }
        }
        tables
    }

    fn write(tables: &[Table]) -> String {
        let mut text = String::from(
            "# The order of the built-in DLLs' function tables (src/win32/stubs.rs)\n\
             # and the 16-bit system modules' (src/win16/builtin.rs), which saved\n\
             # states keep the stubs of, and of the DLLs' variables with their\n\
             # sizes: src/win32/stub_tables.rs. A new function, variable or table\n\
             # goes at the end of its list, never in the middle.\n",
        );
        for (table, names) in tables {
            text.push('\n');
            text.push_str(table);
            text.push('\n');
            for name in names {
                text.push_str(name);
                text.push('\n');
            }
        }
        text
    }

    /// The kinds of tables: the DLLs' functions in `DLLS` order, the
    /// modules' in `MODULES` order, and the variables of the DLLs that
    /// have them, by their DLL's name.
    const KINDS: [&str; 3] = ["DLL ", "MODULE ", "VARS "];

    /// Why the tables `now` aren't `recorded` with entries added at the
    /// ends of tables and new tables at the ends of their lists: the
    /// first entry or table that moved, and what to do about it. None
    /// when they are.
    fn moved(recorded: &[Table], now: &[Table]) -> Option<String> {
        fn of(kind: &str, tables: &[Table]) -> Vec<Table> {
            tables
                .iter()
                .filter(|t| t.0.starts_with(kind))
                .cloned()
                .collect()
        }
        // A DLL's or module's place in its list is the high bits of its
        // functions' ids.
        for kind in &KINDS[..2] {
            let list = if *kind == "DLL " {
                "`DLLS` (src/win32/stubs.rs)"
            } else {
                "`MODULES` (src/win16/builtin.rs)"
            };
            let (recorded, now) = (of(kind, recorded), of(kind, now));
            for (i, table) in recorded.iter().enumerate() {
                let Some(table_now) = now.get(i) else {
                    return Some(format!(
                        "`{}` is gone from {list}: a saved state's stubs may still call \
                         its functions by their ids. Keep it at its place in the list",
                        table.0
                    ));
                };
                if table_now.0 != table.0 {
                    let why = "every DLL or module after one put in or taken out moves to \
                               another index, and a saved state's stubs then call another \
                               DLL's functions";
                    // Put in before it, or moved there from after it.
                    if let Some(k) = now[i..].iter().position(|t| t.0 == table.0) {
                        let put_in: Vec<String> =
                            now[i..i + k].iter().map(|t| t.0.clone()).collect();
                        let them = if k == 1 { "it" } else { "them" };
                        return Some(format!(
                            "{} went in before `{}` in {list}: {why}. Move {them} to the end \
                             of the list",
                            listed(&put_in),
                            table.0
                        ));
                    }
                    return Some(format!(
                        "`{}` is gone from {list} or renamed (`{}` is in its place): {why}. \
                         Keep it under that name at its place in the list",
                        table.0, table_now.0
                    ));
                }
                if let Some(why) = entry_moved(table, table_now) {
                    return Some(why);
                }
            }
        }
        // A DLL's variables follow its functions: their tables have no
        // place of their own.
        for table in of("VARS ", recorded) {
            let Some(table_now) = now.iter().find(|t| t.0 == table.0) else {
                return Some(format!(
                    "`{}` is gone: a saved state's program may still use these \
                     variables. Keep them",
                    table.0
                ));
            };
            if let Some(why) = entry_moved(&table, table_now) {
                return Some(why);
            }
        }
        None
    }

    /// `names` as `A`, `B` and `C`.
    fn listed(names: &[String]) -> String {
        let quoted: Vec<String> = names.iter().map(|n| format!("`{n}`")).collect();
        match quoted.split_last() {
            Some((last, [])) => last.clone(),
            Some((last, rest)) => format!("{} and {last}", rest.join(", ")),
            None => String::new(),
        }
    }

    /// Why the entries of `now` aren't those of `recorded` with others
    /// after them: the first one that moved, and what to do about it.
    fn entry_moved((table, names): &Table, (_, names_now): &Table) -> Option<String> {
        let variables = table.starts_with("VARS ");
        let what = if variables { "variable" } else { "function" };
        let why = if variables {
            "a variable put before others, or one grown, moves every one after it, \
             and a saved state's program keeps their old addresses"
        } else {
            "a function put before others gives each of them the next id and stub, \
             and a saved state's stubs then call the function before the one the \
             program was bound to"
        };
        for (j, name) in names.iter().enumerate() {
            let Some(n) = names_now.get(j) else {
                return Some(format!(
                    "`{table}`'s entry {j}, `{name}`, is gone: a saved state's program may \
                     still use it. Keep the {what} in the table"
                ));
            };
            if n == name {
                continue;
            }
            // A variable's line is its name and its size.
            let var_name = |line: &str| line.split(' ').next().unwrap_or("").to_string();
            if variables && var_name(n) == var_name(name) {
                return Some(format!(
                    "`{table}`'s entry {j} was `{name}` and is now `{n}`: {why}. Keep its \
                     size, and add a new variable at the end of the DLL's variables"
                ));
            }
            if let Some(k) = names_now[j..].iter().position(|m| m == name) {
                let put_in = &names_now[j..j + k];
                let them = if put_in.len() == 1 { "it" } else { "them" };
                return Some(format!(
                    "`{table}`'s entry {j} was `{name}`, and {} went in before it: {why}. \
                     Move {them} to the end of the table, after `{}`, in the DLL's or \
                     module's source. The bless command then records what is new",
                    listed(put_in),
                    names_now.last().unwrap(),
                ));
            }
            return Some(format!(
                "`{table}`'s entry {j}, `{name}`, is gone or renamed (`{n}` is in its \
                 place): a saved state's program may still use it, by its id. Keep the \
                 {what} under that name at that place, and put new entries at the end \
                 of the table"
            ));
        }
        None
    }

    /// The line of `text` (from 1) of the `count`th entry of `table`, or of
    /// its own line when `count` is 0.
    fn line_of(text: &str, table: &str, count: usize) -> Option<usize> {
        let mut lines = text.lines().enumerate().map(|(i, l)| (i + 1, l.trim()));
        let (mut at, _) = lines.find(|(_, l)| *l == table)?;
        let mut seen = 0;
        for (i, line) in lines {
            if seen == count || KINDS.iter().any(|kind| line.starts_with(kind)) {
                break;
            }
            if !line.is_empty() && !line.starts_with('#') {
                seen += 1;
                at = i;
            }
        }
        Some(at)
    }

    /// The entries and tables of `now` that `recorded` (read from `text`)
    /// lacks, which went in at the ends of their tables and lists: what
    /// to write where in stub_tables.txt.
    fn unrecorded(text: &str, recorded: &[Table], now: &[Table]) -> Vec<String> {
        let recorded_of = |table: &str| recorded.iter().find(|t| t.0 == table);
        let at_line = |table: &str, count: usize| {
            line_of(text, table, count).map_or(String::new(), |l| format!(" (line {l})"))
        };
        let mut lacking = Vec::new();
        for (i, (table, names)) in now.iter().enumerate() {
            match recorded_of(table) {
                Some((_, old)) if old.len() < names.len() => {
                    let after = match old.last() {
                        Some(last) => format!("`{last}`"),
                        None => format!("`{table}`"),
                    };
                    lacking.push(format!(
                        "add {} to `{table}`, after {after}{}",
                        listed(&names[old.len()..]),
                        at_line(table, old.len())
                    ));
                }
                Some(_) => {}
                None => {
                    // The file has the tables in the order of `now`.
                    let place = match i.checked_sub(1).map(|p| &now[p].0) {
                        Some(previous) => {
                            let line = recorded_of(previous)
                                .map_or(String::new(), |(_, old)| at_line(previous, old.len()));
                            format!("after the table `{previous}`{line}")
                        }
                        None => "before the first table".into(),
                    };
                    lacking.push(format!(
                        "add the table `{table}`, with {}, {place}",
                        listed(names)
                    ));
                }
            }
        }
        lacking
    }

    /// What CI shows as an error on stub_tables.txt: a GitHub Actions
    /// command line, with its line breaks escaped.
    fn annotate(message: &str) {
        if std::env::var_os("GITHUB_ACTIONS").is_some() {
            let escaped = message
                .replace('%', "%25")
                .replace('\r', "%0D")
                .replace('\n', "%0A");
            println!(
                "::error file=src/win32/stub_tables.txt,title=Built-in function \
                 tables::{escaped}"
            );
        }
    }

    /// Why the tables only grow at their ends, and where the rule is.
    const RULE: &str = "The built-in DLLs' and 16-bit modules' tables only grow at their \
         ends, as saved states keep their order (\"Function tables only grow at their \
         ends\" in docs/builtin-windows-architecture.md).";

    /// Fails the test with `message`, which CI also shows on the run's
    /// summary.
    fn fail(message: &str) -> ! {
        annotate(message);
        panic!("{message}");
    }

    /// The command that adds new entries and tables to stub_tables.txt.
    const BLESS: &str = "RUST_DOS_BLESS_STUB_TABLES=1 cargo test --lib stub_tables";

    /// Run with RUST_DOS_BLESS_STUB_TABLES=1 to add new functions and
    /// tables to `stub_tables.txt`; it adds only what went at the ends.
    #[test]
    fn tables_only_grow_at_their_ends() {
        let text = std::fs::read_to_string(file()).unwrap();
        let recorded = read(&text);
        let now = tables_now();
        if let Some(why) = moved(&recorded, &now) {
            fail(&format!(
                "{why}.\n\n{RULE} `{BLESS}` writes stub_tables.txt only once nothing has moved."
            ));
        }
        // The file as the change's base had it (main's, in CI). An entry
        // put into the middle and written into the file by hand, or a
        // merge that put the branch's entries before main's, keeps the
        // file and the tables in step, and only this finds it.
        if let Some(base) = std::env::var_os("RUST_DOS_STUB_TABLES_BASE") {
            let base = read(&std::fs::read_to_string(base).unwrap());
            if let Some(why) = moved(&base, &now) {
                fail(&format!(
                    "Against main's stub_tables.txt: {why}.\n\n{RULE} This file has \
                     the same order as the tables, so put both back in main's order: move \
                     the entries in the source, then run `git checkout origin/main -- \
                     src/win32/stub_tables.txt` and `{BLESS}`."
                ));
            }
        }
        if recorded != now {
            if std::env::var_os("RUST_DOS_BLESS_STUB_TABLES").is_some() {
                std::fs::write(file(), write(&now)).unwrap();
                return;
            }
            let mut lacking = unrecorded(&text, &recorded, &now);
            if lacking.is_empty() {
                lacking.push("put the tables in the order the bless run writes".into());
            }
            fail(&format!(
                "src/win32/stub_tables.txt doesn't record what this change added at the \
                 ends of the tables:\n  - {}\nRun `{BLESS}`, which writes these lines, and \
                 commit the file.",
                lacking.join("\n  - ")
            ));
        }
    }

    /// The tables before CreateScalableFontResourceA went into GDI32's,
    /// after AddFontResourceA: what the test says of the change that put
    /// it there.
    #[test]
    fn an_entry_inserted_into_a_table_is_found() {
        let now = tables_now();
        let mut before = now.clone();
        let gdi32 = before.iter_mut().find(|t| t.0 == "DLL GDI32.DLL").unwrap();
        gdi32.1.retain(|n| n != "CreateScalableFontResourceA");
        let why = moved(&before, &now).expect("the insertion is found");
        assert!(why.contains("`DLL GDI32.DLL`'s entry"), "{why}");
        assert!(
            why.contains("and `CreateScalableFontResourceA` went in before it"),
            "{why}"
        );
        assert!(why.contains("Move it to the end of the table"), "{why}");
        // A DLL put in before others.
        let mut dll_put_in = now.clone();
        dll_put_in.insert(1, ("DLL EARLY.DLL".into(), vec!["First".into()]));
        let why = moved(&now, &dll_put_in).unwrap();
        assert!(why.contains("`DLL EARLY.DLL` went in before"), "{why}");
        assert!(why.contains("Move it to the end of the list"), "{why}");
        // A DLL taken out of the middle of the list, which moves those
        // after it, isn't one put in.
        let mut dll_taken_out = now.clone();
        let gone = dll_taken_out.remove(1).0;
        let why = moved(&now, &dll_taken_out).unwrap();
        assert!(
            why.contains(&format!("`{gone}` is gone from `DLLS`")),
            "{why}"
        );
        assert!(!why.contains("Move"), "{why}");
        // A function renamed in place.
        let mut renamed = now.clone();
        renamed[4].1[2] = "Renamed".into();
        let why = moved(&now, &renamed).unwrap();
        assert!(
            why.contains("is gone or renamed (`Renamed` is in its place)"),
            "{why}"
        );
        // An entry added at the end of a table, a DLL at the end of
        // `DLLS` (before the modules in the file), a module at the end of
        // `MODULES`, and the variables of a DLL that had none aren't moves.
        let mut grown = now.clone();
        grown[4].1.push("Later".into());
        let modules = grown
            .iter()
            .position(|t| t.0.starts_with("MODULE "))
            .unwrap();
        grown.insert(modules, ("DLL LATER.DLL".into(), vec!["First".into()]));
        let vars = grown.iter().position(|t| t.0.starts_with("VARS ")).unwrap();
        grown.insert(vars, ("MODULE LATER".into(), vec!["First".into()]));
        grown.insert(vars + 1, ("VARS GDI32.DLL".into(), vec!["first 4".into()]));
        assert_eq!(moved(&now, &grown), None);
        // One taken out is.
        let mut shrunk = now.clone();
        shrunk[4].1.pop();
        assert!(moved(&now, &shrunk).unwrap().contains("is gone"));
        // So is a variable put in before others, or grown.
        let msvcrt = now.iter().position(|t| t.0 == "VARS MSVCRT.DLL").unwrap();
        let mut put_in = now.clone();
        put_in[msvcrt].1.insert(1, "early 4".into());
        assert!(
            moved(&now, &put_in)
                .unwrap()
                .contains("a variable put before")
        );
        let mut resized = now.clone();
        resized[msvcrt].1[0].push('0');
        assert!(
            moved(&now, &resized)
                .unwrap()
                .contains("a variable put before")
        );
    }

    /// What the test says of a function added at the end of its table
    /// and not recorded: the line to add, and where.
    #[test]
    fn an_unrecorded_entry_is_named_with_its_place() {
        let now = tables_now();
        let mut recorded = now.clone();
        let oleaut32 = recorded
            .iter()
            .position(|t| t.0 == "DLL OLEAUT32.DLL")
            .unwrap();
        let added = recorded[oleaut32].1.pop().unwrap();
        let last = recorded[oleaut32].1.last().unwrap().clone();
        let text = write(&recorded);
        // The table's own line, then its entries, one a line.
        let header = text.lines().position(|l| l == "DLL OLEAUT32.DLL").unwrap();
        let line = header + 1 + recorded[oleaut32].1.len();
        let lacking = unrecorded(&text, &recorded, &now);
        assert_eq!(
            lacking,
            [format!(
                "add `{added}` to `DLL OLEAUT32.DLL`, after `{last}` (line {line})"
            )]
        );
        // A table not recorded, with the one it goes after.
        let msvcrt = now.iter().position(|t| t.0 == "VARS MSVCRT.DLL").unwrap();
        let (previous, previous_names) = &now[msvcrt - 1];
        let mut without = now.clone();
        without.remove(msvcrt);
        let text = write(&without);
        let header = text.lines().position(|l| l == previous).unwrap();
        let line = header + previous_names.len() + 1;
        let lacking = unrecorded(&text, &without, &now);
        assert_eq!(lacking.len(), 1);
        assert!(lacking[0].starts_with("add the table `VARS MSVCRT.DLL`, with `"));
        assert!(
            lacking[0].ends_with(&format!(", after the table `{previous}` (line {line})")),
            "{}",
            lacking[0]
        );
    }

    #[test]
    fn the_file_reads_back_as_written() {
        let now = tables_now();
        assert_eq!(read(&write(&now)), now);
    }

    /// The tables main had since the W32 section's version 71 (93c3c549),
    /// from its history: what each was the table of, how many of the
    /// groups `INSERTED` has for it it had, how many entries it had, the
    /// FNV-1a hash of their names (each followed by a newline), and the
    /// first and last commits on main's first-parent line that had it.
    const HISTORY: &[(Of, usize, usize, u64, &str, &str)] = &[
        (
            Of::Dll("KERNEL32.DLL"),
            0,
            483,
            0xeefa2f0c0da3774d,
            "93c3c549",
            "33c3db42",
        ),
        (
            Of::Dll("KERNEL32.DLL"),
            1,
            484,
            0xd8ca52e6dfc330d3,
            "4606b228",
            "6a81ba40",
        ),
        (
            Of::Dll("KERNEL32.DLL"),
            1,
            486,
            0xe335494e32e8e12d,
            "93dba421",
            "eb0f7999",
        ),
        (
            Of::Dll("KERNEL32.DLL"),
            1,
            490,
            0xd0b02e527f5515ef,
            "321caa13",
            "5176d01a",
        ),
        (
            Of::Dll("USER32.DLL"),
            0,
            524,
            0xd598dce3a184900c,
            "93c3c549",
            "db0edee7",
        ),
        (
            Of::Dll("USER32.DLL"),
            1,
            528,
            0xc4b6667404c13bc4,
            "565d1c81",
            "86177249",
        ),
        (
            Of::Dll("USER32.DLL"),
            2,
            530,
            0x3950fa2b0f1a8ee8,
            "d34ee52d",
            "0a6f352a",
        ),
        (
            Of::Dll("USER32.DLL"),
            3,
            557,
            0xed4230076d72a73f,
            "236f17e3",
            "236f17e3",
        ),
        (
            Of::Module("USER"),
            0,
            306,
            0x93614185ceb5095f,
            "93c3c549",
            "db0edee7",
        ),
        (
            Of::Module("USER"),
            1,
            307,
            0xfa9970555897de52,
            "565d1c81",
            "4a0a7992",
        ),
        (
            Of::Dll("GDI32.DLL"),
            0,
            242,
            0x43f5fa73a538ea2e,
            "93c3c549",
            "a85dd9d3",
        ),
    ];

    /// The entries of the table `of` now.
    fn names_of(of: Of) -> Vec<&'static str> {
        match of {
            Of::Dll(name) => {
                let dll = stubs::DLLS[stubs::find_dll(name).unwrap()];
                dll.apis.iter().map(|a| a.name).collect()
            }
            Of::Module(name) => {
                let m = MODULES.iter().find(|m| m.name == name).unwrap();
                m.apis.iter().map(|a| a.name).collect()
            }
        }
    }

    /// The table main had with the first `kept` groups of `INSERTED` for
    /// `of` and `len` entries, as `orders` models it.
    fn modelled(of: Of, kept: usize, len: usize) -> Vec<&'static str> {
        let names = names_of(of);
        let groups = INSERTED.iter().filter(|e| e.of == of).count();
        let order = &orders(of, &names)[groups - kept];
        order[..len].iter().map(|&api| names[api]).collect()
    }

    fn fnv(names: &[&str]) -> u64 {
        let mut hash = 0xcbf2_9ce4_8422_2325u64;
        for name in names {
            for byte in name.bytes().chain([b'\n']) {
                hash = (hash ^ byte as u64).wrapping_mul(0x100_0000_01b3);
            }
        }
        hash
    }

    /// Every table main had since version 71 is one `orders` gives: the
    /// table now without the groups of `INSERTED` merged after it, cut to
    /// its length.
    #[test]
    fn older_tables_are_those_main_had() {
        for &(of, kept, len, hash, first, last) in HISTORY {
            let table = modelled(of, kept, len);
            assert_eq!(fnv(&table), hash, "{of:?} of {first} to {last}");
        }
        // The tables now are the last ones.
        for of in [
            Of::Dll("KERNEL32.DLL"),
            Of::Dll("USER32.DLL"),
            Of::Dll("GDI32.DLL"),
            Of::Module("USER"),
        ] {
            let names = names_of(of);
            assert_eq!(orders(of, &names)[0], (0..names.len()).collect::<Vec<_>>());
        }
    }

    /// Every entry of `INSERTED` is in its table, and a DLL with entries
    /// in it has no vtables or variables, which an older image would have
    /// elsewhere: `mend` mends the stubs only.
    #[test]
    fn inserted_entries_are_in_tables_mend_can_mend() {
        for e in INSERTED {
            let names = names_of(e.of);
            for name in e.names {
                assert!(names.contains(name), "{:?} {name}", e.of);
            }
            if let Of::Dll(name) = e.of {
                let dll = stubs::DLLS[stubs::find_dll(name).unwrap()];
                assert!(dll.vtables.is_empty() && dll.vars.is_empty(), "{name}");
            }
        }
    }

    /// No older table lacks a function given as code, which `mend` can't
    /// give a stub (it would need its code too): those functions are all
    /// in every table main had.
    #[test]
    fn no_image_lacks_a_function_given_as_code() {
        for &(of, kept, len, _, first, _) in HISTORY {
            let Of::Dll(name) = of else {
                continue;
            };
            let dll = stubs::DLLS[stubs::find_dll(name).unwrap()];
            let table = modelled(of, kept, len);
            for api in dll.apis.iter().filter(|a| !a.conv.is_trap()) {
                assert!(
                    table.contains(&api.name),
                    "{name} of {first} lacks {}",
                    api.name
                );
            }
        }
    }
}
