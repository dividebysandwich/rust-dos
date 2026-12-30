//! The bus's side of the ToadForce card (`toadforce`): its windows in
//! the physical address space, the time it is told with every access,
//! the screen following its mode registers, and its interrupt line.
//!
//! Card memory is the Super VGA's video memory (`vbe.vram`), with BAR 1
//! as its linear frame buffer, so reads and writes of it are the VESA
//! frame buffer's and need nothing here. While the card shows a mode of
//! its own, the Super VGA's scan-out state describes that mode, as it
//! does an S3's or a mach64's own modes, and what it held for the VGA
//! waits in the card (`Legacy`) for `MODE_ENABLE` to go back to 0.

use super::Bus;
use crate::toadforce::display::{Legacy, Shown};
use crate::toadforce::format::Format;
use crate::toadforce::gpu::Cause;
use crate::toadforce::pci::Bar;
use crate::toadforce::{Change, Effects, Live, ToadForce, caps, command, regs};
use crate::video::VideoMode;
use crate::video::vbe::{self, VbeMode};

/// Where the BIOS ROM's mirror begins: the last 128 KB of the address
/// space, which no window of the card decodes over.
const ROM_MIRROR: u64 = 0xFFFE_0000;

/// Where an access to memory the card decodes goes, but for card
/// memory.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Window {
    /// A byte offset in BAR 0.
    Registers(u32),
    /// A byte offset in BAR 2.
    Ring(u32),
}

/// The card's own mode as a mode of the Super VGA's, whose scan-out
/// shows it. It has no VESA number.
fn scanout(shown: &Shown) -> VbeMode {
    VbeMode {
        number: 0,
        width: shown.width as u16,
        height: shown.height as u16,
        bpp: (shown.format.bytes() * 8) as u8,
        timing: shown.timing(),
    }
}

impl Bus {
    /// Whether the display adapter is a ToadForce.
    pub fn toadforce(&self) -> bool {
        self.toadforce.is_some()
    }

    /// Whether the card shows a mode of its own, which the Super VGA's
    /// scan-out state then describes.
    pub(crate) fn toadforce_shows(&self) -> bool {
        self.toadforce
            .as_deref()
            .is_some_and(|c| c.display.shown().is_some())
    }

    /// For the debugger's status: what the card shows and was asked.
    pub fn toadforce_status(&self) -> Option<serde_json::Value> {
        let card = self.toadforce.as_deref()?;
        Some(card.describe(self.toadforce_live()))
    }

    /// What the VGA's side of the display was when the card's own mode
    /// took the screen, and is again when it ends. None while the card
    /// shows no mode.
    pub(crate) fn toadforce_legacy(&self) -> Option<&Legacy> {
        self.toadforce.as_deref()?.display.legacy.as_ref()
    }

    /// Whether A0000h is the window onto a bank of a VBE mode's frame
    /// buffer. Otherwise it is the VGA's own memory, as its registers
    /// map it.
    ///
    /// A card's own mode is shown through the scan-out of the VBE modes,
    /// which makes `video_mode` `Vesa`. The window stays what the VGA's
    /// side has it as: the card's mode changes nothing a guest sees of
    /// the VGA (chapter 6 of `docs/toadforce-spec.md`).
    #[inline]
    pub(crate) fn vbe_window(&self) -> bool {
        self.video_mode == VideoMode::Vesa
            && self
                .toadforce_legacy()
                .is_none_or(|vga| vga.video_mode == VideoMode::Vesa)
    }

    /// Have the card the display adapter calls for: a ToadForce with
    /// `toadforce_memory` bytes on `Adapter::ToadForce`, none on the
    /// others. A card already there with that memory stays as it is.
    pub fn fit_toadforce(&mut self) {
        let wanted = self
            .vga
            .adapter
            .is_toadforce()
            .then_some(self.toadforce_memory);
        if self.toadforce.as_ref().map(|c| c.memory()) == wanted {
            // The card that stays keeps its configuration space, so the
            // frame buffer is where its BAR 1 is and not where the
            // adapter's BIOS data was just written to say.
            self.toadforce_moved();
            self.toadforce_retime();
            return;
        }
        self.toadforce_flush();
        self.lower_toadforce_irq();
        let live = self.toadforce_live();
        if let Some(card) = &mut self.toadforce {
            // The screen goes back to the VGA before the card goes.
            let mut fx = Effects::default();
            card.reset(live, &mut fx);
            self.toadforce_settle();
        }
        // Whether there is one is part of `banshee_direct`'s answer.
        crate::voodoo::watch::bump();
        self.toadforce = wanted.map(|memory| Box::new(ToadForce::new(memory, caps::OFFERED_LEVEL)));
        self.vbe
            .resize(wanted.map_or(vbe::VRAM_SIZE, |memory| memory as usize));
        if self.toadforce() {
            self.toadforce_moved();
            // A new card counts the VGA's retraces from now on, and not
            // from the first time something reaches it.
            self.toadforce_retime();
        }
        self.vga.mark_dirty_full();
        self.clock.schedule(self.next_event());
    }

    /// The moment, as the card needs it.
    pub(crate) fn toadforce_live(&self) -> Live {
        Live {
            ns: self.clock.now_ns(),
            vga: self.vga.peek_timing(),
        }
    }

    /// Where `bar`'s window is and how long, if it decodes: the card
    /// decodes memory, the BAR has an address, and no byte of the
    /// window is over the RAM or over the BIOS ROM's mirror at the top
    /// of the address space. A window with a part there decodes none of
    /// the rest either (chapter 2 of `docs/toadforce-spec.md`).
    fn toadforce_window(&self, bar: Bar) -> Option<(u32, u32)> {
        let (base, size) = self.toadforce.as_deref()?.pci.window(bar)?;
        let clear = base as usize >= self.ram.len() && base as u64 + size as u64 <= ROM_MIRROR;
        clear.then_some((base, size))
    }

    /// Where physical address `addr` is in the card's registers or its
    /// ring, if it is. Where a guest put windows over each other, an
    /// address in card memory's is card memory's, which the bus looks
    /// for before it asks here, and one the registers share with the
    /// ring is the registers'.
    ///
    /// Which windows decode was decided when they last moved
    /// (`toadforce_moved`): here the address is only compared with
    /// them.
    #[inline]
    pub(crate) fn toadforce_at(&self, addr: usize) -> Option<Window> {
        let [registers, ring] = self.toadforce.as_deref()?.decoded;
        let addr = u32::try_from(addr).ok()?;
        let offset_in = |window: Option<(u32, u32)>| {
            let (base, size) = window?;
            let offset = addr.wrapping_sub(base);
            (offset < size).then_some(offset)
        };
        if let Some(offset) = offset_in(registers) {
            return Some(Window::Registers(offset));
        }
        offset_in(ring).map(Window::Ring)
    }

