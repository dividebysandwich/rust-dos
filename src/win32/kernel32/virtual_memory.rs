//! Virtual memory (VirtualAlloc and its family), the IsBad*Ptr checks,
//! KERNEL32's memory copying functions and GetSystemInfo.
//!
//! A region is reserved at a multiple of 64 KB, a whole number of pages
//! long, in the private arena (4 MB to 2 GB). Its pages are committed
//! one by one, each with a protection (a PAGE_ value) that its page table
//! entry keeps. A page is committed in the page file and gets its
//! physical page when it is first touched (`memory::page_in`); one with
//! PAGE_NOACCESS has it in an entry that isn't present, or stays in the
//! page file, so touching it faults. Where Windows 95's answers
//! differ from NT's these are Windows 95's: VirtualQuery says
//! PAGE_NOACCESS for reserved pages, a size of 0 is ERROR_NOT_ENOUGH_MEMORY,
//! MEM_RESET and PAGE_GUARD aren't there (ERROR_INVALID_PARAMETER), and so
//! is protecting pages that aren't committed.

use super::{ERROR_INVALID_PARAMETER, ERROR_NOT_ENOUGH_MEMORY, FALSE, TRUE, set_error};
use crate::bus::Bus;
use crate::cpu::{Cpu, CpuModel};
use crate::win32::memory::{
    GRANULARITY, MEM_IMAGE, MEM_MAPPED, MEM_PRIVATE, Memory, PAGE, PAGE_EXECUTE, PAGE_EXECUTE_READ,
    PAGE_EXECUTE_READWRITE, PAGE_EXECUTE_WRITECOPY, PAGE_NOACCESS, PAGE_READONLY, PAGE_READWRITE,
    PAGE_WRITECOPY, PRESENT, PRIVATE, SHARED, SYSTEM, USER, WRITABLE, is_paged, protection,
    protection_bits,
};
use crate::win32::object::{self, Kind};
use crate::win32::{Process, mapping, running};

/// VirtualAlloc's and VirtualFree's types.
const MEM_COMMIT: u32 = 0x1000;
const MEM_RESERVE: u32 = 0x2000;
const MEM_DECOMMIT: u32 = 0x4000;
const MEM_RELEASE: u32 = 0x8000;
const MEM_FREE: u32 = 0x1_0000;
const MEM_RESET: u32 = 0x8_0000;
const MEM_TOP_DOWN: u32 = 0x10_0000;
/// The modifier of a protection Windows 95 takes (and ignores).
const PAGE_NOCACHE: u32 = 0x200;

const ERROR_INVALID_ADDRESS: u32 = 487;
const ERROR_BAD_LENGTH: u32 = 24;

/// The size of a MEMORY_BASIC_INFORMATION and a SYSTEM_INFO.
const MEMORY_BASIC_INFORMATION: u32 = 28;
const SYSTEM_INFO: u32 = 36;

/// Whether `protect` is a protection VirtualAlloc and VirtualProtect
/// take: one PAGE_ value, perhaps with PAGE_NOCACHE. Windows 98 SE
/// refuses the copy-on-write ones, PAGE_WRITECOPY and
/// PAGE_EXECUTE_WRITECOPY, with ERROR_INVALID_PARAMETER in both
/// (fixtures/probe-virtual-protect).
pub(super) fn valid_protection(protect: u32) -> bool {
    let copy = matches!(protect & 0xFF, PAGE_WRITECOPY | PAGE_EXECUTE_WRITECOPY);
    (protect & 0xFF).count_ones() == 1 && protect & !(0xFF | PAGE_NOCACHE) == 0 && !copy
}

