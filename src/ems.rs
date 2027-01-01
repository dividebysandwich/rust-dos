//! Expanded memory (LIM EMS 4.0, INT 67h), as EMM386 provides it: 16 KB
//! logical pages in handles, mapped four at a time into the page frame at
//! E000h. Programs find the driver by the name "EMMXXXX0" in the device
//! header at offset 0Ah of INT 67h's segment, or by opening that device.
//!
//! The logical pages live in extended memory, taken from the same pool as
//! XMS (see xms.rs). Mapping a page copies it into the frame, and mapping
//! another over it copies it back: instruction fetch and DMA read RAM
//! directly, so the frame has to hold the page itself. The one thing this
//! doesn't do as the hardware does is alias: a logical page mapped into two
//! physical pages at once is two copies. What the program writes through
//! one shows in the other only once one of them is mapped over, or a
//! function 57h move or exchange runs: then the bytes written through each
//! go back to the logical page and into the other copies (see
//! `Ems::write_back`). Where the program wrote one byte through both, the
//! copy whose bytes go back first wins, whichever write came last.
//!
//! With expanded memory on, DOS runs in virtual-8086 mode under the
//! built-in monitor (v86mon.rs), as under EMM386, which provides VCPI
//! (AH=DEh, vcpi.rs) for DOS extenders.

use crate::bus::Bus;
use crate::cpu::Cpu;
use iced_x86::Register;
use std::collections::HashMap;

/// The page frame's segment, and its four physical pages.
pub const FRAME_SEGMENT: u16 = 0xE000;
const FRAME: usize = (FRAME_SEGMENT as usize) << 4;
pub const PAGE: usize = 0x4000;
pub const FRAME_PAGES: usize = 4;
/// The driver's device name, which programs look for.
pub const DEVICE_NAME: &[u8; 8] = b"EMMXXXX0";
/// Where the device header is, in the BIOS ROM at F000:0000, so the name
/// is at F000:000A, INT 67h's segment.
const DEVICE_HEADER: usize = 0xF0000;
/// The device's header as a far pointer, for the file table.
pub const DEVICE_POINTER: u32 = 0xF000_0000;
/// A RETF for the device's strategy and interrupt entries, after its header.
const DEVICE_RETF: u16 = 0x0012;
/// Handles, the system's handle 0 among them.
const MAX_HANDLES: usize = 255;
/// The size of a page map (functions 4Eh): a handle and a logical page for
/// each physical page.
const MAP_SIZE: u8 = (FRAME_PAGES * 4) as u8;

// Status codes, returned in AH.
const OK: u8 = 0x00;
const INVALID_HANDLE: u8 = 0x83;
const UNDEFINED_FUNCTION: u8 = 0x84;
const NO_HANDLES: u8 = 0x85;
const MAP_CONTEXT: u8 = 0x86;
const TOO_MANY_PAGES: u8 = 0x87;
const NOT_ENOUGH_PAGES: u8 = 0x88;
const ZERO_PAGES: u8 = 0x89;
const LOGICAL_PAGE: u8 = 0x8A;
const PHYSICAL_PAGE: u8 = 0x8B;
const MAP_SAVED: u8 = 0x8D;
const MAP_NOT_SAVED: u8 = 0x8E;
const SUBFUNCTION: u8 = 0x8F;
const NON_VOLATILE: u8 = 0x91;
const MOVE_OVERLAP: u8 = 0x92;
const REGION_TOO_LONG: u8 = 0x93;
const PAGE_OFFSET: u8 = 0x95;
const REGION_OVER_1MB: u8 = 0x96;
const EXCHANGE_OVERLAP: u8 = 0x97;
const MEMORY_TYPE: u8 = 0x98;
const NAME_NOT_FOUND: u8 = 0xA0;
const NAME_EXISTS: u8 = 0xA1;
const ADDRESS_WRAP: u8 = 0xA2;

/// A handle's logical pages, by their addresses in extended memory, and
/// its name (function 53h).
#[derive(Clone, Debug, Default)]
struct Handle {
    pages: Vec<u32>,
    name: [u8; 8],
}

/// What each physical page shows: a handle's logical page, or nothing.
type Map = [Option<(u16, u16)>; FRAME_PAGES];

/// The expanded memory manager.
#[derive(Clone, Debug)]
pub struct Ems {
    /// Handles by number; handle 0, the system's, is always there.
    handles: Vec<Option<Handle>>,
    mapped: Map,
    /// The maps saved with function 47h, by the handle they were saved for.
    saved: HashMap<u16, Map>,
    /// Windows' 386 enhanced mode took the page frame over (`hand_over`),
    /// and the pages mapped in it are at home until it exits.
    handed_over: bool,
}

impl Default for Ems {
    fn default() -> Self {
        Self::new()
    }
}

impl Ems {
    /// Whether a program has a page mapped into the page frame.
    pub fn maps(&self) -> bool {
        self.mapped.iter().any(Option::is_some)
    }

    pub fn new() -> Self {
        Self { handles: vec![Some(Handle::default())], mapped: [None; FRAME_PAGES], saved: HashMap::new(), handed_over: false }
    }

