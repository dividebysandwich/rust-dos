//! Memory as the BIOS's and DOS's services reach it: by the linear address
//! their caller's segment and offset make (`Cpu::get_physical_addr`), as a
//! BIOS's or DOS's own code would read and write it. With paging on, as
//! under Windows, whose virtual machines have memory of their own at those
//! addresses, that goes through the page tables (`guest_paging`); a page
//! that isn't there ends the service, which runs again once the system has
//! put it there (`exec::service_trap`).

use super::Bus;
use crate::cpu::paging::{GuestPaging, walk_tables};

/// How many translations `GuestTlb` keeps. A service reaches a few pages:
/// its arguments on the stack and the structures they point to.
const GUEST_TLB_ENTRIES: usize = 16;

/// A translation of `GuestTlb`, as the CPU's TLB keeps one: valid for
/// reads when `read_tag` is the linear page number + 1, for writes when
/// `write_tag` is, and only while `generation` is the table's.
#[derive(Clone, Copy, Default)]
struct GuestTlbEntry {
    read_tag: u32,
    write_tag: u32,
    phys: u32,
    generation: u32,
}

/// The translations that the walks of a service's accesses found
/// (`Bus::guest_physical`), direct-mapped by linear page, so that its
/// further accesses to the same pages don't walk the page tables again:
/// a Glide call reads its arguments and each vertex with a walk of its
/// own. A translation is kept only from a walk that the tables allowed
/// and that left the accessed bits set, and for writes the dirty bit,
/// so that walking again would find the same page and write nothing.
///
/// The table is emptied whenever the tables may have changed since: when
/// the services' page tables are set (`Bus::set_guest_paging`, at the
/// start of each service, as the program has run since the last one),
/// when the CPU's TLB is flushed (`Cpu::flush_tlb`), when the built-in
/// Windows changes page tables from the bus (`Bus::mark_tlb_stale`) or
/// changes or removes a present entry (`Memory::set_entry` and
/// `take_entry`), at a change of the A20 gate, and when a state is
/// loaded.
#[derive(Default)]
pub(crate) struct GuestTlb {
    entries: [GuestTlbEntry; GUEST_TLB_ENTRIES],
    /// Bumped to empty the table at once.
    generation: u32,
}

impl GuestTlb {
    /// Empty the table.
    pub(crate) fn forget(&mut self) {
        self.generation = self.generation.wrapping_add(1);
        if self.generation == 0 {
            // Entries of the generation that came round again go.
            self.entries = Default::default();
        }
    }

    /// The physical page of linear page `page` for a read or a write.
    #[inline(always)]
    fn lookup(&self, page: u32, write: bool) -> Option<u32> {
        let e = &self.entries[page as usize % GUEST_TLB_ENTRIES];
        let tag = if write { e.write_tag } else { e.read_tag };
        (tag == page + 1 && e.generation == self.generation).then_some(e.phys)
    }

    fn fill(&mut self, page: u32, phys: u32, writable: bool) {
        self.entries[page as usize % GUEST_TLB_ENTRIES] = GuestTlbEntry {
            read_tag: page + 1,
            write_tag: if writable { page + 1 } else { 0 },
            phys,
            generation: self.generation,
        };
    }
}

impl Bus {
    /// The page tables the services reach memory through, if they do.
    pub fn guest_paging(&self) -> Option<GuestPaging> {
        self.guest_paging
    }

    /// Set the page tables the services reach memory through (None for
    /// physical addresses), and return those set before. This forgets the
    /// translations of the earlier ones, as the program may have changed
    /// the tables since they were walked.
    pub fn set_guest_paging(&mut self, paging: Option<GuestPaging>) -> Option<GuestPaging> {
        self.guest_tlb.forget();
        std::mem::replace(&mut self.guest_paging, paging)
    }

    /// Forget the translations of the services' accesses
    /// (`Cpu::flush_tlb` calls this, and so does `Memory::set_entry` when
    /// it changes a present entry).
    pub fn forget_guest_translations(&mut self) {
        self.guest_tlb.forget();
    }