    /// `len` bytes (1, 2 or 4) read at `at`. A read of part of a
    /// register returns those bytes of it.
    pub(crate) fn toadforce_read(&self, at: Window, len: u32) -> u32 {
        let Some(card) = self.toadforce.as_deref() else {
            return u32::MAX;
        };
        match at {
            Window::Ring(offset) => card.ring_read(offset, len),
            Window::Registers(offset) => {
                let live = self.toadforce_live();
                // Each register the bytes are in is read once: a whole
                // word is one register, and an unaligned read two.
                let mut register = (offset & !3, card.read(offset & !3, live));
                (0..len)
                    .map(|i| {
                        let at = offset + i;
                        if register.0 != at & !3 {
                            register = (at & !3, card.read(at & !3, live));
                        }
                        (register.1 >> (8 * (at & 3)) & 0xFF) << (8 * i)
                    })
                    .sum()
            }
        }
    }

    /// `len` bytes (1, 2 or 4) of `value` written at `at`. A register
    /// takes whole, aligned words: other writes to one are ignored.
    pub(crate) fn toadforce_write(&mut self, at: Window, value: u32, len: u32) {
        self.toadforce_flush();
        match at {
            Window::Ring(offset) => {
                if let Some(card) = &mut self.toadforce {
                    card.ring_write(offset, value, len);
                }
            }
            Window::Registers(offset) if len == 4 && offset & 3 == 0 => {
                self.toadforce_register_write(offset, value);
            }
            Window::Registers(_) => {}
        }
    }

    /// A word written to the register at `offset` of BAR 0: a guest's,
    /// through the window, or one of the emulator's own drivers'.
    pub fn toadforce_register_write(&mut self, offset: u32, value: u32) {
        self.toadforce_flush();
        let live = self.toadforce_live();
        let Some(card) = &mut self.toadforce else {
            return;
        };
        let (old_error, old_level) = (card.read(regs::ERROR, live), card.level());
        let fx = card.write(offset, value, &mut self.vbe.vram, live);
        let (error, at) = (
            card.read(regs::ERROR, live),
            card.read(regs::ERROR_AT, live),
        );
        let level = card.level();
        if old_error == 0 && error != 0 {
            let line = format!(
                "[TOADFORCE] Rejected with error {} at {:08X} (register {:03X}h = {:08X}h)",
                error, at, offset, value
            );
            self.log_string(&line);
        }
        if level != old_level {
            self.log_string(&format!("[TOADFORCE] Feature level {}", level));
        }
        self.toadforce_effects(fx);
    }

    /// The register at `offset` of BAR 0 as it reads now.
    pub fn toadforce_register(&self, offset: u32) -> u32 {
        self.toadforce_read(Window::Registers(offset & !3), 4)
    }

    /// Hand the card the commands in `words`, as the emulator's own
    /// drivers (the built-in Windows') do in place of writing them into
    /// the ring: the card runs the same words the same way, in the
    /// order they were handed over.
    ///
    /// They are queued, and run together at the next `toadforce_flush`:
    /// before anything reaches the card's registers or ring, before the
    /// program or the emulator writes card memory, when the queue is
    /// full, and `QUEUE_NS` of emulated time after the first of them at
    /// the latest. A driver flushes before it reads card memory or lets
    /// its program read it (`win32::screen`).
    pub fn toadforce_submit(&mut self, words: &[u32]) {
        let live = self.toadforce_live();
        let Some(card) = &mut self.toadforce else {
            return;
        };
        let waiting = card.queued();
        if !command::framed(words) {
            // A header's length that leads nowhere drops what follows
            // it. Run by themselves, these words lose only their own
            // rest, and not what is queued after them.
            self.toadforce_flush();
            self.toadforce_run(Some(words));
        } else if card.queue(words, live) {
            self.toadforce_flush();
        } else if !waiting {
            // The timer wakes the card for the queue's deadline.
            self.clock.schedule(self.next_event());
        }
    }

    /// `toadforce_submit` for commands written where they are queued:
    /// `write` adds whole commands to the end of the words it is given,
    /// the card's queue, or leaves them as they were. The queue is out
    /// of the card meanwhile, so `write` reads the program's memory
    /// only where that is plain RAM (`guest_read_ram`) and hands the
    /// card nothing else. Without a card the words go nowhere.
    pub fn toadforce_submit_with<T>(
        &mut self,
        write: impl FnOnce(&mut Bus, &mut Vec<u32>) -> T,
    ) -> T {
        let Some(card) = &mut self.toadforce else {
            return write(self, &mut Vec::new());
        };
        let mut words = card.queue_take();
        let before = words.len();
        let out = write(self, &mut words);
        let added = words.len() != before;
        let live = self.toadforce_live();
        let card = self.toadforce.as_mut().expect("the card was there before");
        if card.queue_put(words, before, live) {
            self.toadforce_flush();
        } else if before == 0 && added {
            // The timer wakes the card for the queue's deadline.
            self.clock.schedule(self.next_event());
        }
        out
    }

    /// Whether commands of `toadforce_submit` wait to be run.
    #[inline]
    pub fn toadforce_queued(&self) -> bool {
        self.toadforce.as_deref().is_some_and(|c| c.queued())
    }

    /// Run the commands `toadforce_submit` queued. A command the card
    /// rejects is a bug in the driver, which a debug build stops at.
    #[inline]
    pub fn toadforce_flush(&mut self) {
        if self.toadforce_queued() {
            self.toadforce_run(None);
        }
    }

    /// Whether a host renderer draws the card's triangles
    /// (`toadforce_set_host`).
    pub fn toadforce_hosted(&self) -> bool {
        self.toadforce.as_deref().is_some_and(|c| c.hosted())
    }

    /// Have `host` draw the triangles it takes from now on, or with
    /// None the card's own rasteriser all of them. The queued commands
    /// run first, and what the host before it drew is read back, so
    /// card memory holds every pixel when the renderer changes.
    pub fn toadforce_set_host(&mut self, host: Option<Box<dyn crate::toadforce::gpu::Host>>) {
        self.toadforce_flush();
        if let Some(card) = &mut self.toadforce {
            card.set_host(host, &mut self.vbe.vram);
        }
    }

    /// Whether the card's host renderer has pixels card memory hasn't
    /// (`toadforce::gpu`). False on a card that draws in software.
    #[inline]
    pub fn toadforce_ahead(&self) -> bool {
        self.toadforce.as_deref().is_some_and(|c| c.ahead())
    }