    /// The open handles: number, logical pages and name, for debuggers.
    pub fn handles(&self) -> Vec<(u16, usize, String)> {
        self.handles
            .iter()
            .enumerate()
            .filter_map(|(i, h)| {
                h.as_ref().map(|h| (i as u16, h.pages.len(), String::from_utf8_lossy(&h.name).trim_end_matches('\0').to_string()))
            })
            .collect()
    }

    fn handle(&self, handle: u16) -> Option<&Handle> {
        self.handles.get(handle as usize)?.as_ref()
    }

    fn handle_mut(&mut self, handle: u16) -> Option<&mut Handle> {
        self.handles.get_mut(handle as usize)?.as_mut()
    }

    fn open_handles(&self) -> usize {
        self.handles.iter().flatten().count()
    }

    /// Where logical page `page` of `handle` is now: in the page frame
    /// while mapped, else in extended memory.
    fn live_addr(&self, handle: u16, page: u16) -> Option<usize> {
        if let Some(slot) = self.mapped.iter().position(|&m| m == Some((handle, page))) {
            return Some(FRAME + slot * PAGE);
        }
        self.handle(handle)?.pages.get(page as usize).map(|&addr| addr as usize)
    }

    /// Copy what physical page `slot` shows back to its logical page.
    ///
    /// A logical page shown in other physical pages too has a copy in
    /// each, all made from the logical page, so where a copy differs
    /// from it the program wrote through that physical page. Only those
    /// bytes go back, and into the other copies as well: a copy that was
    /// only read must not put back the contents the page had when it was
    /// mapped over what the program wrote through another.
    fn write_back(&self, bus: &mut Bus, slot: usize) {
        let Some(target) = self.mapped[slot] else { return };
        let Some(&home) = self.handle(target.0).and_then(|h| h.pages.get(target.1 as usize)) else { return };
        let (from, home) = (FRAME + slot * PAGE, home as usize);
        let aliases: Vec<usize> =
            (0..FRAME_PAGES).filter(|&o| o != slot && self.mapped[o] == Some(target)).map(|o| FRAME + o * PAGE).collect();
        if aliases.is_empty() {
            bus.copy_ram(from, home, PAGE);
            return;
        }
        let ram = bus.ram();
        let (Some(copy), Some(page)) = (ram.get(from..from + PAGE), ram.get(home..home + PAGE)) else { return };
        let written: Vec<(usize, u8)> =
            copy.iter().zip(page).enumerate().filter(|(_, (c, p))| c != p).map(|(i, (&c, _))| (i, c)).collect();
        for to in std::iter::once(home).chain(aliases) {
            for &(i, value) in &written {
                bus.write_8(to + i, value);
            }
        }
    }

    /// Bring the copies of every logical page shown in more than one
    /// physical page in line, each with what was written through the
    /// others, so function 57h finds the page's latest contents in the
    /// first copy, and what it writes there reaches the others.
    fn sync_aliases(&self, bus: &mut Bus) {
        for slot in 0..FRAME_PAGES {
            let target = self.mapped[slot];
            if target.is_some() && (0..FRAME_PAGES).any(|other| other != slot && self.mapped[other] == target) {
                self.write_back(bus, slot);
            }
        }
    }

    /// Show `target` in physical page `slot`, or nothing: the page shown
    /// goes back to extended memory, and the new one comes into the frame.
    fn map(&mut self, bus: &mut Bus, slot: usize, target: Option<(u16, u16)>) {
        if self.mapped[slot] == target {
            return;
        }
        self.write_back(bus, slot);
        self.mapped[slot] = None;
        if let Some((handle, page)) = target {
            // Shown in another physical page too: its latest contents.
            for other in 0..FRAME_PAGES {
                if self.mapped[other] == target {
                    self.write_back(bus, other);
                }
            }
            if let Some(&addr) = self.handle(handle).and_then(|h| h.pages.get(page as usize)) {
                bus.copy_ram(addr as usize, FRAME + slot * PAGE, PAGE);
            }
        }
        self.mapped[slot] = target;
    }

    /// Show the pages of `map`.
    fn restore(&mut self, bus: &mut Bus, map: Map) {
        for (slot, &target) in map.iter().enumerate() {
            self.map(bus, slot, target);
        }
    }

    /// Forget the physical pages showing `handle`'s pages from `from` on,
    /// without copying them back: they are being freed.
    fn drop_mapped(&mut self, handle: u16, from: u16) {
        for entry in self.mapped.iter_mut() {
            if entry.is_some_and(|(h, p)| h == handle && p >= from) {
                *entry = None;
            }
        }
    }
}

/// Where the Global EMM Import record goes, which Windows' 386 enhanced mode
/// reads as it starts: in DOS's data segment.
const IMPORT_RECORD: usize = crate::dos_data::address(crate::dos_data::EMM_IMPORT);
/// The record's size, its 16 KB frames of the first megabyte, and the
/// frame of the page frame's first physical page.
const IMPORT_SIZE: usize = 0x19D;
const IMPORT_FRAMES: usize = 64;
const PAGE_FRAME_FRAME: usize = FRAME / PAGE;