/// The protection Windows 98 SE keeps for pages protected with
/// `protect`, or allocated with it by VirtualAlloc, which VirtualProtect
/// and VirtualQuery give back, AllocationProtect included. Its pages
/// have no execute permission of their own: PAGE_EXECUTE and
/// PAGE_EXECUTE_READ read back as PAGE_READONLY, PAGE_EXECUTE_READWRITE
/// as PAGE_READWRITE (fixtures/probe-virtual-protect). PAGE_NOCACHE is
/// dropped, which the probe shows for VirtualProtect. The probe doesn't
/// show VirtualAlloc's MEM_COMMIT of pages already reserved, with an
/// execute protection, or of a SEC_RESERVE mapping's view, which take
/// the same value here. VirtualProtect and VirtualAlloc store this
/// value, so no page holds an execute protection.
fn kept_protection(protect: u32) -> u32 {
    match protect & 0xFF {
        PAGE_EXECUTE | PAGE_EXECUTE_READ => PAGE_READONLY,
        PAGE_EXECUTE_READWRITE => PAGE_READWRITE,
        other => other,
    }
}

/// The pages from `at` to `at + len` (rounded out to whole pages), as
/// (first, end); None when that wraps past 4 GB.
fn page_range(at: u32, len: u32) -> Option<(u32, u32)> {
    let end = (at as u64 + len as u64).next_multiple_of(PAGE as u64);
    (end <= u32::MAX as u64 + 1 - PAGE as u64).then_some((at & !(PAGE - 1), end as u32))
}

/// Drop the running thread's translations of the pages from `first` to
/// `end`, whose entries changed.
fn flush(cpu: &mut Cpu, first: u32, end: u32) {
    if end - first > 64 * PAGE {
        cpu.tlb.flush();
    } else {
        for page in (first..end).step_by(PAGE as usize) {
            cpu.tlb.flush_page(page);
        }
    }
}

/// Commit the pages from `first` to `end` with the protection `protect`,
/// in the page file until they are touched (`Memory::commit_paged`);
/// those committed already get it. With no room for the new ones in the
/// pool and the page file together, nothing changes and it fails.
fn commit(memory: &mut Memory, bus: &mut Bus, first: u32, end: u32, protect: u32) -> bool {
    let (new, committed): (Vec<u32>, Vec<u32>) = (first..end)
        .step_by(PAGE as usize)
        .partition(|&page| memory.entry(bus, page).unwrap_or(0) == 0);
    let room = bus.win32.pool.as_ref().map_or(0, |p| p.commit_room());
    if new.len() as u32 > room {
        memory.ran_short(bus);
        return false;
    }
    for (i, &page) in new.iter().enumerate() {
        if memory.commit_paged(bus, page, PAGE, protect).is_none() {
            for &page in &new[..i] {
                memory.unmap(bus, page);
            }
            return false;
        }
    }
    for page in committed {
        memory.set_protection(bus, page, protect);
    }
    true
}