    /// Whether the card's host renderer may have pixels card memory
    /// hasn't among the `len` bytes at `offset`.
    #[inline]
    pub fn toadforce_ahead_over(&self, offset: usize, len: usize) -> bool {
        let (offset, len) = (offset.min(u32::MAX as usize), len.min(u32::MAX as usize));
        self.toadforce
            .as_deref()
            .is_some_and(|c| c.ahead_over(offset as u32, len as u32))
    }

    /// Before the emulator itself reads `len` bytes of card memory at
    /// `offset` with no note of a write after it, or writes them where
    /// it needs the others around them: the queued commands run, and
    /// what the host renderer drew into surfaces with those bytes is
    /// read back whole. A read that only reads takes
    /// `toadforce_reading`.
    #[inline]
    pub fn toadforce_touch(&mut self, offset: usize, len: usize) {
        self.toadforce_flush();
        if self.toadforce_ahead() {
            let end = (offset + len).min(u32::MAX as usize);
            let range = Some((offset as u32, end as u32));
            self.toadforce_read_back(range, Cause::Program);
        }
    }

    /// Before the emulator itself only reads `len` bytes of card memory
    /// at `offset`, for `why`: the queued commands run, and of the
    /// surfaces the host renderer drew into, the rows those bytes lie
    /// in are read back, the rest staying with the renderer. A write
    /// there afterwards goes through `toadforce_writing`.
    #[inline]
    pub fn toadforce_reading(&mut self, offset: usize, len: usize, why: Cause) {
        self.toadforce_flush();
        if self.toadforce_ahead()
            && let Some(card) = &mut self.toadforce
        {
            let end = (offset + len).min(u32::MAX as usize);
            card.settle_rows(&mut self.vbe.vram, (offset as u32, end as u32), why);
        }
    }

    /// Before a service reads the `len` bytes at the linear address
    /// `lin` of the running program, a few at a time, and writes none of
    /// them: of a surface the host renderer has newer pixels of, a
    /// ToadForce reads back the rows these bytes are in and no more.
    /// Without the call the first of the reads fetches the whole surface
    /// (`toadforce_reads`), as it can't know what follows. Memory that
    /// isn't the card's, or isn't there, is left to the reads: they may
    /// leave out bytes between the first and the last, such as those
    /// beside a rectangle, and only what they read may fault.
    pub fn toadforce_will_read(&mut self, lin: u32, len: usize) {
        if !self.toadforce_ahead() {
            return;
        }
        let mut runs: Vec<(usize, usize)> = Vec::new();
        for (at, run) in Self::page_runs(lin, len) {
            let addr = self.guest_mapped(lin.wrapping_add(at as u32));
            let Some(offset) = addr.and_then(|addr| self.vbe.lfb_offset(addr, run)) else {
                return;
            };
            match runs.last_mut() {
                Some((first, len)) if *first + *len == offset => *len += run,
                _ => runs.push((offset, run)),
            }
        }
        for (first, len) in runs {
            if let Some(card) = &mut self.toadforce {
                let end = (first + len).min(u32::MAX as usize) as u32;
                card.fetch_rows(&mut self.vbe.vram, (first as u32, end));
            }
        }
    }

    /// Whether the `len` bytes at the linear address `lin` of the running
    /// program are one range of card memory in a surface that the host
    /// renderer has newer pixels of, so that reading them would wait for
    /// the host's GPU (`Gpu::unfetched`). A page that isn't there isn't
    /// card memory.
    pub(super) fn toadforce_unfetched(&mut self, lin: u32, len: usize) -> bool {
        if !self.toadforce_ahead() {
            return false;
        }
        let mut first = None;
        for (at, run) in Self::page_runs(lin, len) {
            let addr = self.guest_mapped(lin.wrapping_add(at as u32));
            let offset = addr.and_then(|addr| self.vbe.lfb_offset(addr, run));
            let Some(start) = offset.and_then(|offset| offset.checked_sub(at)) else {
                return false;
            };
            if *first.get_or_insert(start) != start {
                return false;
            }
        }
        let (Some(first), Some(card)) = (first, self.toadforce.as_deref()) else {
            return false;
        };
        let end = (first + len).min(u32::MAX as usize) as u32;
        card.unfetched((first as u32, end))
    }

    /// Read back what the host renderer drew into the surfaces that
    /// share a byte with `range` of card memory (all for None).
    #[cold]
    pub fn toadforce_read_back(&mut self, range: Option<(u32, u32)>, why: Cause) {
        if let Some(card) = &mut self.toadforce {
            card.settle_for(&mut self.vbe.vram, range, why);
        }
    }

    /// The processor wrote `len` bytes of card memory at `offset`: the
    /// host renderer's copies of them are stale.
    #[inline]
    pub fn toadforce_wrote(&mut self, offset: usize, len: usize) {
        if let Some(card) = &mut self.toadforce {
            card.wrote(offset as u32, len as u32);
        }
    }

    /// Before the processor writes `len` bytes of card memory at
    /// `offset`: the queued commands run, and where the host renderer
    /// has newer pixels of a surface with those bytes, the card notes
    /// that card memory has these from now on. Nothing is read back:
    /// what was written goes to the host's copy before the host next
    /// uses it (`toadforce::gpu`).
    #[inline]
    pub fn toadforce_writing(&mut self, offset: usize, len: usize) {
        self.toadforce_flush();
        if self.toadforce_ahead()
            && let Some(card) = &mut self.toadforce
        {
            card.writing(offset as u32, len as u32);
        }
    }

    /// `toadforce_writing` for bytes of a block a driver took for
    /// itself just now: the queued commands run only if they may read or
    /// draw there (`ToadForce::queue_may_touch`), so a copy staged in
    /// card memory or a texture put there between two draws doesn't cut
    /// the batch the queue makes of the draws.
    #[inline]
    pub fn toadforce_writing_taken(&mut self, offset: usize, len: usize) {
        let end = (offset + len).min(u32::MAX as usize) as u32;
        let range = (offset as u32, end);
        if self
            .toadforce
            .as_deref()
            .is_some_and(|c| c.queue_may_touch(range))
        {
            self.toadforce_flush();
        }
        if self.toadforce_ahead()
            && let Some(card) = &mut self.toadforce
        {
            card.writing(offset as u32, len as u32);
        }
    }

    /// A driver gave back the `len` bytes of card memory at `offset`,
    /// which commands still queued may read or draw
    /// (`ToadForce::retire`).
    pub fn toadforce_retire(&mut self, offset: u32, len: u32) {
        if let Some(card) = &mut self.toadforce {
            card.retire((offset, offset.saturating_add(len)));
        }
    }