/// IOCTL read (INT 21h AX=4402h) from EMMXXXX0 into the `size` bytes at
/// `buffer`, the function in its first byte: 01h, the physical address and
/// version of the Global EMM Import record Windows takes expanded memory
/// over with; 02h, the manager's version. The bytes read, or the error.
pub fn ioctl_read(bus: &mut Bus, buffer: usize, size: u16) -> Result<u16, u8> {
    let Some(mut ems) = bus.ems.take() else { return Err(0x01) };
    // The caller's buffer, through the page tables of a Windows virtual
    // machine, where Windows has the expanded memory already: the import
    // record is only handed over without paging.
    let buffer = buffer as u32;
    let result = match (bus.guest_read_8(buffer), size) {
        (0x01, 6) if bus.guest_paging.is_none() => {
            ems.hand_over(bus);
            bus.guest_write_32(buffer, IMPORT_RECORD as u32);
            bus.guest_write_bytes(buffer + 4, &[1, 0]); // version 1.00: expanded memory only
            Ok(6)
        }
        (0x02, 2) => {
            bus.guest_write_bytes(buffer, &[4, 0]);
            Ok(2)
        }
        _ => Err(0x01),
    };
    bus.ems = Some(ems);
    result
}

impl Ems {
    /// Hand the page frame to Windows' 386 enhanced mode, which pages
    /// expanded memory itself while it runs: the pages it shows go home,
    /// and the Global EMM Import record says where the frame is, with the
    /// rest of the first megabyte mapped as it is, as DOSBox has it. The
    /// programs' handles stay in extended memory, which Windows' own
    /// expanded memory leaves alone as the XMS driver lent it out.
    fn hand_over(&mut self, bus: &mut Bus) {
        for slot in 0..FRAME_PAGES {
            self.write_back(bus, slot);
        }
        self.handed_over = true;
        let at = IMPORT_RECORD;
        bus.fill_ram(at..at + IMPORT_SIZE, 0);
        bus.write_16(at, 0x0004); // flags
        bus.write_16(at + 0x02, IMPORT_SIZE as u16);
        bus.write_16(at + 0x04, 0x0001); // version 1.00
        for frame in 0..IMPORT_FRAMES {
            let record = at + 0x0A + frame * 6;
            match frame.checked_sub(PAGE_FRAME_FRAME).filter(|&slot| slot < FRAME_PAGES) {
                // A physical page of the page frame, showing nothing.
                Some(slot) => {
                    bus.write_8(record, 0x03);
                    bus.write_8(record + 1, 0xFF);
                    bus.write_16(record + 2, 0x7FFF);
                    bus.write_8(record + 4, slot as u8);
                    bus.write_8(record + 5, 0x00);
                }
                // Memory as it is: linear addresses are physical.
                None => {
                    bus.write_8(record, 0x00);
                    bus.write_8(record + 1, 0xFF);
                    bus.write_16(record + 2, 0xFFFF);
                    bus.write_8(record + 4, 0xFF);
                    bus.write_8(record + 5, 0xAA);
                }
            }
        }
        bus.write_8(at + 0x18A, 0x74);
        bus.write_8(at + 0x18B, 0); // no UMB frames
        // One handle, the system's, with a page of its own for Windows to
        // find, as DOSBox's has.
        bus.write_8(at + 0x18C, 1);
        bus.write_16(at + 0x197, 1);
        bus.write_32(at + 0x199, 0x0011_0000);
    }
}

/// Windows exited (INT 2Fh AX=1606h): after it had the page frame, show
/// the pages mapped there again.
pub fn windows_exited(bus: &mut Bus) {
    let Some(mut ems) = bus.ems.take() else { return };
    if std::mem::take(&mut ems.handed_over) {
        for (slot, target) in ems.mapped.iter().enumerate() {
            if let Some((handle, page)) = *target
                && let Some(&addr) = ems.handle(handle).and_then(|h| h.pages.get(page as usize))
            {
                bus.copy_ram(addr as usize, FRAME + slot * PAGE, PAGE);
            }
        }
    }
    bus.ems = Some(ems);
}

/// The free and total logical pages, with expanded memory on.
pub fn pages(bus: &Bus) -> Option<(u16, u16)> {
    bus.ems.as_ref().map(|_| page_counts(bus))
}

/// The free and total logical pages, as extended memory has room for them.
fn page_counts(bus: &Bus) -> (u16, u16) {
    let end = bus.ram().len() as u32;
    (bus.xms.free_pages(end).min(0xFFFF) as u16, bus.xms.total_pages(end).min(0xFFFF) as u16)
}