/// VirtualAlloc(address, size, type, protect): reserve a region
/// (MEM_RESERVE, or MEM_COMMIT with no address), commit pages of one
/// (MEM_COMMIT), or both. The region's or the pages' address.
pub(super) fn virtual_alloc(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[at, size, kind, protect] = args else {
        unreachable!()
    };
    let error = if kind & MEM_RESET != 0
        || kind & !(MEM_COMMIT | MEM_RESERVE | MEM_TOP_DOWN) != 0
        || kind & (MEM_COMMIT | MEM_RESERVE) == 0
        || !valid_protection(protect)
    {
        Some(ERROR_INVALID_PARAMETER)
    } else if size == 0 {
        Some(ERROR_NOT_ENOUGH_MEMORY)
    } else {
        None
    };
    if let Some(error) = error {
        set_error(cpu, error);
        return Some(0);
    }
    let Some((first, end)) = page_range(at, size) else {
        set_error(cpu, ERROR_INVALID_PARAMETER);
        return Some(0);
    };
    if first >= SYSTEM {
        set_error(cpu, ERROR_INVALID_ADDRESS);
        return Some(0);
    }
    let protect = kept_protection(protect);
    if kind & MEM_RESERVE == 0 && at != 0 {
        let region = crate::win32::process(cpu).memory.region(first).cloned();
        if region.is_some_and(|r| r.kind == MEM_MAPPED) {
            // A view of a mapping made with SEC_RESERVE.
            let committed = super::mapping::commit(cpu, first, end, protect);
            return Some(committed.unwrap_or_else(|error| {
                set_error(cpu, error);
                0
            }));
        }
    }
    let result = crate::win32::with_process(cpu, |p, bus| {
        if kind & MEM_RESERVE != 0 || at == 0 {
            let (place, len) = match at {
                0 => (None, end - first),
                _ => (
                    Some(at & !(GRANULARITY - 1)),
                    end - (at & !(GRANULARITY - 1)),
                ),
            };
            let Some(start) =
                p.memory
                    .reserve_region(place, len, PRIVATE, SHARED, protect, MEM_PRIVATE)
            else {
                return Err(ERROR_NOT_ENOUGH_MEMORY);
            };
            if kind & MEM_COMMIT != 0 && !commit(&mut p.memory, bus, start, start + len, protect) {
                p.memory.unreserve(start);
                return Err(ERROR_NOT_ENOUGH_MEMORY);
            }
            return Ok(start);
        }
        match p.memory.region(first) {
            Some(r) if end <= r.end() => {}
            _ => return Err(ERROR_NOT_ENOUGH_MEMORY),
        }
        if !commit(&mut p.memory, bus, first, end, protect) {
            return Err(ERROR_NOT_ENOUGH_MEMORY);
        }
        Ok(first)
    });
    match result {
        Ok(address) => {
            if kind & MEM_RESERVE == 0 && at != 0 {
                // (Pages committed before may have a new protection.)
                flush(cpu, first, end);
            }
            Some(address)
        }
        Err(error) => {
            set_error(cpu, error);
            Some(0)
        }
    }
}

/// VirtualFree(address, size, type): decommit pages (MEM_DECOMMIT, with a
/// size of 0 to the region's end), or release the region starting at
/// `address` (MEM_RELEASE, with a size of 0) and its pages.
pub(super) fn virtual_free(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[at, size, kind] = args else {
        unreachable!()
    };
    let result = crate::win32::with_process(cpu, |p, bus| {
        let region = p.memory.region(at).cloned().ok_or(ERROR_INVALID_ADDRESS)?;
        if region.kind != MEM_PRIVATE {
            return Err(ERROR_INVALID_PARAMETER);
        }
        let (first, end) = match kind {
            MEM_RELEASE if size != 0 => return Err(ERROR_INVALID_PARAMETER),
            MEM_RELEASE if at != region.start => return Err(ERROR_INVALID_ADDRESS),
            MEM_RELEASE => (region.start, region.end()),
            MEM_DECOMMIT if size == 0 => (at & !(PAGE - 1), region.end()),
            MEM_DECOMMIT => match page_range(at, size) {
                Some((first, end)) if end <= region.end() => (first, end),
                _ => return Err(ERROR_INVALID_PARAMETER),
            },
            _ => return Err(ERROR_INVALID_PARAMETER),
        };
        for page in (first..end).step_by(PAGE as usize) {
            p.memory.unmap(bus, page);
        }
        if kind == MEM_RELEASE {
            p.memory.unreserve(region.start);
            // A block of the heap that had the region to itself
            // (`Heap::adopt`) goes with it, whoever releases it.
            p.heap.disown(region.start);
        }
        Ok((first, end))
    });
    match result {
        Ok((first, end)) => {
            flush(cpu, first, end);
            Some(TRUE)
        }
        Err(error) => {
            set_error(cpu, error);
            Some(FALSE)
        }
    }
}

/// The place of the process a handle names, if it runs.
fn process_of(cpu: &mut Cpu, handle: u32) -> Option<usize> {
    let Some(Kind::Process { id, .. }) = object::kind_of(cpu, handle) else {
        return None;
    };
    cpu.bus.win32.processes.iter().position(|p| p.id == id)
}

/// Run `f` with the process at `index` and the bus.
fn with_process_at<T>(
    cpu: &mut Cpu,
    index: usize,
    f: impl FnOnce(&mut Process, &mut Bus) -> T,
) -> T {
    let mut process = std::mem::take(&mut cpu.bus.win32.processes[index]);
    let result = f(&mut process, &mut cpu.bus);
    cpu.bus.win32.processes[index] = process;
    result
}

