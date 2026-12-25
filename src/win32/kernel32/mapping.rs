//! File mappings: CreateFileMappingA, OpenFileMappingA, MapViewOfFile and
//! UnmapViewOfFile, as Windows 95 has them (see win32/mapping.rs). Every
//! view of a mapping is at the same address, in each process and in one
//! process however often it maps it, and views look to VirtualQuery as
//! private memory reserved with PAGE_NOACCESS. A mapping of a file has
//! the file's contents, read from it a page at a time when the pages are
//! first touched. The pages a view wrote are written back to it when a
//! view goes and with FlushViewOfFile. Windows 95 doesn't check a
//! handle's access; the mapping's protection says what views may do.

use super::file::{GENERIC_READ, GENERIC_WRITE};
use super::{
    ERROR_ACCESS_DENIED, ERROR_INVALID_HANDLE, ERROR_INVALID_PARAMETER, ERROR_NOT_ENOUGH_MEMORY,
    FALSE, INVALID_HANDLE_VALUE, TRUE, set_error, string_at,
};
use crate::cpu::Cpu;
use crate::win32::mapping::{ARENA, Section};
use crate::win32::memory::{
    self, GRANULARITY, MEM_MAPPED, PAGE, PAGE_NOACCESS, PAGE_READONLY, PAGE_READWRITE,
    PAGE_WRITECOPY, SHARED, SYSTEM, protection_bits,
};
use crate::win32::object::{self, Kind};
use crate::win32::process;
use std::ops::Range;

/// CreateFileMapping's section attributes.
const SEC_RESERVE: u32 = 0x0400_0000;
/// MapViewOfFile's access.
const FILE_MAP_COPY: u32 = 0x01;
const FILE_MAP_WRITE: u32 = 0x02;

const ERROR_FILE_NOT_FOUND: u32 = 2;
const ERROR_ALREADY_EXISTS: u32 = 183;
const ERROR_INVALID_ADDRESS: u32 = 487;
const ERROR_FILE_INVALID: u32 = 1006;
const ERROR_MAPPED_ALIGNMENT: u32 = 1132;

/// The section a mapping's handle names.
fn section_of(cpu: &mut Cpu, handle: u32) -> Option<usize> {
    match object::kind_of(cpu, handle)? {
        Kind::Mapping { section } => Some(section as usize),
        _ => None,
    }
}

/// DOS's open file (its SFT entry) of a DOS handle.
fn sft_of_handle(cpu: &mut Cpu, dos: u16) -> Option<u16> {
    let psp = cpu.current_psp;
    crate::dos_files::sft_of(&mut cpu.bus, psp, dos)
}

/// Write a file mapping's pages back to its file, if it may write it:
/// those a view wrote since they were read or last written back.
fn write_back(cpu: &mut Cpu, index: usize, range: Range<u32>) {
    crate::win32::mapping::write_back(&mut cpu.bus, index, range);
    if std::mem::take(&mut cpu.bus.win32.tlb_stale) {
        cpu.tlb.flush();
    }
}

/// The process `pid` ends: write what it wrote in its views to their
/// files, while its page tables still say which pages those are.
pub(super) fn process_ending(cpu: &mut Cpu, pid: u32) {
    for index in 0..cpu.bus.win32.sections.len() {
        let section = &cpu.bus.win32.sections[index];
        if section.as_ref().is_some_and(|s| s.viewed_by(pid)) {
            write_back(cpu, index, 0..u32::MAX);
        }
    }
}