    /// Note that the built-in Windows changed page tables, so the CPU's
    /// TLB is flushed before the program runs on (`Win32::tlb_stale`),
    /// and forget the services' translations now, as the service that
    /// changed them may reach memory again.
    pub fn mark_tlb_stale(&mut self) {
        self.win32.tlb_stale = true;
        self.guest_tlb.forget();
    }

    /// The physical address of the linear address `lin` of a BIOS service,
    /// or None when the page tables have no page for the access there (the
    /// first such page is kept in `guest_fault`).
    fn guest_physical(&mut self, lin: u32, write: bool) -> Option<usize> {
        let Some(paging) = self.guest_paging else {
            return Some((lin & self.a20_mask) as usize);
        };
        if self.guest_fault.is_some() {
            return None;
        }
        let page = lin >> 12;
        if let Some(phys) = self.guest_tlb.lookup(page, write) {
            return Some(((phys | (lin & 0xFFF)) & self.a20_mask) as usize);
        }
        let mut walk = walk_tables(self, paging, lin, write);
        // A page of the program's memory in the page file gets its
        // physical page now, and a page of a view of a file the built-in
        // Windows hasn't read yet is read (error code bit 0 clear: no page
        // there). One that needs a page the pool doesn't have faults, and
        // the system's handler makes room. So does one of the thread's
        // stack below what is committed, and the handler grows the stack.
        let mut waits = false;
        if let Err(error) = walk
            && error & 1 == 0
        {
            use crate::win32::{mapping, memory, seh};
            let done = match memory::page_in(self, paging.cr3, lin) {
                memory::PageIn::Done => true,
                memory::PageIn::Full => {
                    waits = true;
                    false
                }
                memory::PageIn::No => match mapping::page_in(self, paging.cr3, lin) {
                    mapping::PageIn::Done => true,
                    mapping::PageIn::Full => {
                        waits = true;
                        false
                    }
                    mapping::PageIn::No => {
                        waits = seh::grows_stack(self, paging.cr3, lin);
                        false
                    }
                },
            };
            if done {
                walk = walk_tables(self, paging, lin, write);
            }
        }
        match walk {
            Ok(walked) => {
                self.guest_tlb
                    .fill(page, walked.page, walked.writable(paging));
                Some(((walked.page | (lin & 0xFFF)) & self.a20_mask) as usize)
            }
            Err(error) => {
                self.guest_fault = Some((lin, error));
                self.guest_fault_waits = waits;
                None
            }
        }
    }

    /// Whether a service's access found a page that the program can't
    /// reach, rather than one the system's handler puts there: once it has
    /// made room in the pool, or by growing the thread's stack. If so, the
    /// fault is dropped, so the service can fail the call as Windows 9x's
    /// KERNEL32 does when it checks a pointer it was given, where the
    /// processor would raise an access violation in the program. A fault
    /// the system resolves stays, and the service runs again after it.
    pub fn take_access_violation(&mut self) -> bool {
        if self.guest_fault.is_none() || self.guest_fault_waits {
            return false;
        }
        self.guest_fault = None;
        true
    }

    /// Whether a service's access found a page missing: it has to run
    /// again, and must not act on what it read.
    pub fn guest_faulted(&self) -> bool {
        self.guest_fault.is_some()
    }

    pub fn guest_read_8(&mut self, lin: u32) -> u8 {
        self.guest_physical(lin, false).map_or(0, |addr| self.read_8(addr))
    }

    pub fn guest_read_16(&mut self, lin: u32) -> u16 {
        let mut bytes = [0; 2];
        self.guest_read_bytes(lin, &mut bytes);
        u16::from_le_bytes(bytes)
    }

    pub fn guest_read_32(&mut self, lin: u32) -> u32 {
        let mut bytes = [0; 4];
        self.guest_read_bytes(lin, &mut bytes);
        u32::from_le_bytes(bytes)
    }