/// Take `count` logical pages from extended memory.
fn take_pages(bus: &mut Bus, count: usize) -> Result<Vec<u32>, u8> {
    let (free, total) = page_counts(bus);
    if count > total as usize {
        return Err(TOO_MANY_PAGES);
    }
    if count > free as usize {
        return Err(NOT_ENOUGH_PAGES);
    }
    let end = bus.ram().len() as u32;
    let pages: Vec<u32> = (0..count).filter_map(|_| bus.xms.take_page(end)).collect();
    if pages.len() < count {
        for &page in &pages {
            bus.xms.release_page(page);
        }
        return Err(NOT_ENOUGH_PAGES);
    }
    // New pages hold zeros, not what an earlier program left.
    for &page in &pages {
        bus.fill_ram(page as usize..page as usize + PAGE, 0);
    }
    Ok(pages)
}

/// Make EMS there or not, from the next INT 67h call on, with the device
/// programs look for.
pub fn set_enabled(bus: &mut Bus, on: bool) {
    if on == bus.ems.is_some() {
        return;
    }
    if on {
        bus.ems = Some(Ems::new());
    } else {
        free_all(bus);
        bus.ems = None;
    }
    bus.disk.emm_device = on;
    bus.sync_drive_bda();
}

/// Free every handle's pages, as when no program runs any more.
pub fn free_all(bus: &mut Bus) {
    let Some(ems) = bus.ems.take() else { return };
    for handle in ems.handles.iter().flatten() {
        for &page in &handle.pages {
            bus.xms.release_page(page);
        }
    }
    bus.ems = Some(Ems::new());
}

/// Take the driver's name out of its device header, for a system booted
/// from a disk (`boot::power_on`), whose memory managers take a name there
/// (at INT 67h's segment:000Ah, the ROM's) for a driver already installed.
/// The built-in DOS puts it back as it sets its devices up.
pub fn hide_device(bus: &mut Bus) {
    bus.write_rom(DEVICE_HEADER + 0x0A, &[0; 8]);
}

/// Put the driver's device header in the ROM, and chain it after NUL (at
/// `nul`) while EMS is there. Without EMS, the name is gone, so the
/// vector check finds no driver.
pub fn install_device(bus: &mut Bus, nul: usize) {
    let header = DEVICE_HEADER;
    // In front of whatever NUL led to.
    let next = if bus.ems.is_some() { bus.read_32(nul) } else { 0xFFFF_FFFF };
    let name: &[u8; 8] = if bus.ems.is_some() { DEVICE_NAME } else { &[0; 8] };
    let mut rom = [0u8; DEVICE_RETF as usize + 1];
    rom[0x00..0x04].copy_from_slice(&next.to_le_bytes());
    rom[0x04..0x06].copy_from_slice(&0xC000u16.to_le_bytes()); // character device, IOCTL
    rom[0x06..0x08].copy_from_slice(&DEVICE_RETF.to_le_bytes());
    rom[0x08..0x0A].copy_from_slice(&DEVICE_RETF.to_le_bytes());
    rom[0x0A..0x12].copy_from_slice(name);
    rom[DEVICE_RETF as usize] = 0xCB;
    bus.write_rom(header, &rom);
    if bus.ems.is_some() {
        bus.write_16(nul, (header - 0xF0000) as u16);
        bus.write_16(nul + 2, 0xF000);
    }
}

/// INT 67h: the function in AH, the status back in AH.
pub fn handle(cpu: &mut Cpu) {
    let function = cpu.get_ah();
    let (ax, bx, dx) = (cpu.ax(), cpu.bx(), cpu.dx());
    let Some(mut ems) = cpu.bus.ems.take() else {
        cpu.set_reg8(Register::AH, UNDEFINED_FUNCTION);
        return;
    };
    let status = call(cpu, &mut ems, function);
    cpu.bus.ems = Some(ems);
    if status != OK {
        // Apart for each call, handle and status; the logical page in
        // BX is shown but not kept apart, as a program walking past
        // the end of its pages would log each one.
        cpu.bus.log_limited(("EMS", ax, dx, status), || {
            format!("[EMS] AX={ax:04X} BX={bx:04X} DX={dx:04X}: status {status:02X}")
        });
    }
    cpu.set_reg8(Register::AH, status);
}