/// Let go of the mappings whose objects are gone and that no running
/// process has a view of: their pages go back to the pool. Their files
/// have what the views wrote since those went. Whether it changed
/// anything, which an idle proof can't follow. Finding nothing takes no
/// memory from the heap. The list ends at its last mapping, and holds no
/// more than the system's own page when programs have none.
pub(super) fn sweep(cpu: &mut Cpu) -> bool {
    let mut changed = false;
    for index in 0..cpu.bus.win32.sections.len() {
        let win32 = &mut cpu.bus.win32;
        let Some(section) = win32.sections[index].as_mut() else {
            continue;
        };
        let running = |id: &u32| win32.processes.iter().any(|p| p.id == *id);
        if !section.views.iter().all(|(id, _, _)| running(id)) {
            section.views.retain(|(id, _, _)| running(id));
            changed = true;
        }
        // The system's own page stays for good.
        let alive = is_system(section)
            || matches!(
                win32.objects.get(section.object).map(|o| &o.kind),
                Some(Kind::Mapping { section }) if *section as usize == index
            );
        if alive || !section.views.is_empty() {
            continue;
        }
        changed = true;
        let section = cpu.bus.win32.sections[index].take().expect("checked");
        for phys in section.pages.into_iter().filter(|&p| p != 0) {
            memory::free_page(&mut cpu.bus, phys);
        }
        if let Some(pool) = cpu.bus.win32.pool.as_mut() {
            for slot in section.copies.into_values().flatten() {
                pool.page_file.give_back(slot);
            }
        }
        if let Some((file, _)) = section.file {
            cpu.bus.win32.objects.release(file);
        }
    }
    let sections = &mut cpu.bus.win32.sections;
    while sections.last().is_some_and(Option::is_none) {
        sections.pop();
    }
    // Every mapping left has its object or a view of a running process:
    // only a mapping's object that goes, a view unmapped or a process
    // that ends can change that (`due`).
    cpu.bus.win32.objects.went = false;
    cpu.bus.win32.mappings_due = false;
    changed
}

/// Whether a `sweep` may find a mapping to let go of: something it looks
/// at changed since the last one.
pub(super) fn due(cpu: &Cpu) -> bool {
    cpu.bus.win32.mappings_due || cpu.bus.win32.objects.went
}

/// The object of the system's own page (`system_section`), which has
/// none.
const NO_OBJECT: u32 = u32::MAX;

/// Whether `section` is the system's own page (`system_section`).
fn is_system(section: &Section) -> bool {
    section.object == NO_OBJECT
}

/// Whether a program has a mapping: the list holds more than the
/// system's own page, which the first mapping puts first in the list
/// and which stays for good. Calls made while none has look for no
/// mappings to let go.
pub(super) fn programs_have(sections: &[Option<Section>]) -> bool {
    match sections {
        [] => false,
        [only] => !only.as_ref().is_some_and(is_system),
        _ => true,
    }
}

/// The system's own page of shared memory: a committed, zeroed page in
/// the lowest free place of the mappings' part of the arena, made with
/// the first mapping, so that it lies below the programs' mappings. It
/// stands for the system's own memory there. On Windows 98 SE the shared
/// arena holds committed memory of the system's that a program finds
/// there before it maps a file, which a second process sees too; views go
/// in the lowest place free, so a small view lies just after such memory
/// and the bytes before it can be read (`fixtures/probe-map-view`,
/// `mapv2.c` and `mapv3.c`). Windows Installer 1.2 reads the two bytes
/// before its view of WININIT.INI when the file is empty. How long that
/// memory stays once its process ends isn't probed; this page stays for
/// good, and a process sees it only once it maps a view (#4489). Its
/// index in the list, or None when no page is left.
fn system_section(cpu: &mut Cpu) -> Option<usize> {
    let win32 = &cpu.bus.win32;
    if let Some(i) = win32
        .sections
        .iter()
        .position(|s| s.as_ref().is_some_and(is_system))
    {
        return Some(i);
    }
    let base = place(cpu, PAGE)?;
    let phys = memory::pool_page(&mut cpu.bus)?;
    let win32 = &mut cpu.bus.win32;
    let index = match win32.sections.iter().position(Option::is_none) {
        Some(i) => i,
        None => {
            win32.sections.push(None);
            win32.sections.len() - 1
        }
    };
    win32.sections[index] = Some(Section {
        object: NO_OBJECT,
        base,
        size: PAGE,
        protect: PAGE_READWRITE,
        reserve: false,
        pages: vec![phys],
        copies: Default::default(),
        file: None,
        views: Vec::new(),
    });
    Some(index)
}