/// VirtualProtect's work on the process at `index`: give the committed
/// pages from `at` to `at + size` the protection `protect`, the old one
/// (the first page's) written to `old`.
fn protect(cpu: &mut Cpu, index: usize, at: u32, size: u32, protect: u32, old: u32) -> Option<u32> {
    let range = page_range(at, size.max(1));
    let found = with_process_at(cpu, index, |p, bus| {
        let (first, end) = range?;
        let region = p.memory.region(first)?;
        if end > region.end() {
            return None;
        }
        // The pages of a view of a file not read yet are committed, with
        // the view's protection.
        let states: Option<Vec<u32>> = (first..end)
            .step_by(PAGE as usize)
            .map(|page| {
                protection(p.memory.entry(bus, page).unwrap_or(0))
                    .or_else(|| mapping::unread_protection(bus, p, page))
            })
            .collect();
        states?.first().copied()
    });
    if !valid_protection(protect) || old == 0 {
        set_error(cpu, ERROR_INVALID_PARAMETER);
        return Some(FALSE);
    }
    let Some(previous) = found else {
        set_error(cpu, ERROR_INVALID_PARAMETER);
        return Some(FALSE);
    };
    cpu.bus.guest_write_32(old, previous);
    if cpu.bus.guest_faulted() {
        return None;
    }
    let (first, end) = range.expect("checked");
    for page in (first..end).step_by(PAGE as usize) {
        // A page of a view of a file not read yet is read first, to take
        // the protection, one page at a time. Reading a later page may
        // evict an earlier one only if it kept the view's protection,
        // which it has again when it is read again (`mapping::evict`).
        mapping::fault_in_process(cpu, index, page);
        with_process_at(cpu, index, |p, bus| {
            p.memory.set_protection(bus, page, kept_protection(protect))
        });
    }
    if index == cpu.bus.win32.running {
        flush(cpu, first, end);
    }
    // Windows 98 SE returns the first page's old protection, which is
    // never 0, where Microsoft's VirtualProtect reference (Return value)
    // promises only a nonzero value (fixtures/probe-virtual-protect).
    Some(previous)
}

/// VirtualProtect(address, size, protect, old).
pub(super) fn virtual_protect(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[at, size, new, old] = args else {
        unreachable!()
    };
    let index = cpu.bus.win32.running;
    protect(cpu, index, at, size, new, old)
}

/// VirtualProtectEx(process, address, size, protect, old).
pub(super) fn virtual_protect_ex(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[handle, at, size, new, old] = args else {
        unreachable!()
    };
    let Some(index) = process_of(cpu, handle) else {
        set_error(cpu, super::ERROR_INVALID_HANDLE);
        return Some(FALSE);
    };
    protect(cpu, index, at, size, new, old)
}