    pub fn guest_write_8(&mut self, lin: u32, value: u8) {
        if let Some(addr) = self.guest_physical(lin, true) {
            self.write_8(addr, value);
        }
    }

    pub fn guest_write_16(&mut self, lin: u32, value: u16) {
        self.guest_write_bytes(lin, &value.to_le_bytes());
    }

    pub fn guest_write_32(&mut self, lin: u32, value: u32) {
        self.guest_write_bytes(lin, &value.to_le_bytes());
    }

    /// The parts of `len` bytes at `lin` that lie in one page each: their
    /// offset in the range and length.
    pub(crate) fn page_runs(lin: u32, len: usize) -> impl Iterator<Item = (usize, usize)> {
        let mut done = 0;
        std::iter::from_fn(move || {
            (done < len).then(|| {
                let at = lin.wrapping_add(done as u32);
                let run = (0x1000 - (at & 0xFFF) as usize).min(len - done);
                let part = (done, run);
                done += run;
                part
            })
        })
    }

    /// Fill `data` from the memory at `lin`.
    pub fn guest_read_bytes(&mut self, lin: u32, data: &mut [u8]) {
        for (offset, run) in Self::page_runs(lin, data.len()) {
            let Some(addr) = self.guest_physical(lin.wrapping_add(offset as u32), false) else {
                return;
            };
            self.read_into(addr, &mut data[offset..offset + run]);
        }
    }

    /// Fill `data` from the memory at `lin` if every byte of it is in
    /// plain RAM, which reading changes nothing of: false otherwise,
    /// with `data` in part filled. For a caller that reads into a
    /// buffer it has taken out of a device (the ToadForce's command
    /// queue), where a read of device memory would find the device
    /// without it.
    pub fn guest_read_ram(&mut self, lin: u32, data: &mut [u8]) -> bool {
        for (offset, run) in Self::page_runs(lin, data.len()) {
            let Some(addr) = self.guest_physical(lin.wrapping_add(offset as u32), false) else {
                return false;
            };
            if !self.is_plain_ram(addr, run) {
                return false;
            }
            data[offset..offset + run].copy_from_slice(&self.ram[addr..addr + run]);
        }
        true
    }

    /// Whether the `len` bytes at `lin` can be read, or written with
    /// `write`: false when a page isn't there, which the service's access
    /// would have found, so it can stop before it does anything it can't
    /// do again when it runs again.
    pub fn guest_probe(&mut self, lin: u32, len: usize, write: bool) -> bool {
        for (offset, _) in Self::page_runs(lin, len) {
            if self.guest_physical(lin.wrapping_add(offset as u32), write).is_none() {
                return false;
            }
        }
        !self.guest_faulted()
    }

    /// Set the `len` bytes at `lin` to `value`.
    pub fn guest_fill(&mut self, lin: u32, len: usize, value: u8) {
        for (offset, run) in Self::page_runs(lin, len) {
            let Some(addr) = self.guest_physical(lin.wrapping_add(offset as u32), true) else {
                return;
            };
            if self.is_plain_ram(addr, run) {
                self.fill_ram(addr..addr + run, value);
            } else {
                // A page's run is at most a page long.
                self.write_run(addr, &[value; 0x1000][..run]);
            }
        }
    }

    /// The string at `lin` up to its 0 (without it), at most `max` bytes.
    pub fn guest_read_asciiz(&mut self, lin: u32, max: usize) -> Vec<u8> {
        let mut bytes = Vec::new();
        while bytes.len() < max {
            let b = self.guest_read_8(lin.wrapping_add(bytes.len() as u32));
            if b == 0 || self.guest_faulted() {
                break;
            }
            bytes.push(b);
        }
        bytes
    }

    /// Write `data` to the memory at `lin`.
    pub fn guest_write_bytes(&mut self, lin: u32, data: &[u8]) {
        for (offset, run) in Self::page_runs(lin, data.len()) {
            let Some(addr) = self.guest_physical(lin.wrapping_add(offset as u32), true) else {
                return;
            };
            self.write_run(addr, &data[offset..offset + run]);
        }
    }