/// Where a mapping of `len` bytes can go: the lowest place in the
/// mappings' part of the shared arena that no mapping and no process has,
/// on a page boundary, as Windows 98 SE places views (`mapv.c` and
/// `mapv2.c` in `fixtures/probe-map-view`). Windows 98 SE places a
/// mapping when it is first mapped, where this is called when it is
/// made (#4495).
fn place(cpu: &mut Cpu, len: u32) -> Option<u32> {
    let win32 = &cpu.bus.win32;
    let mut at = ARENA.0;
    loop {
        let end = at.checked_add(len)?;
        if end > ARENA.1 {
            return None;
        }
        let taken = win32
            .sections
            .iter()
            .flatten()
            .map(|s| (s.base, s.end()))
            .chain(win32.processes.iter().flat_map(|p| {
                p.memory
                    .regions()
                    .iter()
                    .map(|r| (r.start, r.end()))
                    .collect::<Vec<_>>()
            }))
            .filter(|&(start, stop)| start < end && at < stop)
            .map(|(_, stop)| stop)
            .max();
        match taken {
            Some(stop) => at = stop.next_multiple_of(PAGE),
            None => return Some(at),
        }
    }
}

/// The size of a mapping of the file `sft` (DOS's open file): `len`, the
/// file made that long first when `grow` (with zeroes), or with `len`
/// None the file's size. Nothing is read: a page is read from the file
/// when it is first touched (win32/mapping.rs).
fn file_size(cpu: &mut Cpu, sft: u16, len: Option<u32>, grow: bool) -> Result<u32, u32> {
    let disk = &mut cpu.bus.disk;
    let position = disk
        .seek_file(sft, 0, 1)
        .map_err(|_| ERROR_INVALID_HANDLE)?;
    let size = disk
        .seek_file(sft, 0, 2)
        .map_err(|_| ERROR_INVALID_HANDLE)? as u32;
    let len = len.unwrap_or(size);
    if len > size {
        if !grow {
            let _ = disk.seek_file(sft, position as i64, 0);
            return Err(ERROR_ACCESS_DENIED);
        }
        let zeros = vec![0; (len - size) as usize];
        if disk.write_file(sft, &zeros).is_err() {
            let _ = disk.seek_file(sft, position as i64, 0);
            return Err(ERROR_ACCESS_DENIED);
        }
    }
    let _ = disk.seek_file(sft, position as i64, 0);
    Ok(len)
}