    /// The ranges of card memory given back while the queued commands
    /// were queued, start and end: empty without a card.
    pub fn toadforce_retired(&self) -> &[(u32, u32)] {
        self.toadforce.as_deref().map_or(&[], |c| c.retired())
    }

    /// The program reads `len` bytes of card memory at `offset` through
    /// the bus, up to 4: their value where the host renderer has newer
    /// pixels than card memory, and None where card memory has them. A
    /// read has the bus shared and can't read a surface back into card
    /// memory, so the card answers from the host's pixels, which it
    /// fetches once for as long as the host's copy stays as it is. A
    /// guest driver's commands are read back when its write of
    /// `RING_PUT` returns, so its program never gets here.
    #[inline]
    pub(crate) fn toadforce_reads(&self, offset: usize, len: usize) -> Option<u32> {
        if self.toadforce_ahead() {
            return self.toadforce_read_ahead(offset, len);
        }
        None
    }

    #[cold]
    fn toadforce_read_ahead(&self, offset: usize, len: usize) -> Option<u32> {
        let card = self.toadforce.as_deref()?;
        card.read_ahead(offset as u32, len as u32, &self.vbe.vram)
    }

    /// The screen is about to be drawn from card memory: what the host
    /// renderer drew into the bytes of the picture is read back. Those
    /// are the Super VGA's, from the start latched at the last retrace
    /// (`video::render_vbe`), which is the card's own mode while it
    /// shows one and a mode the video BIOS set otherwise.
    pub(crate) fn toadforce_show(&mut self) {
        // The window is drawn from the host's copy this frame
        // (`toadforce_host_picture`).
        if self
            .toadforce
            .as_deref_mut()
            .is_some_and(|c| c.host_presents())
        {
            return;
        }
        if !self.toadforce_ahead() || self.video_mode != VideoMode::Vesa {
            return;
        }
        let Some((start, end)) = self.vbe.picture() else {
            return;
        };
        let clamp = |at: u64| at.min(u32::MAX as u64) as u32;
        self.toadforce_read_back(Some((clamp(start), clamp(end))), Cause::Show);
    }

    /// The picture on the screen as a surface of the card, when the
    /// host renderer has every pixel of it and can show it from its
    /// own copy: a direct colour mode shown at its own size. The next
    /// `toadforce_show` then reads nothing back, and the caller draws
    /// the window from the host's copy instead of from card memory.
    ///
    /// The surface is the picture's, at `vbe.latched_start`, which is
    /// the one card memory is drawn from too (`Vbe::picture`), so both
    /// renderers show the same frame. In the card's own mode that is
    /// the surface the card shows as of the commands it has run
    /// (`toadforce_picture`); the queued ones stay queued.
    pub fn toadforce_host_picture(&mut self) -> Option<crate::toadforce::format::Surface> {
        use crate::toadforce::format::Surface;
        if self.video_mode != VideoMode::Vesa || !self.toadforce_hosted() {
            return None;
        }
        let mode = self.vbe.mode?;
        if self.vbe.scale() != 1 {
            return None;
        }
        let format = match mode.bpp {
            16 => Format::R5G6B5,
            32 => Format::X8R8G8B8,
            _ => return None,
        };
        let surface = Surface {
            offset: self.vbe.latched_start,
            pitch: self.vbe.pitch,
            width: mode.width as u32,
            height: mode.height as u32,
            format,
        };
        let card = self.toadforce.as_deref_mut()?;
        card.host_shows(&surface, &mut self.vbe.vram)
            .then_some(surface)
    }

    /// Have the card record what it is given to draw (`ToadForce::
    /// record`), or with no `path` end its recording. False without a
    /// card or when the file can't be made.
    pub fn toadforce_record(&mut self, path: Option<&std::path::Path>, flips: u32) -> bool {
        self.toadforce_flush();
        let Some(card) = self.toadforce.as_deref_mut() else {
            return false;
        };
        match path {
            Some(path) => card.record(path, flips).is_ok(),
            None => {
                card.record_end();
                true
            }
        }
    }

    /// Have the card run `words`, or its queue.
    fn toadforce_run(&mut self, words: Option<&[u32]>) {
        let _profile = crate::profile::zone(crate::profile::Zone::ToadForce);
        let live = self.toadforce_live();
        let Some(card) = &mut self.toadforce else {
            return;
        };
        let clean = card.read(regs::ERROR, live) == 0;
        let fx = match words {
            Some(words) => card.submit(words, &mut self.vbe.vram, live),
            None => card.run_queue(&mut self.vbe.vram, live),
        };
        let error = card.read(regs::ERROR, live);
        if clean && error != 0 {
            self.log_string(&format!(
                "[TOADFORCE] A built-in driver's command was rejected with error {}",
                error
            ));
            debug_assert!(
                false,
                "a built-in driver's command was rejected: error {error}"
            );
        }
        self.toadforce_effects(fx);
    }

    /// Carry out what an access to the card changed outside it.
    fn toadforce_effects(&mut self, fx: Effects) {
        for (first, end) in fx.drawn {
            if self.video_mode == VideoMode::Vesa
                && let Some((top, bottom)) =
                    self.vbe.frame_rows(first as usize, (end - first) as usize)
            {
                self.vga.mark_dirty_rows(top, bottom);
            }
        }
        match fx.display {
            Change::Mode => self.toadforce_settle(),
            Change::Picture => self.toadforce_picture(),
            Change::None => {}
        }
        self.sync_toadforce_irq();
    }

    /// The VGA's timing may have changed: a mode set, a write to its
    /// registers, or the card's mode ending, which gives the VGA its
    /// own timing back. While the VGA has the screen, the card counts
    /// its retraces (chapter 6 of `docs/toadforce-spec.md`): those up to
    /// now with the timing they had, and those from now on with the new
    /// one, at its rate and its place in the frame. The card is reached
    /// only when the timing is another, so the many writes to the VGA
    /// that leave it alone cost a comparison.
    ///
    /// Every place that changes the VGA's timing on a machine with the
    /// card calls this when it is done. Without the call the card
    /// would go on counting with the old timing until something next
    /// reached it, and `FRAME` and the blank's interrupt would depend
    /// on when that was.
    pub(crate) fn toadforce_retime(&mut self) {
        if self.toadforce.is_none() {
            return;
        }
        let live = self.toadforce_live();
        let Some(card) = &mut self.toadforce else {
            return;
        };
        if !card.display.retimed(live) {
            return;
        }
        let fx = card.service(live);
        self.toadforce_effects(fx);
    }