/// What VirtualQuery says of `at` in the memory of `process`: the
/// MEMORY_BASIC_INFORMATION of the run of pages from its page with the same
/// state and protection. A page of a view of a file is committed before
/// it is read from the file. Free memory has no protection: Windows 98 SE
/// leaves that field of the structure alone, and so does `query_into`.
fn query(process: &Process, bus: &Bus, at: u32) -> [u32; 7] {
    let memory = &process.memory;
    let page = at & !(PAGE - 1);
    let Some(region) = memory.region(page) else {
        // Free: up to the next region, or the end of the arena. As on
        // Windows 98 SE (`fixtures/probe-win32-first-megabytes`), the type
        // is that of private memory, and the AllocationBase is where the
        // free block begins, but 0 below 4 MB.
        let (arena, arena_end) = match page {
            0..PRIVATE => (0, PRIVATE),
            PRIVATE..SHARED => (PRIVATE, SHARED),
            _ => (SHARED, SYSTEM),
        };
        let begin = memory
            .regions()
            .iter()
            .map(|r| r.end())
            .take_while(|&end| end <= page)
            .last()
            .map_or(arena, |end| end.max(arena));
        let end = memory
            .regions()
            .iter()
            .map(|r| r.start)
            .find(|&start| start > page)
            .map_or(arena_end, |start| start.min(arena_end));
        return [page, begin, 0, end - page, MEM_FREE, 0, MEM_PRIVATE];
    };
    let state = |page: u32| {
        protection(memory.entry(bus, page).unwrap_or(0))
            .or_else(|| mapping::unread_protection(bus, process, page))
    };
    let first = state(page);
    let mut end = page + PAGE;
    while end < region.end() && state(end) == first {
        end += PAGE;
    }
    // Windows 95's views of mappings are memory of the shared arena
    // reserved with PAGE_NOACCESS. Windows 98 SE calls the program's
    // image private memory reserved with PAGE_NOACCESS too, the pages
    // after SizeOfImage up to the next 64 KB included
    // (fixtures/probe-virtual-protect). A DLL's image is taken to be
    // the same, which the probes don't show.
    let (allocation, kind) = match (region.kind, region.protect) {
        (MEM_MAPPED | MEM_IMAGE, _) => (PAGE_NOACCESS, MEM_PRIVATE),
        (kind, 0) => (PAGE_READWRITE, kind),
        (kind, protect) => (protect, kind),
    };
    let (state, protect) = match first {
        Some(protect) => (MEM_COMMIT, protect),
        None => (MEM_RESERVE, PAGE_NOACCESS),
    };
    [
        page,
        region.start,
        allocation,
        end - page,
        state,
        protect,
        kind,
    ]
}

/// VirtualQuery's work on the process at `index`.
fn query_into(cpu: &mut Cpu, index: usize, at: u32, buffer: u32, len: u32) -> Option<u32> {
    if len < MEMORY_BASIC_INFORMATION {
        set_error(cpu, ERROR_BAD_LENGTH);
        return Some(0);
    }
    if at >= SYSTEM {
        set_error(cpu, ERROR_INVALID_PARAMETER);
        return Some(0);
    }
    let info = with_process_at(cpu, index, |p, bus| query(p, bus, at));
    let free = info[4] == MEM_FREE;
    for (i, value) in info.into_iter().enumerate() {
        if free && i == 5 {
            continue; // The protection, which free memory hasn't.
        }
        cpu.bus
            .guest_write_32(buffer.wrapping_add(4 * i as u32), value);
    }
    if cpu.bus.guest_faulted() {
        return None;
    }
    Some(MEMORY_BASIC_INFORMATION)
}

/// VirtualQuery(address, info, length): a MEMORY_BASIC_INFORMATION of the
/// pages from `address` on that are alike; its size.
pub(super) fn virtual_query(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[at, buffer, len] = args else {
        unreachable!()
    };
    let index = cpu.bus.win32.running;
    query_into(cpu, index, at, buffer, len)
}

/// VirtualQueryEx(process, address, info, length).
pub(super) fn virtual_query_ex(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[handle, at, buffer, len] = args else {
        unreachable!()
    };
    let Some(index) = process_of(cpu, handle) else {
        set_error(cpu, super::ERROR_INVALID_HANDLE);
        return Some(0);
    };
    query_into(cpu, index, at, buffer, len)
}

/// VirtualLock and VirtualUnlock: pages are never swapped out, so there
/// is nothing to do.
pub(super) fn virtual_lock(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(TRUE)
}

/// Whether the program may read (or with `write` write) the page at
/// `page`, by its page table entry: no page fault is recorded. A page of
/// a view of a file not read yet, or one in the page file, is there to
/// the program as its protection allows, since touching it brings it in.
fn page_allows(cpu: &Cpu, page: u32, write: bool) -> bool {
    let Some(process) = running(cpu) else {
        return false;
    };
    let entry = process.memory.entry(&cpu.bus, page).unwrap_or(0);
    let entry = match mapping::unread_protection(&cpu.bus, process, page) {
        Some(protect) => protection_bits(protect),
        None if is_paged(entry) => protection(entry).map_or(0, protection_bits),
        None => entry,
    };
    let needed = PRESENT | USER | if write { WRITABLE } else { 0 };
    entry & needed == needed
}