/// CreateFileMappingA(file, attributes, protect, size high, size low,
/// name): a mapping of the file, or with INVALID_HANDLE_VALUE of the swap
/// file, `size` bytes (a file's size with 0). A name another mapping has
/// gives that one, with ERROR_ALREADY_EXISTS.
pub(super) fn create_file_mapping_a(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[file, _, protect, size_high, size, name_at] = args else {
        unreachable!()
    };
    let name = match name_at {
        0 => None,
        at => Some(string_at(cpu, at)?),
    };
    sweep(cpu);
    if let Some(name) = &name
        && let Some(id) = object::objects(cpu).named(name)
    {
        if !matches!(
            object::objects(cpu).get(id).map(|o| &o.kind),
            Some(Kind::Mapping { .. })
        ) {
            set_error(cpu, ERROR_INVALID_HANDLE);
            return Some(0);
        }
        object::objects(cpu).hold(id);
        let handle = object::new_handle(cpu, id);
        set_error(cpu, ERROR_ALREADY_EXISTS);
        return Some(handle);
    }
    let access = protect & 0xFF;
    if ![PAGE_NOACCESS, PAGE_READONLY, PAGE_READWRITE, PAGE_WRITECOPY].contains(&access) {
        set_error(cpu, ERROR_INVALID_PARAMETER);
        return Some(0);
    }
    if size_high != 0 {
        set_error(cpu, ERROR_NOT_ENOUGH_MEMORY);
        return Some(0);
    }
    let (size, file) = if file == INVALID_HANDLE_VALUE {
        if size == 0 {
            set_error(cpu, ERROR_INVALID_PARAMETER);
            return Some(0);
        }
        (size, None)
    } else {
        let Some(id) = object::resolve(cpu, file) else {
            set_error(cpu, ERROR_INVALID_HANDLE);
            return Some(0);
        };
        // The file's entry in DOS's file table, and whether it was
        // opened for reading and for writing.
        let (sft, read, write) = match object::kind_of(cpu, file) {
            Some(Kind::File { sft, access, .. }) => (
                Some(sft),
                access & GENERIC_READ != 0,
                access & GENERIC_WRITE != 0,
            ),
            Some(Kind::Dos { handle }) => {
                let sft = sft_of_handle(cpu, handle);
                // What it was opened for: 0 reading, 1 writing, 2 both.
                let mode = sft
                    .and_then(|sft| cpu.bus.disk.open_mode(sft))
                    .map_or(0, |m| m & 3);
                (sft, mode != 1, mode != 0)
            }
            _ => (None, false, false),
        };
        let Some(sft) = sft else {
            set_error(cpu, ERROR_INVALID_HANDLE);
            return Some(0);
        };
        let allowed = match access {
            PAGE_READWRITE => read && write,
            _ => read,
        };
        if !allowed {
            set_error(cpu, ERROR_ACCESS_DENIED);
            return Some(0);
        }
        let len = (size != 0).then_some(size);
        let size = match file_size(cpu, sft, len, access == PAGE_READWRITE) {
            Ok(size) => size,
            Err(error) => {
                set_error(cpu, error);
                return Some(0);
            }
        };
        if size == 0 {
            set_error(cpu, ERROR_FILE_INVALID);
            return Some(0);
        }
        (size, Some((id, sft)))
    };
    let count = size.div_ceil(PAGE);
    let reserve = protect & SEC_RESERVE != 0 && file.is_none();
    system_section(cpu);
    let Some(base) = count.checked_mul(PAGE).and_then(|len| place(cpu, len)) else {
        set_error(cpu, ERROR_NOT_ENOUGH_MEMORY);
        return Some(0);
    };
    // A mapping of the swap file has its pages from the start, unless
    // they are only reserved; one of a file reads each from the file when
    // it is first touched (win32/mapping.rs).
    let mut pages = Vec::with_capacity(count as usize);
    if !reserve && file.is_none() {
        for _ in 0..count {
            let Some(phys) = memory::pool_page(&mut cpu.bus) else {
                for phys in pages {
                    memory::free_page(&mut cpu.bus, phys);
                }
                crate::win32::with_process(cpu, |p, bus| p.memory.ran_short(bus));
                set_error(cpu, ERROR_NOT_ENOUGH_MEMORY);
                return Some(0);
            };
            pages.push(phys);
        }
    } else {
        pages.resize(count as usize, 0);
    }
    if let Some((id, _)) = file {
        object::objects(cpu).hold(id);
    }
    let win32 = &mut cpu.bus.win32;
    let index = match win32.sections.iter().position(Option::is_none) {
        Some(i) => i,
        None => {
            win32.sections.push(None);
            win32.sections.len() - 1
        }
    };
    let object = win32.objects.add(
        Kind::Mapping {
            section: index as u32,
        },
        name,
    );
    win32.sections[index] = Some(Section {
        object,
        base,
        size,
        protect: access,
        reserve,
        pages,
        copies: Default::default(),
        file,
        views: Vec::new(),
    });
    let handle = object::new_handle(cpu, object);
    set_error(cpu, 0);
    Some(handle)
}

/// OpenFileMappingA(access, inherit, name): a handle of the mapping named
/// `name`.
pub(super) fn open_file_mapping_a(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if args[2] == 0 {
        set_error(cpu, ERROR_INVALID_PARAMETER);
        return Some(0);
    }
    let name = string_at(cpu, args[2])?;
    sweep(cpu);
    let objects = object::objects(cpu);
    match objects.named(&name) {
        Some(id) if matches!(objects.get(id).map(|o| &o.kind), Some(Kind::Mapping { .. })) => {
            objects.hold(id);
            Some(object::new_handle(cpu, id))
        }
        _ => {
            set_error(cpu, ERROR_FILE_NOT_FOUND);
            Some(0)
        }
    }
}