fn call(cpu: &mut Cpu, ems: &mut Ems, function: u8) -> u8 {
    let al = cpu.get_al();
    let dx = cpu.dx();
    match function {
        // Get status.
        0x40 => OK,
        // The page frame's segment.
        0x41 => {
            cpu.set_bx(FRAME_SEGMENT);
            OK
        }
        // Free and total logical pages.
        0x42 => {
            let (free, total) = page_counts(&cpu.bus);
            cpu.set_bx(free);
            cpu.set_dx(total);
            OK
        }
        // Allocate BX pages (at least one) to a new handle in DX.
        0x43 if cpu.bx() == 0 => ZERO_PAGES,
        0x43 => allocate(cpu, ems),
        // Map logical page BX (FFFFh: unmap) of handle DX into physical
        // page AL.
        0x44 => {
            let target = match check_page(ems, dx, cpu.bx()) {
                Ok(target) => target,
                Err(e) => return e,
            };
            if al as usize >= FRAME_PAGES {
                return PHYSICAL_PAGE;
            }
            ems.map(&mut cpu.bus, al as usize, target);
            OK
        }
        // Deallocate handle DX and its pages.
        0x45 => {
            if ems.handle(dx).is_none() {
                return INVALID_HANDLE;
            }
            if ems.saved.contains_key(&dx) {
                return MAP_CONTEXT;
            }
            ems.drop_mapped(dx, 0);
            let pages = std::mem::take(&mut ems.handle_mut(dx).unwrap().pages);
            for page in pages {
                cpu.bus.xms.release_page(page);
            }
            // The system handle stays, without pages.
            if dx != 0 {
                ems.handles[dx as usize] = None;
            }
            OK
        }
        // Version 4.0.
        0x46 => {
            cpu.set_reg8(Register::AL, 0x40);
            OK
        }
        // Save and restore the page map for handle DX (an interrupt
        // handler's).
        0x47 => {
            if ems.handle(dx).is_none() {
                return INVALID_HANDLE;
            }
            if ems.saved.contains_key(&dx) {
                return MAP_SAVED;
            }
            ems.saved.insert(dx, ems.mapped);
            OK
        }
        0x48 => {
            if ems.handle(dx).is_none() {
                return INVALID_HANDLE;
            }
            match ems.saved.remove(&dx) {
                Some(map) => {
                    ems.restore(&mut cpu.bus, map);
                    OK
                }
                None => MAP_NOT_SAVED,
            }
        }
        // Open handles.
        0x4B => {
            cpu.set_bx(ems.open_handles() as u16);
            OK
        }
        // Pages of handle DX.
        0x4C => match ems.handle(dx) {
            Some(h) => {
                cpu.set_bx(h.pages.len() as u16);
                OK
            }
            None => INVALID_HANDLE,
        },
        // Each open handle and its pages, at ES:DI.
        0x4D => {
            let mut at = es_di(cpu);
            let list: Vec<(u16, u16)> = ems
                .handles
                .iter()
                .enumerate()
                .filter_map(|(i, h)| h.as_ref().map(|h| (i as u16, h.pages.len() as u16)))
                .collect();
            for &(handle, pages) in &list {
                cpu.bus.write_16(at, handle);
                cpu.bus.write_16(at + 2, pages);
                at += 4;
            }
            cpu.set_bx(list.len() as u16);
            OK
        }
        0x4E => page_map(cpu, ems, al),
        0x4F => partial_page_map(cpu, ems, al),
        0x50 => map_multiple(cpu, ems, al),
        // Reallocate handle DX to BX pages.
        0x51 => reallocate(cpu, ems),
        // Handle attributes: every handle is volatile.
        0x52 => match al {
            0x00 if ems.handle(dx).is_none() => INVALID_HANDLE,
            0x00 | 0x02 => {
                cpu.set_reg8(Register::AL, 0);
                OK
            }
            0x01 if ems.handle(dx).is_none() => INVALID_HANDLE,
            0x01 if cpu.get_reg8(Register::BL) == 0 => OK,
            0x01 => NON_VOLATILE,
            _ => SUBFUNCTION,
        },
        0x53 => handle_name(cpu, ems, al),
        0x54 => handle_directory(cpu, ems, al),
        0x57 => move_or_exchange(cpu, ems, al),
        // The physical pages' segments.
        0x58 => match al {
            0x00 => {
                let mut at = es_di(cpu);
                for slot in 0..FRAME_PAGES {
                    cpu.bus.write_16(at, FRAME_SEGMENT + ((slot * PAGE) >> 4) as u16);
                    cpu.bus.write_16(at + 2, slot as u16);
                    at += 4;
                }
                cpu.set_cx(FRAME_PAGES as u16);
                OK
            }
            0x01 => {
                cpu.set_cx(FRAME_PAGES as u16);
                OK
            }
            _ => SUBFUNCTION,
        },
        // Hardware information: 16 KB raw pages, no alternate map
        // registers, no DMA register sets.
        0x59 => match al {
            0x00 => {
                let at = es_di(cpu);
                for (i, word) in [(PAGE >> 4) as u16, 0, MAP_SIZE as u16, 0, 0].into_iter().enumerate() {
                    cpu.bus.write_16(at + 2 * i, word);
                }
                OK
            }
            0x01 => {
                let (free, total) = page_counts(&cpu.bus);
                cpu.set_bx(free);
                cpu.set_dx(total);
                OK
            }
            _ => SUBFUNCTION,
        },
        // Allocate standard or raw pages: as 43h, but zero pages will do.
        0x5A if al <= 1 => allocate(cpu, ems),
        0x5A => SUBFUNCTION,
        // VCPI, from virtual-8086 mode under the built-in monitor.
        0xDE => crate::vcpi::call(cpu),
        _ => UNDEFINED_FUNCTION,
    }
}

/// ES:DI as a physical address.
fn es_di(cpu: &Cpu) -> usize {
    cpu.get_physical_addr(cpu.es(), cpu.di())
}

fn ds_si(cpu: &Cpu) -> usize {
    cpu.get_physical_addr(cpu.ds(), cpu.si())
}