    /// The surface the card shows moved, or a colour of its palette or
    /// its gamma ramp changed.
    ///
    /// The screen shows the surface at `MODE_START` from the moment it
    /// changes ("Flips" in `docs/toadforce-spec.md`): the window,
    /// screenshots, recordings and the debugger's frames, with either
    /// renderer (`toadforce_host_picture`). That surface is the frame
    /// the program finished. The one latched at the last retrace is the
    /// one a program that flipped at once draws its next frame into, as
    /// the built-in Windows' DirectDraw does after every Flip: shown
    /// until the next retrace, it would be that frame half drawn, and a
    /// screenshot at a fixed emulated time can land there (No One Lives
    /// Forever clears it to black right after the flip).
    fn toadforce_picture(&mut self) {
        let Some(card) = self.toadforce.as_deref() else {
            return;
        };
        if card.display.shown().is_none() {
            return;
        }
        let start = card.display.start();
        if self.vbe.start != start {
            self.vbe.start = start;
            self.note_display_start();
        }
        if self.vbe.latched_start != start {
            self.vbe.latched_start = start;
            // The flip counts for the frame rate at the next retrace,
            // which finds nothing left to latch.
            self.vga.flipped = true;
        }
        self.vga.mark_dirty_full();
    }

    /// Make the screen what the card's display says: its own mode, as a
    /// mode of the Super VGA's with the card's timing, or the VGA's
    /// picture as it was before the card's mode took the screen.
    pub(crate) fn toadforce_settle(&mut self) {
        let Some(card) = self.toadforce.as_deref_mut() else {
            return;
        };
        let shown = card.display.shown().copied();
        let start = card.display.start();
        match shown {
            Some(shown) => {
                if card.display.legacy.is_none() {
                    let vbe = &self.vbe;
                    let vesa = (self.video_mode == VideoMode::Vesa)
                        .then_some(vbe.mode)
                        .flatten();
                    card.display.legacy = Some(Legacy {
                        video_mode: self.video_mode,
                        vesa: vesa.map(|m| (m.number, m.width, m.height)),
                        vesa_bpp: vesa.map_or(0, |m| m.bpp),
                        timing: self.vga.fixed_timing(),
                        lfb: vbe.lfb,
                        pitch: vbe.pitch,
                        start: vbe.start,
                    });
                }
                let timing = shown.timing();
                let mode = scanout(&shown);
                if self.vbe.mode != Some(mode) || self.vbe.pitch != shown.pitch {
                    let line = format!(
                        "[TOADFORCE] Display {}x{}, {} bits a pixel, {} bytes a line, {} Hz",
                        shown.width, shown.height, mode.bpp, shown.pitch, shown.refresh
                    );
                    self.log_string(&line);
                }
                self.vbe.mode = Some(mode);
                self.vbe.lfb = true;
                self.vbe.pitch = shown.pitch;
                self.vbe.start = start;
                self.vbe.latched_start = start;
                self.video_mode = VideoMode::Vesa;
                self.vga.set_fixed_timing(Some(timing));
            }
            None => {
                let Some(legacy) = card.display.legacy.take() else {
                    return;
                };
                self.vbe.mode = legacy.vesa.map(|(number, width, height)| VbeMode {
                    number,
                    width,
                    height,
                    bpp: legacy.vesa_bpp,
                    timing: legacy.timing.unwrap_or(vbe::timing_for(height)),
                });
                self.vbe.lfb = legacy.lfb;
                self.vbe.pitch = legacy.pitch;
                self.vbe.start = legacy.start;
                self.vbe.latched_start = legacy.start;
                self.video_mode = legacy.video_mode;
                self.vga.set_fixed_timing(legacy.timing);
                // A standard mode is the one the VGA's registers
                // describe now. A program may have written them under
                // the card's mode, where a switch they make doesn't
                // show (`settle_register_mode`).
                if legacy.video_mode != VideoMode::Vesa {
                    self.show_register_mode();
                }
                self.log_string(&format!(
                    "[TOADFORCE] Back to the VGA's {:?}",
                    self.video_mode
                ));
            }
        }
        self.note_display_start();
        self.vga.mark_dirty_full();
        // The write that ended or began the card's mode had the VGA's
        // timing as it was before this: the card counts with the one
        // the display has now.
        self.toadforce_retime();
    }

    /// The colours of the card's own mode, while it shows one.
    pub fn toadforce_palette(&self) -> Option<&[u32; 256]> {
        let display = &self.toadforce.as_deref()?.display;
        display.shown().map(|_| display.palette())
    }

    /// Whether the card shows a mode of its own in direct colour, whose
    /// picture goes through its gamma ramp (`GAMMA`).
    pub fn toadforce_direct_colour(&self) -> bool {
        self.toadforce
            .as_deref()
            .is_some_and(|c| c.display.direct_colour())
    }

    /// The colours the components of the card's picture show as, while
    /// they aren't their own (`ToadForce::picture_ramp`): its gamma ramp,
    /// then the screen's own gamma.
    pub fn toadforce_gamma(&self) -> Option<[u32; 256]> {
        self.toadforce.as_deref()?.picture_ramp()
    }

    /// The screen's own gamma for the card's picture (`toadforce_gamma`),
    /// or None. Its picture is drawn again when it changes.
    pub fn set_toadforce_gamma(&mut self, gamma: Option<f32>) {
        let Some(card) = self.toadforce.as_deref_mut() else {
            return;
        };
        if card.set_screen_gamma(gamma) && card.display.direct_colour() {
            self.vga.request_repaint();
        }
    }

    /// A state was loaded: the linear frame buffer is where its card has
    /// BAR 1, and the card's own mode, which a state doesn't keep the
    /// Super VGA's description of, is described again.
    pub(crate) fn toadforce_after_load(&mut self) {
        self.toadforce_moved();
        // Card memory is the state's: a host renderer starts from it.
        if let Some(card) = &mut self.toadforce {
            card.forget();
        }
        let shown = self
            .toadforce
            .as_deref()
            .and_then(|c| c.display.shown().copied());
        if let Some(shown) = shown {
            self.vbe.mode = Some(scanout(&shown));
            self.vga.set_fixed_timing(Some(shown.timing()));
            // The picture is the surface the card shows, also in a
            // state saved by a build that kept the one latched at the
            // retrace (`toadforce_picture`).
            let start = self.toadforce.as_deref().map_or(0, |c| c.display.start());
            self.vbe.start = start;
            self.vbe.latched_start = start;
        }
    }

    /// The video BIOS sets a mode: it writes 0 to `MODE_ENABLE` first,
    /// so that the VGA has the screen for the mode it sets.
    pub(crate) fn toadforce_mode_set(&mut self) {
        if self.toadforce() {
            self.toadforce_register_write(regs::MODE_ENABLE, 0);
        }
    }