/// Whether the program may reach the `len` bytes at `at`.
pub(crate) fn allows(cpu: &Cpu, at: u32, len: u32, write: bool) -> bool {
    if len == 0 {
        return true;
    }
    let Some(last) = at.checked_add(len - 1) else {
        return false;
    };
    (at & !(PAGE - 1)..=last)
        .step_by(PAGE as usize)
        .all(|page| page_allows(cpu, page, write))
}

/// IsBadReadPtr(address, size) and IsBadHugeReadPtr: whether a byte of
/// it can't be read.
pub(super) fn is_bad_read_ptr(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(!allows(cpu, args[0], args[1], false) as u32)
}

/// IsBadWritePtr(address, size) and IsBadHugeWritePtr.
pub(super) fn is_bad_write_ptr(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(!allows(cpu, args[0], args[1], true) as u32)
}

/// IsBadCodePtr(address): whether its byte can't be read.
pub(super) fn is_bad_code_ptr(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(!allows(cpu, args[0], 1, false) as u32)
}

/// Whether a string of `unit`-byte characters at `at`, up to its 0 or
/// `max` characters, can't be read.
pub(in crate::win32) fn bad_string(cpu: &mut Cpu, at: u32, max: u32, unit: u32) -> u32 {
    for i in 0..max {
        let Some(char_at) = at.checked_add(i * unit) else {
            return TRUE;
        };
        let mut value = 0;
        for byte in 0..unit {
            let Some(lin) = char_at.checked_add(byte) else {
                return TRUE;
            };
            if !page_allows(cpu, lin & !(PAGE - 1), false) {
                return TRUE;
            }
            // A page of a view of a file is read from it here, or the
            // call runs again once a page fault has read it.
            value |= (cpu.bus.guest_read_8(lin) as u32) << (8 * byte);
            if cpu.bus.guest_faulted() {
                return TRUE;
            }
        }
        if value == 0 {
            break;
        }
    }
    FALSE
}

/// IsBadStringPtrA(address, max).
pub(super) fn is_bad_string_ptr_a(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(bad_string(cpu, args[0], args[1], 1))
}

/// IsBadStringPtrW(address, max), which Windows 95 has.
pub(super) fn is_bad_string_ptr_w(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(bad_string(cpu, args[0], args[1], 2))
}

/// RtlMoveMemory(to, from, length): a copy that may overlap.
pub(super) fn rtl_move_memory(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[to, from, len] = args else {
        unreachable!()
    };
    if !cpu.bus.guest_probe(from, len as usize, false)
        || !cpu.bus.guest_probe(to, len as usize, true)
    {
        return None;
    }
    let mut data = vec![0; len as usize];
    cpu.bus.guest_read_bytes(from, &mut data);
    if cpu.bus.guest_faulted() {
        return None;
    }
    cpu.bus.guest_write_bytes(to, &data);
    Some(0)
}

/// RtlFillMemory(to, length, byte).
pub(super) fn rtl_fill_memory(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[to, len, fill] = args else {
        unreachable!()
    };
    cpu.bus.guest_fill(to, len as usize, fill as u8);
    Some(0)
}

/// RtlZeroMemory(to, length).
pub(super) fn rtl_zero_memory(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[to, len] = args else { unreachable!() };
    cpu.bus.guest_fill(to, len as usize, 0);
    Some(0)
}