/// Logical page `page` of `handle` to map, or None for FFFFh (unmap).
fn check_page(ems: &Ems, handle: u16, page: u16) -> Result<Option<(u16, u16)>, u8> {
    let h = ems.handle(handle).ok_or(INVALID_HANDLE)?;
    if page == 0xFFFF {
        return Ok(None);
    }
    if page as usize >= h.pages.len() {
        return Err(LOGICAL_PAGE);
    }
    Ok(Some((handle, page)))
}

/// Functions 43h and 5Ah: a new handle with BX pages, in DX.
fn allocate(cpu: &mut Cpu, ems: &mut Ems) -> u8 {
    let slot = match ems.handles.iter().skip(1).position(Option::is_none) {
        Some(i) => i + 1,
        None if ems.handles.len() < MAX_HANDLES => ems.handles.len(),
        None => return NO_HANDLES,
    };
    let count = cpu.bx() as usize;
    let pages = match take_pages(&mut cpu.bus, count) {
        Ok(pages) => pages,
        Err(e) => return e,
    };
    let handle = Handle { pages, name: [0; 8] };
    if slot == ems.handles.len() {
        ems.handles.push(Some(handle));
    } else {
        ems.handles[slot] = Some(handle);
    }
    cpu.set_dx(slot as u16);
    OK
}

/// Function 51h: handle DX gets BX pages, keeping the first ones.
fn reallocate(cpu: &mut Cpu, ems: &mut Ems) -> u8 {
    let (handle, count) = (cpu.dx(), cpu.bx() as usize);
    let Some(have) = ems.handle(handle).map(|h| h.pages.len()) else {
        return INVALID_HANDLE;
    };
    if count > have {
        match take_pages(&mut cpu.bus, count - have) {
            Ok(more) => ems.handle_mut(handle).unwrap().pages.extend(more),
            Err(e) => {
                cpu.set_bx(have as u16);
                return e;
            }
        }
    } else {
        ems.drop_mapped(handle, count as u16);
        let freed = ems.handle_mut(handle).unwrap().pages.split_off(count);
        for page in freed {
            cpu.bus.xms.release_page(page);
        }
    }
    cpu.set_bx(count as u16);
    OK
}

/// A page map in memory: for each physical page, its handle and logical
/// page, FFFFh for none.
fn write_map(bus: &mut Bus, at: usize, map: &Map) {
    for (slot, entry) in map.iter().enumerate() {
        let (handle, page) = entry.unwrap_or((0xFFFF, 0xFFFF));
        bus.write_16(at + slot * 4, handle);
        bus.write_16(at + slot * 4 + 2, page);
    }
}

fn read_map(bus: &Bus, ems: &Ems, at: usize) -> Map {
    std::array::from_fn(|slot| {
        let handle = bus.read_16(at + slot * 4);
        let page = bus.read_16(at + slot * 4 + 2);
        ems.handle(handle).filter(|h| (page as usize) < h.pages.len()).map(|_| (handle, page))
    })
}

/// Function 4Eh: get the page map to ES:DI, set it from DS:SI, both, or
/// its size.
fn page_map(cpu: &mut Cpu, ems: &mut Ems, al: u8) -> u8 {
    match al {
        0x00 => {
            let at = es_di(cpu);
            write_map(&mut cpu.bus, at, &ems.mapped);
        }
        0x01 => {
            let map = read_map(&cpu.bus, ems, ds_si(cpu));
            ems.restore(&mut cpu.bus, map);
        }
        0x02 => {
            let at = es_di(cpu);
            write_map(&mut cpu.bus, at, &ems.mapped);
            let map = read_map(&cpu.bus, ems, ds_si(cpu));
            ems.restore(&mut cpu.bus, map);
        }
        0x03 => cpu.set_reg8(Register::AL, MAP_SIZE),
        _ => return SUBFUNCTION,
    }
    OK
}

/// The physical page at `segment`, one of the frame's four.
fn slot_of_segment(segment: u16) -> Option<usize> {
    let offset = segment.wrapping_sub(FRAME_SEGMENT) as usize;
    (segment >= FRAME_SEGMENT && offset.is_multiple_of(PAGE >> 4) && offset / (PAGE >> 4) < FRAME_PAGES)
        .then_some(offset / (PAGE >> 4))
}