    /// A reset of the machine: the card as a write of 1 to `RESET`
    /// leaves it.
    pub fn reset_toadforce(&mut self) {
        if self.toadforce() {
            self.toadforce_register_write(regs::RESET, 1);
        }
    }

    /// A BAR, the card's decoding or its interrupt line changed: the
    /// linear frame buffer is where BAR 1 says, while its window
    /// decodes (`toadforce_window`), the registers and the ring are
    /// where `toadforce_at` finds them, and a request the card has up
    /// moves to the new line.
    pub(crate) fn toadforce_moved(&mut self) {
        if !self.toadforce() {
            return;
        }
        *self.vbe.lfb_base = self.toadforce_window(Bar::Memory).map(|(base, _)| base);
        let decoded = [
            self.toadforce_window(Bar::Registers),
            self.toadforce_window(Bar::Ring),
        ];
        if let Some(card) = &mut self.toadforce {
            card.decoded = decoded;
        }
        self.sync_toadforce_irq();
    }

    /// Drive the card's interrupt line: raise the request when INTA#
    /// goes up, withdraw it when it drops, and have the timer wake the
    /// card for what it waits for.
    pub(crate) fn sync_toadforce_irq(&mut self) {
        let Some(card) = self.toadforce.as_deref_mut() else {
            return;
        };
        let line = card.irq();
        let old = std::mem::replace(&mut card.irq_up, line);
        self.clock.schedule(self.next_event());
        if old == line {
            return;
        }
        if let Some(old) = old {
            self.withdraw_irq(old);
        }
        if let Some(irq) = line {
            self.pic.raise(irq);
        }
        self.refresh_irq();
    }

    /// Withdraw the request the card has up, before the card goes away.
    fn lower_toadforce_irq(&mut self) {
        let up = self.toadforce.as_deref_mut().and_then(|c| c.irq_up.take());
        if let Some(irq) = up {
            self.withdraw_irq(irq);
            self.refresh_irq();
        }
    }

    /// The interrupt request the card has up.
    pub(crate) fn toadforce_irq_up(&self) -> Option<u8> {
        self.toadforce.as_deref().and_then(|c| c.irq_up)
    }

    /// When the card next changes by itself, in PIT ticks: the vertical
    /// blank it raises an interrupt at or flips at, or the moment the
    /// queue of `toadforce_submit` is due to run.
    pub(crate) fn toadforce_next_event(&self) -> Option<u64> {
        let ns = self.toadforce.as_deref()?.next_event()?;
        // By way of the instruction the blank begins at. The clock's
        // ticks and its nanoseconds are each rounded down from the
        // instruction count at every change of speed, so they drift
        // apart, and a blank's nanoseconds counted as ticks from the
        // clock's zero would come later with every change. The tick
        // after that instruction's: by then the blank has begun. The
        // answer depends on the blank and the clock alone, not on when
        // it is asked for, which the host's timing decides.
        let at = self.clock.icount_at_ns(ns);
        Some(self.clock.ticks_at(at) + 1)
    }