/// Map the pages of the section `index` into the running process, those
/// committed with `protect`, unless it has them already; with a view
/// that may write, the pages it has read only become writable.
fn map_into(cpu: &mut Cpu, index: usize, protect: u32) -> bool {
    let section = cpu.bus.win32.sections[index].clone().expect("a section");
    crate::win32::with_process(cpu, |p, bus| {
        let region = p.memory.region(section.base).cloned();
        match region {
            Some(r) if r.start == section.base && r.kind == MEM_MAPPED => {}
            Some(_) => return false,
            None => {
                let len = section.pages.len() as u32 * PAGE;
                let reserved = p
                    .memory
                    .reserve_view(section.base, len, SHARED, SYSTEM, MEM_MAPPED);
                if reserved.is_none() {
                    return false;
                }
            }
        }
        for (i, &phys) in section.pages.iter().enumerate() {
            let lin = section.base + i as u32 * PAGE;
            let entry = p.memory.entry(bus, lin).unwrap_or(0);
            if phys == 0 || (entry != 0 && protect != PAGE_READWRITE) {
                continue;
            }
            // A page the process has keeps its accessed and dirty bits,
            // which say whether the file's bytes are still its own
            // (`mapping::evict`).
            let used = if entry & !0xFFF == phys {
                entry & 0x60
            } else {
                0
            };
            p.memory
                .set_entry(bus, lin, phys | used | protection_bits(protect));
        }
        true
    })
}

/// MapViewOfFile(mapping, access, offset high, offset low, size): a view
/// of the mapping from the offset (a multiple of 64 KB), to its end with a
/// size of 0. FILE_MAP_WRITE needs a mapping with PAGE_READWRITE, and
/// FILE_MAP_COPY one with PAGE_WRITECOPY.
pub(super) fn map_view_of_file(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[handle, access, high, low, size] = args else {
        unreachable!()
    };
    map_view(cpu, handle, access, high, low, size, 0)
}

/// MapViewOfFileEx(..., address): the same, where the view goes, which on
/// Windows 95 can only be the mapping's own place.
pub(super) fn map_view_of_file_ex(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[handle, access, high, low, size, at] = args else {
        unreachable!()
    };
    map_view(cpu, handle, access, high, low, size, at)
}

fn map_view(
    cpu: &mut Cpu,
    handle: u32,
    access: u32,
    high: u32,
    offset: u32,
    size: u32,
    at: u32,
) -> Option<u32> {
    sweep(cpu);
    let Some(index) = section_of(cpu, handle) else {
        set_error(cpu, ERROR_INVALID_HANDLE);
        return Some(0);
    };
    let section = cpu.bus.win32.sections[index].clone().expect("a section");
    let copy = access == FILE_MAP_COPY;
    let write = !copy && access & FILE_MAP_WRITE != 0;
    let error = if (copy && section.protect != PAGE_WRITECOPY)
        || (write && section.protect != PAGE_READWRITE)
        || high != 0
        || offset >= section.size
        || size > section.size - offset
    {
        Some(ERROR_INVALID_PARAMETER)
    } else if !offset.is_multiple_of(GRANULARITY) {
        Some(ERROR_MAPPED_ALIGNMENT)
    } else if at != 0 && at != section.base + offset {
        Some(ERROR_INVALID_ADDRESS)
    } else {
        None
    };
    if let Some(error) = error {
        set_error(cpu, error);
        return Some(0);
    }
    let protect = match section.protect {
        PAGE_NOACCESS => PAGE_NOACCESS,
        _ if write || copy => PAGE_READWRITE,
        _ => PAGE_READONLY,
    };
    if !map_into(cpu, index, protect) {
        set_error(cpu, ERROR_NOT_ENOUGH_MEMORY);
        return Some(0);
    }
    let address = section.base + offset;
    let id = process(cpu).id;
    if let Some(section) = cpu.bus.win32.sections[index].as_mut() {
        section.views.push((id, address, protect));
    }
    // The process sees the system's own page below the mappings too,
    // unless memory of its own lies there.
    let system = cpu
        .bus
        .win32
        .sections
        .iter()
        .position(|s| s.as_ref().is_some_and(|s| is_system(s) && !s.viewed_by(id)));
    if let Some(system) = system
        && map_into(cpu, system, PAGE_READWRITE)
        && let Some(section) = cpu.bus.win32.sections[system].as_mut()
    {
        let base = section.base;
        section.views.push((id, base, PAGE_READWRITE));
    }
    cpu.tlb.flush();
    Some(address)
}

