//! Memory as the BIOS's and DOS's services reach it: by the linear address
//! their caller's segment and offset make (`Cpu::get_physical_addr`), as a
//! BIOS's or DOS's own code would read and write it. With paging on, as
//! under Windows, whose virtual machines have memory of their own at those
//! addresses, that goes through the page tables (`guest_paging`); a page
//! that isn't there ends the service, which runs again once the system has
//! put it there (`exec::service_trap`).

use super::Bus;
use crate::cpu::paging::walk_tables;

/// Where a range of a program's memory is in RAM (`Bus::guest_ram_pages`).
/// It holds until the next access to the program's memory, which may send
/// one of these pages out to the page file.
pub struct GuestPages {
    /// Where the range starts in its first page, and its length.
    pub(crate) first: usize,
    pub(crate) len: usize,
    /// The physical address of each page.
    pub(crate) pages: Vec<usize>,
}

impl GuestPages {
    /// The bytes of the range from `offset` on that are one after the
    /// other in `ram`, which is the bus's: to the range's end, or to a
    /// page that is somewhere else.
    pub fn run<'a>(&self, ram: &'a [u8], offset: usize) -> &'a [u8] {
        let at = self.first + offset;
        let (page, within) = (at / 0x1000, at % 0x1000);
        let mut last = page;
        while last + 1 < self.pages.len() && self.pages[last + 1] == self.pages[last] + 0x1000 {
            last += 1;
        }
        let len = ((last + 1) * 0x1000).min(self.first + self.len) - at;
        &ram[self.pages[page] + within..][..len]
    }

    /// Fill `data` with the bytes from `offset` on.
    pub fn read(&self, ram: &[u8], offset: usize, data: &mut [u8]) {
        let mut done = 0;
        while done < data.len() {
            let at = self.first + offset + done;
            let from = self.pages[at / 0x1000] + at % 0x1000;
            let len = (0x1000 - at % 0x1000).min(data.len() - done);
            data[done..done + len].copy_from_slice(&ram[from..from + len]);
            done += len;
        }
    }
}

impl Bus {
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
            Ok(walked) => Some(((walked.page | (lin & 0xFFF)) & self.a20_mask) as usize),
            Err(error) => {
                self.guest_fault = Some((lin, error));
                self.guest_fault_waits = waits;
                None
            }
        }
    }

    /// `guest_physical` for a look ahead of a service's reads: None where
    /// a page isn't there now. It gets no page and keeps no fault, as the
    /// reads that follow may leave that page out. A page that is there is
    /// marked as accessed.
    pub(super) fn guest_mapped(&mut self, lin: u32) -> Option<usize> {
        let Some(paging) = self.guest_paging else {
            return Some((lin & self.a20_mask) as usize);
        };
        let walked = walk_tables(self, paging, lin, false).ok()?;
        Some(((walked.page | (lin & 0xFFF)) & self.a20_mask) as usize)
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

    /// Where the `len` bytes at `lin` are in RAM, if every byte of them
    /// is in plain RAM, which reading changes nothing of: for a service
    /// that reads a few of many bytes, or looks through them once,
    /// without a copy of them all. None too where a page went out to the
    /// page file meanwhile, as it may be one of these.
    pub fn guest_ram_pages(&mut self, lin: u32, len: usize) -> Option<GuestPages> {
        let first = (lin & 0xFFF) as usize;
        let mut pages = Vec::with_capacity((first + len).div_ceil(0x1000));
        let outs = self.win32.paging.outs;
        for (offset, run) in Self::page_runs(lin, len) {
            let addr = self.guest_physical(lin.wrapping_add(offset as u32), false)?;
            if !self.is_plain_ram(addr, run) {
                return None;
            }
            pages.push(addr & !0xFFF);
        }
        (self.win32.paging.outs == outs).then_some(GuestPages { first, len, pages })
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

    /// Whether a read of the `len` bytes at `lin` would wait for a card's
    /// drawing, where writes there don't: all of them are in a Banshee's
    /// or Voodoo3's memory, where `guest_write_runs` hands writes to the
    /// card together and a read waits for the drawing queued before it,
    /// or in one surface that a ToadForce's host renderer has newer pixels
    /// of (`toadforce_unfetched`), which a read fetches from the host's
    /// GPU. False where a page isn't there, which faults as the read
    /// would.
    pub fn guest_read_waits(&mut self, lin: u32, len: usize) -> bool {
        if len == 0 {
            return false;
        }
        if self.banshee().is_none() {
            return self.toadforce_unfetched(lin, len);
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