    /// Bring the card up to now, at the time `toadforce_next_event`
    /// gave.
    pub(crate) fn toadforce_service(&mut self) {
        let live = self.toadforce_live();
        if self.toadforce.as_deref().is_some_and(|c| c.queue_due(live)) {
            self.toadforce_flush();
        }
        if let Some(card) = &mut self.toadforce {
            let fx = card.service(live);
            self.toadforce_effects(fx);
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use crate::cpu::Cpu;
    use crate::deterministic::{Deterministic, default_start};
    use crate::exec::NoHook;
    use crate::toadforce::command::encode;
    use crate::toadforce::format::{Format, Rect, Surface};
    use crate::toadforce::gpu::{Batch, Clear, Decline, Host, Pages};
    use crate::toadforce::level1::{self, Target};
    use crate::toadforce::raster::pipeline::DrawState;
    use crate::toadforce::regs;
    use crate::video::adapter::{Adapter, VideoSetup};
    use crate::video::vbe::LFB_BASE;
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    const BACK: u32 = 2 << 20;

    /// A machine showing the card's 640x480 mode of 32-bit pixels, its
    /// surface at 0 white, with a frame begun after the last retrace.
    fn machine() -> Box<Cpu> {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        let setup = VideoSetup {
            adapter: Adapter::ToadForce,
            ..Default::default()
        };
        crate::video::bios::install(&mut cpu.bus, setup);
        crate::interrupts::int10::set_mode(&mut cpu, 0x03);
        let bus = &mut cpu.bus;
        for (register, value) in [
            (regs::MODE_WIDTH, 640),
            (regs::MODE_HEIGHT, 480),
            (regs::MODE_FORMAT, Format::X8R8G8B8.code()),
            (regs::MODE_PITCH, 640 * 4),
            (regs::MODE_REFRESH, 60),
            (regs::MODE_ENABLE, 1),
        ] {
            bus.toadforce_register_write(register, value);
        }
        draw(bus, 0, 0x00FF_FFFF);
        let frame = bus.vga.timing().frame_ns();
        let ns = frame - bus.clock.now_ns() % frame + frame / 4;
        bus.clock.icount += (ns * bus.clock.cycles_per_ms() as u64).div_ceil(1_000_000);
        bus.sync_display();
        cpu
    }

    /// Fill the 640x480 surface at `offset` with `colour`, as the
    /// built-in driver's commands do.
    fn draw(bus: &mut crate::bus::Bus, offset: u32, colour: u32) {
        let surface = Surface {
            offset,
            pitch: 640 * 4,
            width: 640,
            height: 480,
            format: Format::X8R8G8B8,
        };
        let whole = Rect {
            left: 0,
            top: 0,
            width: 640,
            height: 480,
        };
        let mut words = Vec::new();
        encode::fill(&mut words, &surface, &whole, colour);
        bus.toadforce_submit(&words);
        bus.toadforce_flush();
    }

    fn flip(bus: &mut crate::bus::Bus, offset: u32, wait: bool) {
        let mut words = Vec::new();
        encode::flip(&mut words, offset, wait);
        bus.toadforce_submit(&words);
        bus.toadforce_flush();
    }

    /// The first pixel of the picture: the surface it starts at, and its
    /// bytes there.
    fn shown(bus: &crate::bus::Bus) -> (u64, u32) {
        let (start, _) = bus.vbe.picture().unwrap();
        let at = start as usize;
        let pixel = u32::from_le_bytes(bus.vbe.vram[at..at + 4].try_into().unwrap());
        (start, pixel & 0x00FF_FFFF)
    }

    #[test]
    fn a_flip_at_once_shows_before_the_retrace() {
        let mut cpu = machine();
        let bus = &mut cpu.bus;
        draw(bus, BACK, 0x0000_FF00);
        flip(bus, BACK, false);
        // The next frame begins in the surface shown until now.
        draw(bus, 0, 0);
        bus.sync_display();
        assert_eq!(shown(bus), (BACK as u64, 0x0000_FF00));
        assert_eq!(bus.toadforce_register(regs::MODE_START), BACK);
    }

    #[test]
    fn a_state_from_a_build_that_lagged_shows_the_card_surface() {
        let mut cpu = machine();
        let bus = &mut cpu.bus;
        draw(bus, BACK, 0x0000_FF00);
        flip(bus, BACK, false);
        // An older build kept the start latched at the last retrace
        // until the next one.
        bus.vbe.latched_start = 0;
        bus.toadforce_after_load();
        assert_eq!(shown(bus), (BACK as u64, 0x0000_FF00));
    }

    #[test]
    fn a_flip_that_waits_shows_at_the_blank() {
        let mut cpu = machine();
        let bus = &mut cpu.bus;
        draw(bus, BACK, 0x0000_FF00);
        flip(bus, BACK, true);
        bus.sync_display();
        assert_eq!(shown(bus), (0, 0x00FF_FFFF));
        assert_eq!(bus.toadforce_register(regs::MODE_START), 0);
        let frame = bus.vga.timing().frame_ns();
        bus.clock.icount += (frame * bus.clock.cycles_per_ms() as u64).div_ceil(1_000_000);
        bus.service_timers();
        bus.sync_display();
        assert_eq!(shown(bus), (BACK as u64, 0x0000_FF00));
        assert_eq!(bus.toadforce_register(regs::MODE_START), BACK);
    }

    /// A host renderer that takes a `CLEAR` and nothing else. It counts
    /// the surfaces read back, whose first pixel it gives as green.
    struct ClearsOnly(Rc<Cell<u32>>);

    /// The rows that `Rows` read, first to after last, each read's.
    pub(crate) type RowsRead = Rc<RefCell<Vec<(u32, u32)>>>;

    /// What `host_ahead` gives.
    pub(crate) type HostAhead = (Rc<Cell<u32>>, RowsRead, fn(u32, u32) -> u32);

    /// `ClearsOnly` for a surface of 32 bits a pixel that reads rows
    /// too: the pixel (x, y) is `Rows::pixel(x, y)`.
    struct Rows(ClearsOnly, RowsRead);

    impl Rows {
        fn pixel(x: u32, y: u32) -> u32 {
            0x0040_0000 | y << 8 | x
        }
    }

    /// Give the card a host renderer that has newer pixels of `colour`
    /// (32 bits a pixel) than card memory. What the host is asked for
    /// comes in the counter (whole surfaces) and the list (rows), and
    /// the function gives the pixels it has.
    pub(crate) fn host_ahead(bus: &mut crate::bus::Bus, colour: Surface) -> HostAhead {
        let (whole, rows) = (Rc::new(Cell::new(0)), RowsRead::default());
        let host = Rows(ClearsOnly(Rc::clone(&whole)), Rc::clone(&rows));
        bus.toadforce_set_host(Some(Box::new(host)));
        // The level that has `CLEAR`.
        bus.toadforce_register_write(regs::LEVEL, 1);
        let target = Target {
            colour,
            depth: None,
        };
        let mut words = Vec::new();
        level1::encode::render_target(&mut words, Some(&target));
        level1::encode::clear(&mut words, level1::CLEAR_COLOUR, 0, 0.0, 0, &[]);
        bus.toadforce_submit(&words);
        bus.toadforce_flush();
        assert!(bus.toadforce_ahead());
        (whole, rows, Rows::pixel)
    }

    impl Host for Rows {
        fn screen(&mut self, _size: Option<(u32, u32)>) {}

        fn name(&self) -> &str {
            "rows"
        }

        fn declines(&self, state: &DrawState) -> Option<Decline> {
            self.0.declines(state)
        }

        fn draw(&mut self, _: &Batch, _: &[u8], _: &Pages) -> Vec<Surface> {
            Vec::new()
        }

        fn clear(&mut self, clear: &Clear, _: &[u8], _: &Pages) -> Option<Surface> {
            Some(clear.surface)
        }

        fn fill(&mut self, _: &Surface, _: &Rect, _: u32, _: &[u8], _: &Pages) -> Option<Surface> {
            None
        }

        fn blt(
            &mut self,
            _: &Surface,
            _: &Rect,
            _: &Surface,
            _: &Rect,
            _: Option<u32>,
            _: &[u8],
            _: &Pages,
        ) -> Option<Surface> {
            None
        }

        fn write(&mut self, _: &Surface, _: &[Rect], _: &[u8]) -> bool {
            false
        }

        fn read_back(&mut self, surface: &Surface, memory: &mut [u8], _: Option<&Pages>) -> bool {
            let whole = (0, surface.height);
            self.read_back_rows(surface, whole, memory, false);
            self.1.borrow_mut().pop();
            self.0.0.set(self.0.0.get() + 1);
            true
        }

        fn read_back_rows(
            &mut self,
            s: &Surface,
            rows: (u32, u32),
            memory: &mut [u8],
            _: bool,
        ) -> bool {
            self.1.borrow_mut().push(rows);
            for y in rows.0..rows.1 {
                for x in 0..s.width {
                    let pixel = Rows::pixel(x, y).to_le_bytes();
                    memory[s.at(x, y)..][..4].copy_from_slice(&pixel);
                }
            }
            true
        }

        fn submit(&mut self) {}

        fn forget(&mut self) {}
    }

    #[test]
    fn a_service_reading_part_of_a_surface_has_its_rows_read_back_alone() {
        let mut cpu = machine();
        let bus = &mut cpu.bus;
        // Open, as it is while Windows runs.
        bus.set_a20(true);
        let colour = Surface {
            offset: BACK,
            pitch: 640 * 4,
            width: 640,
            height: 480,
            format: Format::X8R8G8B8,
        };
        let (whole, rows, pixel) = host_ahead(bus, colour);
        let at = |x, y| (LFB_BASE + colour.at(x, y)) as u32;
        let read = |bus: &mut crate::bus::Bus, x, y| {
            let mut bytes = [0; 4];
            bus.guest_read_bytes(at(x, y), &mut bytes);
            u32::from_le_bytes(bytes)
        };
        // 64 pixels of 64 rows, over many pages: one read of the GPU.
        let len = (at(63, 163) + 4 - at(0, 100)) as usize;
        bus.toadforce_will_read(at(0, 100), len);
        assert_eq!(*rows.borrow(), [(100, 164)]);
        for (x, y) in [(0, 100), (63, 100), (5, 130), (63, 163)] {
            assert_eq!(read(bus, x, y), pixel(x, y));
        }
        assert_eq!((whole.get(), rows.borrow().len()), (0, 1));
        // The host's pixels still are the newer ones of the other rows.
        for (x, y) in [(0, 99), (639, 164), (3, 479)] {
            assert_eq!(read(bus, x, y), pixel(x, y));
        }
        assert_eq!((whole.get(), rows.borrow().len()), (1, 1));
        // Other memory asks for nothing.
        bus.toadforce_will_read(0x1_0000, 0x4000);
        assert_eq!((whole.get(), rows.borrow().len()), (1, 1));
    }

    /// A page that isn't there may be one the reads leave out, beside
    /// the rectangle: looking ahead over it is no fault, and the reads
    /// go on as without the look.
    #[test]
    fn looking_ahead_over_a_missing_page_is_no_fault() {
        let mut cpu = machine();
        let bus = &mut cpu.bus;
        let colour = Surface {
            offset: BACK,
            pitch: 640 * 4,
            width: 640,
            height: 480,
            format: Format::X8R8G8B8,
        };
        let (whole, rows, pixel) = host_ahead(bus, colour);
        let (directory, table, lin) = (0x2_0000u32, 0x2_1000u32, 0x40_0000u32);
        bus.write_32(directory as usize + 4, table | 7);
        for page in 0..32u32 {
            let present = if page == 3 { 0 } else { 7 };
            let to = (LFB_BASE + BACK as usize) as u32 + page * 0x1000;
            bus.write_32((table + page * 4) as usize, to | present);
        }
        bus.guest_paging = Some(crate::cpu::paging::GuestPaging {
            cr3: directory,
            user: true,
            write_protect: true,
            pse: false,
        });
        bus.toadforce_will_read(lin, 0x8000);
        assert!(!bus.guest_faulted());
        assert_eq!((whole.get(), rows.borrow().len()), (0, 0));
        let mut bytes = [0; 4];
        bus.guest_read_bytes(lin + 2560 * 2, &mut bytes);
        assert_eq!(u32::from_le_bytes(bytes), pixel(0, 2));
        assert!(!bus.guest_faulted());
        // With all its pages there, the rows are read back alone.
        bus.write_32(
            (table + 12) as usize,
            ((LFB_BASE + BACK as usize) as u32 + 0x3000) | 7,
        );
        let (whole, rows, _) = host_ahead(bus, colour);
        bus.toadforce_will_read(lin, 0x8000);
        assert_eq!((whole.get(), rows.borrow().clone()), (0, vec![(0, 13)]));
    }

    impl Host for ClearsOnly {
        fn screen(&mut self, _size: Option<(u32, u32)>) {}

        fn name(&self) -> &str {
            "clears only"
        }

        fn declines(&self, _: &DrawState) -> Option<Decline> {
            Some(Decline::NoHost)
        }

        fn draw(&mut self, _: &Batch, _: &[u8], _: &Pages) -> Vec<Surface> {
            Vec::new()
        }

        fn clear(&mut self, clear: &Clear, _: &[u8], _: &Pages) -> Option<Surface> {
            Some(clear.surface)
        }

        fn fill(&mut self, _: &Surface, _: &Rect, _: u32, _: &[u8], _: &Pages) -> Option<Surface> {
            None
        }

        fn blt(
            &mut self,
            _: &Surface,
            _: &Rect,
            _: &Surface,
            _: &Rect,
            _: Option<u32>,
            _: &[u8],
            _: &Pages,
        ) -> Option<Surface> {
            None
        }

        fn write(&mut self, _: &Surface, _: &[Rect], _: &[u8]) -> bool {
            false
        }

        fn read_back(&mut self, surface: &Surface, memory: &mut [u8], _: Option<&Pages>) -> bool {
            self.0.set(self.0.get() + 1);
            let at = surface.offset as usize;
            memory[at..at + 4].copy_from_slice(&0x0000_FF00u32.to_le_bytes());
            true
        }

        fn read_back_rows(
            &mut self,
            _: &Surface,
            _: (u32, u32),
            _: &mut [u8],
            _: bool,
        ) -> bool {
            false
        }

        fn submit(&mut self) {}

        fn forget(&mut self) {}
    }

    #[test]
    fn a_deterministic_run_reads_the_picture_back_only_when_asked() {
        // It latches the display every emulated millisecond. Read back
        // there, the picture would come from the GPU for every frame a
        // game shows, as it doesn't in play.
        const MS: u64 = 1_000_000;
        let mut mode = Deterministic::new(default_start());
        let mut cpu = machine();
        let read_backs = Rc::new(Cell::new(0));
        let host = ClearsOnly(Rc::clone(&read_backs));
        cpu.bus.toadforce_set_host(Some(Box::new(host)));
        // The level that has `CLEAR`.
        cpu.bus.toadforce_register_write(regs::LEVEL, 1);
        let colour = Surface {
            offset: 0,
            pitch: 640 * 4,
            width: 640,
            height: 480,
            format: Format::X8R8G8B8,
        };
        let target = Target {
            colour,
            depth: None,
        };
        let mut words = Vec::new();
        level1::encode::render_target(&mut words, Some(&target));
        level1::encode::clear(&mut words, level1::CLEAR_COLOUR, 0x0000_FF00, 0.0, 0, &[]);
        cpu.bus.toadforce_submit(&words);
        cpu.bus.toadforce_flush();
        assert!(cpu.bus.toadforce_ahead());

        for _ in 0..3 {
            let clock = &mut cpu.bus.clock;
            let end = clock.icount_at_ns((clock.now_ns() / MS + 1) * MS);
            // The last instruction of the millisecond.
            clock.icount = end - 1;
            let (_, reached) = mode.step(&mut cpu, &mut NoHook, false, end);
            assert!(reached.is_some());
        }
        assert_eq!(read_backs.get(), 0);
        assert!(cpu.bus.toadforce_ahead());

        // The window's frames, which may read it back, end at the same
        // emulated time however far the host's clock would run them.
        let clock = &cpu.bus.clock;
        let end = |ms: u64| mode.frame_end(&cpu, clock.icount_at_ns(clock.now_ns() + ms * MS));
        assert_eq!(end(16), end(41));

        // A hash is of the picture, which card memory gets for it.
        let frame = crate::scenario::frame(&mut cpu.bus);
        assert_eq!(read_backs.get(), 1);
        assert_eq!(frame.rgba[..3], [0, 255, 0]);
    }
}