/// A view of the whole mapping `handle`, with write access, for GDI: its
/// address and the mapping's size, or None with the error set.
pub(super) fn dib_view(cpu: &mut Cpu, handle: u32) -> Option<(u32, u32)> {
    let size = section_of(cpu, handle)
        .and_then(|i| cpu.bus.win32.sections[i].as_ref())
        .map(|s| s.size);
    let Some(size) = size else {
        set_error(cpu, ERROR_INVALID_HANDLE);
        return None;
    };
    let at = map_view(cpu, handle, FILE_MAP_WRITE, 0, 0, 0, 0)?;
    (at != 0).then_some((at, size))
}

/// The section with a view of the running process at `at`.
fn view_at(cpu: &mut Cpu, at: u32) -> Option<usize> {
    let id = process(cpu).id;
    cpu.bus.win32.sections.iter().position(|s| {
        s.as_ref()
            .is_some_and(|s| !is_system(s) && s.views.iter().any(|&(p, a, _)| (p, a) == (id, at)))
    })
}

/// UnmapViewOfFile(address): the view there goes, written back to its
/// file; the mapping's pages leave the process with its last view.
pub(super) fn unmap_view_of_file(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let at = args[0];
    let Some(index) = view_at(cpu, at) else {
        set_error(cpu, ERROR_INVALID_ADDRESS);
        return Some(FALSE);
    };
    let id = process(cpu).id;
    write_back(cpu, index, 0..u32::MAX);
    let section = cpu.bus.win32.sections[index].as_mut().expect("found");
    let i = section
        .views
        .iter()
        .position(|&(p, a, _)| (p, a) == (id, at))
        .expect("found");
    section.views.remove(i);
    cpu.bus.win32.mappings_due = true;
    let last = !section.viewed_by(id);
    let (base, len) = (section.base, section.pages.len() as u32 * PAGE);
    if last {
        crate::win32::with_process(cpu, |p, bus| {
            // The pages stay the mapping's.
            for page in (base..base + len).step_by(PAGE as usize) {
                p.memory.take_entry(bus, page);
            }
            p.memory.unreserve(base);
        });
        cpu.tlb.flush();
    }
    sweep(cpu);
    Some(TRUE)
}

/// The part of a mapping of `size` bytes whose pages FlushViewOfFile
/// writes for `len` bytes from `first`, or None if it fails
/// (fixtures/probe-view-write-back). It is the whole pages that the range
/// touches, and a range past the last page fails. With a `len` of 0
/// Windows 98 SE counts the pages in the bytes from `first` to the end,
/// and starts at the page `first` is in, so that the last one can stay out.
fn flush_range(first: u32, len: u32, size: u32) -> Option<Range<u32>> {
    let start = first & !(PAGE - 1);
    let end = match len {
        0 => start + size.saturating_sub(first).next_multiple_of(PAGE),
        len => first.checked_add(len)?,
    };
    (len == 0 || end <= size.next_multiple_of(PAGE)).then_some(start..end)
}

/// FlushViewOfFile(address, size): write the pages of that range that a
/// view wrote to the mapping's file.
pub(super) fn flush_view_of_file(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let at = args[0];
    let id = process(cpu).id;
    // Windows 98 SE answers FALSE and ERROR_INVALID_ADDRESS for the
    // system's memory as for any address outside a view (`mapv3.c`).
    let found = cpu.bus.win32.sections.iter().position(|s| {
        s.as_ref()
            .is_some_and(|s| !is_system(s) && (s.base..s.end()).contains(&at) && s.viewed_by(id))
    });
    let range = found.and_then(|index| {
        let section = cpu.bus.win32.sections[index].as_ref()?;
        Some((index, flush_range(at - section.base, args[1], section.size)?))
    });
    match range {
        Some((index, range)) => {
            write_back(cpu, index, range);
            Some(TRUE)
        }
        None => {
            set_error(cpu, ERROR_INVALID_ADDRESS);
            Some(FALSE)
        }
    }
}