/// GetSystemInfo(info): one Intel processor of the type the machine has
/// (386, 486 or, for a Pentium and later, 586: Windows 95 leaves the
/// level and revision 0), 4 KB pages, 64 KB granularity and the private
/// arena's addresses.
pub(super) fn get_system_info(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let at = args[0];
    let processor = match cpu.model {
        CpuModel::I386 => 386,
        CpuModel::I486 => 486,
        _ => 586,
    };
    let fields = [
        0, // PROCESSOR_ARCHITECTURE_INTEL
        PAGE,
        PRIVATE,
        SHARED - 1,
        1,
        1,
        processor,
        GRANULARITY,
        0, // wProcessorLevel and wProcessorRevision
    ];
    debug_assert_eq!(fields.len() as u32 * 4, SYSTEM_INFO);
    for (i, value) in fields.into_iter().enumerate() {
        cpu.bus.guest_write_32(at.wrapping_add(4 * i as u32), value);
    }
    if cpu.bus.guest_faulted() {
        return None;
    }
    Some(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::win32::loader::TIB_LAST_ERROR;
    use crate::win32::memory::init_test_pool;

    /// Free memory as Windows 98 SE answers for it
    /// (`fixtures/probe-win32-first-megabytes`): VirtualQuery gives where
    /// the free block begins and MEM_PRIVATE, up to 4 MB or the shared
    /// arena, also where a program can read, and leaves the protection
    /// alone. VirtualAlloc of an address it can't have fails with
    /// ERROR_NOT_ENOUGH_MEMORY, and in the system's arena with
    /// ERROR_INVALID_ADDRESS.
    #[test]
    fn free_memory_and_refused_addresses_answer_as_on_windows_98() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        cpu.bus.set_a20(true);
        init_test_pool(&mut cpu.bus);
        let mut memory = Memory::new(&mut cpu.bus).expect("a page directory");
        let tib = 0x50_0000;
        memory
            .reserve(Some(tib), PAGE, PRIVATE, SHARED)
            .expect("room");
        let page = memory.page(&mut cpu.bus).expect("a page");
        memory.map(&mut cpu.bus, tib, page, WRITABLE).expect("room");
        let process = Process {
            memory,
            tib,
            ..Process::default()
        };
        cpu.bus.guest_paging = Some(crate::cpu::paging::GuestPaging {
            cr3: process.memory.cr3,
            user: false,
            write_protect: false,
            pse: false,
        });
        cpu.bus.win32.processes.push(process);
        let after = tib + GRANULARITY; // `reserve` takes whole 64 KB.
        let buffer = tib + 0x800;
        for (at, begin, end) in [
            (0, 0, PRIVATE),
            (0x10_F000, 0, PRIVATE),
            (0x1A_0000, 0, PRIVATE),
            (after, after, SHARED),
            (0x3000_0000, after, SHARED),
        ] {
            for i in 0..7 {
                cpu.bus.guest_write_32(buffer + 4 * i, 0xCCCC_CCCC);
            }
            let len = virtual_query(&mut cpu, &[at, buffer, MEMORY_BASIC_INFORMATION]);
            assert_eq!(len, Some(MEMORY_BASIC_INFORMATION), "{at:X}");
            let got: [u32; 7] =
                std::array::from_fn(|i| cpu.bus.guest_read_32(buffer + 4 * i as u32));
            let left = 0xCCCC_CCCC;
            let want = [at, begin, 0, end - at, MEM_FREE, left, MEM_PRIVATE];
            assert_eq!(got, want, "{at:X}");
        }
        for (at, want) in [
            (0x1000, ERROR_NOT_ENOUGH_MEMORY),
            (0x1_0000, ERROR_NOT_ENOUGH_MEMORY),
            (0x10_0000, ERROR_NOT_ENOUGH_MEMORY),
            (0x1A_0000, ERROR_NOT_ENOUGH_MEMORY),
            (0x3F_0000, ERROR_NOT_ENOUGH_MEMORY),
            (SYSTEM, ERROR_INVALID_ADDRESS),
            (0xFFFF_0000, ERROR_INVALID_ADDRESS),
        ] {
            for kind in [MEM_RESERVE, MEM_COMMIT, MEM_RESERVE | MEM_COMMIT] {
                let got = virtual_alloc(&mut cpu, &[at, PAGE, kind, PAGE_READWRITE]);
                assert_eq!(got, Some(0), "{at:X}, {kind:X}");
                assert!(!cpu.bus.guest_faulted(), "{at:X}, {kind:X}");
                let error = cpu.bus.guest_read_32(tib + TIB_LAST_ERROR);
                assert_eq!(error, want, "{at:X}, {kind:X}");
            }
        }
    }
}
