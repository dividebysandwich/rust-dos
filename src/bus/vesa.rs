//! The VESA BIOS's memory and modes as the user sets them (`extra_vesa_modes`,
//! `vesa_memory`; `video::vesa_setup`).

use super::Bus;
use crate::video::adapter::Adapter;
use crate::video::vbe::{VRAM_SIZE, VbeMode, WINDOW_SIZE, is_large};
use crate::video::vesa_setup::auto_memory;

impl Bus {
    /// Give the display adapter's VESA BIOS the memory and the modes that
    /// `vesa` asks for, on an adapter that takes them, and put the list of
    /// its modes into the ROM. A ToadForce keeps its memory, and the BIOS
    /// has the first part of it.
    pub fn fit_vesa(&mut self) {
        let adapter = *self.vga.adapter;
        let card = self.toadforce.as_deref().map(|card| card.memory());
        let card_memory = card.unwrap_or(self.toadforce_memory);
        let memory = self.vesa.memory_on(adapter, card_memory);
        if card.is_none() && self.vbe.vram.len() != memory {
            self.vbe.resize(memory);
        }
        self.vbe.memory = memory;
        self.vbe.total = memory;
        self.vbe.added = self.vesa.modes_for(adapter, memory);
        if adapter.has_vbe() {
            crate::interrupts::vbe::install_mode_list(self, adapter);
        }
    }

    /// The bytes of video memory that `mode` has. With `vesa_memory=auto`
    /// a larger mode of the Super VGA has room for three pictures, as
    /// `VesaSetup::memory_bytes` says why, also where function 00h
    /// reports less: the total stays what it always was for the programs
    /// that use the other modes, and function 01h tells the pages of each
    /// mode. That is rust-dos's own choice: VBE 2.0 (4.3) has the total be
    /// all the memory there is.
    pub fn mode_memory(&self, mode: &VbeMode) -> usize {
        let auto = *self.vga.adapter == Adapter::Svga && self.vesa.memory.is_none();
        if auto && is_large(mode.number) {
            auto_memory(mode.picture_bytes()).max(self.vbe.total)
        } else {
            self.vbe.total
        }
    }

    /// The most video memory that any mode of the BIOS's list has.
    pub(crate) fn most_mode_memory(&self) -> usize {
        let listed = self.vbe.listed(*self.vga.adapter);
        let most = listed.map(|mode| self.mode_memory(&mode)).max();
        most.unwrap_or(0).max(self.vbe.total)
    }

    /// Give the VESA BIOS `memory` bytes, for the mode set or left.
    pub(crate) fn use_vesa_memory(&mut self, memory: usize) {
        if self.vbe.memory != memory {
            self.vbe.resize(memory);
            self.vbe.memory = memory;
        }
    }

    /// Back to the standard VGA modes, whose writes take the card's own
    /// time again from this instruction on.
    pub fn end_vesa_mode(&mut self) {
        self.vbe.reset();
        self.use_vesa_memory(self.vbe.total);
        self.refresh_video_cost();
    }

    /// The memory window's bank for the value `bank` of the CRTC's bank
    /// registers: the bits that count the banks there are.
    pub(super) fn vesa_bank(&self, bank: u32) -> u32 {
        bank & (self.vbe.memory / WINDOW_SIZE - 1) as u32
    }

    /// What CRTC registers 69h to 6Bh read as: the high bits of the
    /// display start and the window's bank, which the VBE protected-mode
    /// interface writes there. On a 3dfx card they are rust-dos's own:
    /// the Voodoo3's documented CRTC registers end at 26h (3dfx's Avenger
    /// specification 1.0, 5.6).
    pub(super) fn vesa_crtc_read(&self, index: u8) -> u8 {
        match index {
            0x69 => self.vbe.start_high,
            0x6A => self.vbe.bank as u8,
            0x6B => (self.vbe.bank >> 8) as u8,
            _ => 0,
        }
    }

    /// Whether the VESA BIOS has more than 4 MB, or modes beside its
    /// adapter's own, which a saved state then keeps (`Vbe::save_modes`).
    /// A Super VGA has some unless `extra_vesa_modes=none` is set.
    pub(super) fn vesa_set(vbe: &crate::video::vbe::Vbe) -> bool {
        vbe.total != VRAM_SIZE || !vbe.added.is_empty()
    }
}