/// Function 4Fh: save the map of the physical pages whose segments DS:SI
/// lists (a count, then the segments) to ES:DI, restore such a saved map
/// from DS:SI, or give the size of one for BX pages.
fn partial_page_map(cpu: &mut Cpu, ems: &mut Ems, al: u8) -> u8 {
    match al {
        0x00 => {
            let list = ds_si(cpu);
            let count = cpu.bus.read_16(list) as usize;
            let mut slots = Vec::new();
            for i in 0..count {
                match slot_of_segment(cpu.bus.read_16(list + 2 + 2 * i)) {
                    Some(slot) => slots.push(slot),
                    None => return PHYSICAL_PAGE,
                }
            }
            let at = es_di(cpu);
            cpu.bus.write_16(at, count as u16);
            for (i, &slot) in slots.iter().enumerate() {
                let (handle, page) = ems.mapped[slot].unwrap_or((0xFFFF, 0xFFFF));
                let entry = at + 2 + 6 * i;
                cpu.bus.write_16(entry, FRAME_SEGMENT + ((slot * PAGE) >> 4) as u16);
                cpu.bus.write_16(entry + 2, handle);
                cpu.bus.write_16(entry + 4, page);
            }
            OK
        }
        0x01 => {
            let at = ds_si(cpu);
            let count = cpu.bus.read_16(at) as usize;
            for i in 0..count {
                let entry = at + 2 + 6 * i;
                let Some(slot) = slot_of_segment(cpu.bus.read_16(entry)) else { return PHYSICAL_PAGE };
                let (handle, page) = (cpu.bus.read_16(entry + 2), cpu.bus.read_16(entry + 4));
                let target = ems.handle(handle).filter(|h| (page as usize) < h.pages.len()).map(|_| (handle, page));
                ems.map(&mut cpu.bus, slot, target);
            }
            OK
        }
        0x02 => {
            if cpu.bx() as usize > FRAME_PAGES {
                return PHYSICAL_PAGE;
            }
            cpu.set_reg8(Register::AL, (2 + 6 * cpu.bx()) as u8);
            OK
        }
        _ => SUBFUNCTION,
    }
}

/// Function 50h: map CX logical pages of handle DX, listed at DS:SI with
/// the physical pages (AL=0) or their segments (AL=1).
fn map_multiple(cpu: &mut Cpu, ems: &mut Ems, al: u8) -> u8 {
    if al > 1 {
        return SUBFUNCTION;
    }
    let handle = cpu.dx();
    if ems.handle(handle).is_none() {
        return INVALID_HANDLE;
    }
    let list = ds_si(cpu);
    for i in 0..cpu.cx() as usize {
        let page = cpu.bus.read_16(list + 4 * i);
        let physical = cpu.bus.read_16(list + 4 * i + 2);
        let slot = if al == 0 { Some(physical as usize).filter(|&s| s < FRAME_PAGES) } else { slot_of_segment(physical) };
        let Some(slot) = slot else { return PHYSICAL_PAGE };
        let target = match check_page(ems, handle, page) {
            Ok(target) => target,
            Err(e) => return e,
        };
        ems.map(&mut cpu.bus, slot, target);
    }
    OK
}

/// Function 53h: get handle DX's name to ES:DI, or set it from DS:SI.
fn handle_name(cpu: &mut Cpu, ems: &mut Ems, al: u8) -> u8 {
    let handle = cpu.dx();
    if ems.handle(handle).is_none() {
        return INVALID_HANDLE;
    }
    match al {
        0x00 => {
            let at = es_di(cpu);
            let name = ems.handle(handle).unwrap().name;
            for (i, b) in name.into_iter().enumerate() {
                cpu.bus.write_8(at + i, b);
            }
            OK
        }
        0x01 => {
            let at = ds_si(cpu);
            let name: [u8; 8] = std::array::from_fn(|i| cpu.bus.read_8(at + i));
            let taken = name != [0; 8]
                && ems.handles.iter().enumerate().any(|(i, h)| i != handle as usize && h.as_ref().is_some_and(|h| h.name == name));
            if taken {
                return NAME_EXISTS;
            }
            ems.handle_mut(handle).unwrap().name = name;
            OK
        }
        _ => SUBFUNCTION,
    }
}

/// Function 54h: every handle with its name to ES:DI, the handle with the
/// name at DS:SI, or how many handles there can be.
fn handle_directory(cpu: &mut Cpu, ems: &mut Ems, al: u8) -> u8 {
    match al {
        0x00 => {
            let mut at = es_di(cpu);
            let mut count = 0;
            for (i, h) in ems.handles.iter().enumerate() {
                if let Some(h) = h {
                    cpu.bus.write_16(at, i as u16);
                    for (j, &b) in h.name.iter().enumerate() {
                        cpu.bus.write_8(at + 2 + j, b);
                    }
                    at += 10;
                    count += 1;
                }
            }
            cpu.set_reg8(Register::AL, count);
            OK
        }
        0x01 => {
            let at = ds_si(cpu);
            let name: [u8; 8] = std::array::from_fn(|i| cpu.bus.read_8(at + i));
            if name == [0; 8] {
                return NAME_EXISTS;
            }
            match ems.handles.iter().position(|h| h.as_ref().is_some_and(|h| h.name == name)) {
                Some(i) => {
                    cpu.set_dx(i as u16);
                    OK
                }
                None => NAME_NOT_FOUND,
            }
        }
        0x02 => {
            cpu.set_bx(MAX_HANDLES as u16);
            OK
        }
        _ => SUBFUNCTION,
    }
}

/// One end of a function 57h move: conventional memory from a physical
/// address, or a handle's pages from an offset in its first one.
enum Region {
    Conventional(usize),
    Expanded { handle: u16, page: u16, offset: usize },
}