    /// Write runs of bytes to the memory, as `guest_write_bytes` writes
    /// each in turn: run `(lin, len)` takes the next `len` bytes of
    /// `data`. Where every byte lands in a Banshee's or Voodoo3's memory
    /// (`banshee_linear_at`), such as the rows GDI draws on a DirectDraw
    /// surface's DC, the card gets them together (`runs_to_voodoo`): while
    /// its render threads still draw, they then take their turn behind
    /// the drawing queued before, where a write of each would wait for
    /// all of it.
    pub fn guest_write_runs(&mut self, runs: &[(u32, usize)], data: &[u8]) {
        // The pieces of the runs within their pages: where each is, and
        // its bytes' place in `data`, where they follow one another.
        let mut pieces = Vec::with_capacity(runs.len());
        let mut from = 0;
        let mut whole = true;
        'runs: for &(lin, len) in runs {
            for (offset, run) in Self::page_runs(lin, len) {
                let Some(addr) = self.guest_physical(lin.wrapping_add(offset as u32), true) else {
                    whole = false;
                    break 'runs;
                };
                pieces.push((addr, from + offset, run));
            }
            from += len;
        }
        if whole && let Some(card) = self.card_runs(&pieces) {
            self.runs_to_voodoo(pieces[0].0, &card, &data[..from]);
            return;
        }
        // Up to the page that isn't there, if one isn't, as
        // `guest_write_bytes` of each run would get.
        for &(addr, at, run) in &pieces {
            self.write_run(addr, &data[at..at + run]);
        }
    }

    /// Where the pieces of `guest_write_runs` (address, place, length)
    /// are in a Banshee's or Voodoo3's memory, if all of them are: a
    /// row that goes on into the next page goes on in the card's memory
    /// too, and is one run there.
    fn card_runs(&self, pieces: &[(usize, usize, usize)]) -> Option<Vec<(u32, usize)>> {
        if pieces.is_empty() || self.banshee().is_none() {
            return None;
        }
        let mut card: Vec<(u32, usize)> = Vec::with_capacity(pieces.len());
        for &(addr, _, run) in pieces {
            let at = self.banshee_linear_at(addr, run)?;
            match card.last_mut() {
                Some(last) if last.0 as usize + last.1 == at as usize => last.1 += run,
                _ => card.push((at, run)),
            }
        }
        Some(card)
    }

    /// Whether every byte of the `len` bytes at `lin` is in a Banshee's
    /// or Voodoo3's memory, where `guest_write_runs` hands writes to the
    /// card together and a read waits for the drawing queued before it.
    /// False where a page isn't there, which faults as the read would.
    pub fn guest_in_card_memory(&mut self, lin: u32, len: usize) -> bool {
        if len == 0 || self.banshee().is_none() {
            return false;
        }
        for (offset, run) in Self::page_runs(lin, len) {
            let Some(addr) = self.guest_physical(lin.wrapping_add(offset as u32), false) else {
                return false;
            };
            if self.banshee_linear_at(addr, run).is_none() {
                return false;
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DIRECTORY: usize = 0x1_0000;
    const TABLE: usize = 0x1_1000;
    /// The linear page the tests map, and two physical pages for it.
    const LIN: u32 = 0x40_0000;
    const FIRST: u32 = 0x20_0000;
    const SECOND: u32 = 0x21_0000;

    /// A bus whose page tables map `LIN` to `FIRST`, writable at
    /// privilege level 3, with the services reaching memory through them.
    fn bus() -> Bus {
        let mut bus = Bus::new(std::path::PathBuf::from("."));
        set_up(&mut bus);
        bus
    }

    /// Give `bus` the page tables and the services' paging of `bus()`.
    fn set_up(bus: &mut Bus) {
        bus.set_a20(true);
        bus.write_32(DIRECTORY + 4, TABLE as u32 | 0x7);
        bus.write_32(TABLE, FIRST | 0x7);
        bus.write_32(FIRST as usize, 0x1111_1111);
        bus.write_32(SECOND as usize, 0x2222_2222);
        bus.set_guest_paging(Some(GuestPaging {
            cr3: DIRECTORY as u32,
            user: true,
            write_protect: false,
            pse: false,
        }));
    }

    /// Point `LIN` at `SECOND`, as code that changes page tables does
    /// before it flushes the TLB.
    fn remap(bus: &mut Bus) {
        bus.write_32(TABLE, SECOND | 0x7 | 0x20);
    }

    #[test]
    fn a_service_keeps_a_translation_until_the_tables_may_have_changed() {
        let forgets: [fn(&mut Bus); 4] = [
            Bus::forget_guest_translations,
            Bus::mark_tlb_stale,
            |bus| {
                let paging = bus.guest_paging();
                bus.set_guest_paging(paging);
            },
            |bus| bus.set_a20(true),
        ];
        for (n, forget) in forgets.into_iter().enumerate() {
            let mut bus = bus();
            assert_eq!(bus.guest_read_32(LIN), 0x1111_1111, "{n}");
            // The walk set the accessed bit.
            assert_eq!(bus.read_32(TABLE) & 0x20, 0x20, "{n}");
            // Kept, as the CPU's TLB keeps it, until a flush.
            remap(&mut bus);
            assert_eq!(bus.guest_read_32(LIN + 4), 0, "{n}");
            assert_eq!(bus.guest_read_32(LIN), 0x1111_1111, "{n}");
            forget(&mut bus);
            assert_eq!(bus.guest_read_32(LIN), 0x2222_2222, "{n}");
        }
    }

    /// The processor's flushes of its TLB, whole or of one page, and the
    /// load of a state empty the services' translations too.
    #[test]
    fn the_cpus_flushes_and_a_load_forget_the_translations() {
        use crate::cpu::Cpu;
        let forgets: [fn(&mut Cpu); 3] = [
            Cpu::flush_tlb,
            |cpu| cpu.flush_tlb_page(LIN),
            |cpu| {
                let state = crate::savestate::machine::save(cpu);
                crate::savestate::machine::load(cpu, &state).expect("loads");
            },
        ];
        for (n, forget) in forgets.into_iter().enumerate() {
            let mut cpu = Cpu::new(std::path::PathBuf::from("."));
            set_up(&mut cpu.bus);
            assert_eq!(cpu.bus.guest_read_32(LIN), 0x1111_1111, "{n}");
            remap(&mut cpu.bus);
            assert_eq!(cpu.bus.guest_read_32(LIN), 0x1111_1111, "{n}");
            forget(&mut cpu);
            assert_eq!(cpu.bus.guest_read_32(LIN), 0x2222_2222, "{n}");
        }
    }

    /// A page read first and written after still has its dirty bit set by
    /// the write, which walks again.
    #[test]
    fn the_first_write_after_a_read_sets_the_dirty_bit() {
        let mut bus = bus();
        assert_eq!(bus.guest_read_32(LIN), 0x1111_1111);
        assert_eq!(bus.read_32(TABLE) & 0x40, 0);
        bus.guest_write_32(LIN, 0x3333_3333);
        assert_eq!(bus.read_32(TABLE) & 0x40, 0x40);
        assert_eq!(bus.read_32(FIRST as usize), 0x3333_3333);
        // Now writes use the translation: one more after a remap still
        // goes to the first page.
        remap(&mut bus);
        bus.guest_write_32(LIN, 0x4444_4444);
        assert_eq!(bus.read_32(FIRST as usize), 0x4444_4444);
    }

    /// A read-only page keeps no translation for writes, which walk and
    /// fault.
    #[test]
    fn a_write_to_a_read_only_page_still_faults() {
        let mut bus = bus();
        bus.write_32(TABLE, FIRST | 0x5);
        assert_eq!(bus.guest_read_32(LIN), 0x1111_1111);
        bus.guest_write_32(LIN, 0x3333_3333);
        assert!(bus.guest_faulted());
        assert_eq!(bus.read_32(FIRST as usize), 0x1111_1111);
    }
}