/// VirtualAlloc's MEM_COMMIT of the pages from `first` to `end` of a view
/// of a SEC_RESERVE mapping: the mapping gets pages there, which every
/// process with a view of it sees, the running one with `protect`. The
/// pages of a mapping of a file are committed already: those not read
/// from the file yet stay so.
pub(super) fn commit(cpu: &mut Cpu, first: u32, end: u32, protect: u32) -> Result<u32, u32> {
    let id = process(cpu).id;
    let index = cpu
        .bus
        .win32
        .sections
        .iter()
        .position(|s| {
            s.as_ref()
                .is_some_and(|s| s.base <= first && end <= s.end() && s.viewed_by(id))
        })
        .ok_or(ERROR_INVALID_ADDRESS)?;
    let found = cpu.bus.win32.sections[index].as_ref().expect("found");
    if is_system(found) {
        // Windows 98 SE commits the system's page before a small view
        // again and leaves it read/write, whatever the protection asked
        // for (`mapv2.c` and `mapv3.c`).
        return Ok(first);
    }
    let (base, of_file) = (found.base, found.file.is_some());
    let mut new = Vec::new();
    for page in (first..end).step_by(PAGE as usize) {
        let i = ((page - base) / PAGE) as usize;
        if of_file || cpu.bus.win32.sections[index].as_ref().expect("found").pages[i] != 0 {
            continue;
        }
        let Some(phys) = memory::pool_page(&mut cpu.bus) else {
            for (i, phys) in new {
                cpu.bus.win32.sections[index].as_mut().expect("found").pages[i] = 0;
                memory::free_page(&mut cpu.bus, phys);
            }
            crate::win32::with_process(cpu, |p, bus| p.memory.ran_short(bus));
            return Err(ERROR_NOT_ENOUGH_MEMORY);
        };
        cpu.bus.win32.sections[index].as_mut().expect("found").pages[i] = phys;
        new.push((i, phys));
    }
    let section = cpu.bus.win32.sections[index].clone().expect("found");
    let others = match section.protect {
        PAGE_NOACCESS => PAGE_NOACCESS,
        PAGE_READWRITE | PAGE_WRITECOPY => PAGE_READWRITE,
        _ => PAGE_READONLY,
    };
    let running = cpu.bus.win32.running;
    for p in 0..cpu.bus.win32.processes.len() {
        let pid = cpu.bus.win32.processes[p].id;
        if !section.viewed_by(pid) {
            continue;
        }
        let protect = if p == running { protect } else { others };
        let mut process = std::mem::take(&mut cpu.bus.win32.processes[p]);
        for page in (first..end).step_by(PAGE as usize) {
            let i = ((page - base) / PAGE) as usize;
            let entry = process.memory.entry(&cpu.bus, page).unwrap_or(0);
            let phys = section.pages[i];
            if phys != 0 && (entry == 0 || p == running) {
                // Accessed and dirty bits stay, as in `map_into`.
                let used = if entry & !0xFFF == phys {
                    entry & 0x60
                } else {
                    0
                };
                let entry = phys | used | protection_bits(protect);
                process.memory.set_entry(&mut cpu.bus, page, entry);
            }
        }
        cpu.bus.win32.processes[p] = process;
    }
    cpu.tlb.flush();
    Ok(first)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The pages Windows 98 SE wrote of a view of 7800h bytes, each of
    /// them changed, for the address and size FlushViewOfFile was given
    /// (fixtures/probe-view-write-back).
    #[test]
    fn a_flush_takes_the_pages_windows_98_takes() {
        const SIZE: u32 = 0x7800;
        let pages = |first, len| {
            let range = flush_range(first, len, SIZE)?;
            let written = (0..8).filter(|page| range.contains(&(page * PAGE)));
            Some(written.collect::<Vec<u32>>())
        };
        assert_eq!(pages(0, 0), Some((0..8).collect()));
        assert_eq!(pages(0x2000, 0x1000), Some(vec![2]));
        assert_eq!(pages(0x1800, 0x900), Some(vec![1, 2]));
        assert_eq!(pages(0x5800, 0), Some(vec![5, 6]));
        assert_eq!(pages(0x4000, 0x10_0000), None);
    }
}