impl Region {
    /// The address of the region's byte `i`, where it is now.
    fn addr(&self, ems: &Ems, i: usize) -> usize {
        match *self {
            Region::Conventional(base) => base + i,
            Region::Expanded { handle, page, offset } => {
                let at = offset + i;
                ems.live_addr(handle, page + (at / PAGE) as u16).unwrap_or(0) + at % PAGE
            }
        }
    }

    /// The region's first `len` bytes where they are now, as runs of
    /// consecutive addresses: (address, length). A handle's pages each make
    /// a run of their own.
    fn runs(&self, ems: &Ems, len: usize) -> Vec<(usize, usize)> {
        let mut runs = Vec::new();
        let mut i = 0;
        while i < len {
            let n = match *self {
                Region::Conventional(_) => len,
                Region::Expanded { offset, .. } => (PAGE - (offset + i) % PAGE).min(len - i),
            };
            runs.push((self.addr(ems, i), n));
            i += n;
        }
        runs
    }

    /// Where the region starts and ends, as (handle or None, first, last)
    /// in a space where two regions of one kind can be compared.
    fn span(&self, len: usize) -> (Option<u16>, usize, usize) {
        match *self {
            Region::Conventional(base) => (None, base, base + len),
            Region::Expanded { handle, page, offset } => {
                let start = page as usize * PAGE + offset;
                (Some(handle), start, start + len)
            }
        }
    }
}

/// The `len` bytes at `runs` (`Region::runs`), a run at a time
/// (`Bus::read_run`), so video memory and the page frame read as programs
/// see them.
fn read_runs(bus: &Bus, runs: &[(usize, usize)], len: usize) -> Vec<u8> {
    let mut data = Vec::with_capacity(len);
    for &(addr, n) in runs {
        bus.read_run(addr, n, &mut data);
    }
    data
}

/// `data` written to `runs`, as `read_runs` reads them.
fn write_runs(bus: &mut Bus, runs: &[(usize, usize)], data: &[u8]) {
    let mut at = 0;
    for &(addr, n) in runs {
        bus.write_run(addr, &data[at..at + n]);
        at += n;
    }
}

/// Read one end of a move from the descriptor at `at`: its type byte,
/// handle, offset and segment or logical page.
fn region(cpu: &Cpu, ems: &Ems, at: usize, len: usize) -> Result<Region, u8> {
    let kind = cpu.bus.read_8(at);
    let handle = cpu.bus.read_16(at + 1);
    let offset = cpu.bus.read_16(at + 3) as usize;
    let segment = cpu.bus.read_16(at + 5);
    match kind {
        0 => {
            let base = ((segment as usize) << 4) + offset;
            if base + len > 0x10_0000 {
                return Err(ADDRESS_WRAP);
            }
            Ok(Region::Conventional(base))
        }
        1 => {
            let h = ems.handle(handle).ok_or(INVALID_HANDLE)?;
            if offset >= PAGE {
                return Err(PAGE_OFFSET);
            }
            if segment as usize >= h.pages.len() {
                return Err(LOGICAL_PAGE);
            }
            if segment as usize * PAGE + offset + len > h.pages.len() * PAGE {
                return Err(REGION_TOO_LONG);
            }
            Ok(Region::Expanded { handle, page: segment, offset })
        }
        _ => Err(MEMORY_TYPE),
    }
}

/// Function 57h: move (AL=0) or exchange (AL=1) the region the structure
/// at DS:SI describes: its length, then the source and the destination.
fn move_or_exchange(cpu: &mut Cpu, ems: &mut Ems, al: u8) -> u8 {
    if al > 1 {
        return SUBFUNCTION;
    }
    let at = ds_si(cpu);
    let len = cpu.bus.read_32(at) as usize;
    if len > 0x10_0000 {
        return REGION_OVER_1MB;
    }
    let (source, dest) = match (region(cpu, ems, at + 4, len), region(cpu, ems, at + 0x0B, len)) {
        (Ok(s), Ok(d)) => (s, d),
        (Err(e), _) | (_, Err(e)) => return e,
    };
    let (sh, s0, s1) = source.span(len);
    let (dh, d0, d1) = dest.span(len);
    let overlap = sh == dh && s0 < d1 && d0 < s1 && len > 0;
    if overlap && al == 1 {
        return EXCHANGE_OVERLAP;
    }
    ems.sync_aliases(&mut cpu.bus);
    // Both ends read whole before anything is written, so an overlapping
    // move copies the source as it was.
    let (source, dest) = (source.runs(ems, len), dest.runs(ems, len));
    let from = read_runs(&cpu.bus, &source, len);
    if al == 1 {
        let to = read_runs(&cpu.bus, &dest, len);
        write_runs(&mut cpu.bus, &source, &to);
    }
    write_runs(&mut cpu.bus, &dest, &from);
    ems.sync_aliases(&mut cpu.bus);
    if overlap { MOVE_OVERLAP } else { OK }
}

crate::state_fields!(Handle { pages, name });
crate::state_fields!(Ems { handles, mapped, saved, handed_over });
