//! The VESA BIOS's memory and modes as the user sets them (`extra_vesa_modes`,
//! `vesa_memory`; `video::vesa_setup`).

use super::Bus;
use crate::video::vbe::{VRAM_SIZE, WINDOW_SIZE};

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
        self.vbe.added = self.vesa.modes_for(adapter, memory);
        if adapter.has_vbe() {
            crate::interrupts::vbe::install_mode_list(self, adapter);
        }
    }

    /// Back to the standard VGA modes, whose writes take the card's own
    /// time again from this instruction on.
    pub fn end_vesa_mode(&mut self) {
        self.vbe.reset();
        self.refresh_video_cost();
    }

    /// The memory window's bank for the value `bank` of the CRTC's bank
    /// registers: the bits that count the banks there are.
    pub(super) fn vesa_bank(&self, bank: u32) -> u32 {
        bank & (self.vbe.memory / WINDOW_SIZE - 1) as u32
    }

    /// What CRTC registers 69h to 6Bh read as: the high bits of the
    /// display start and the window's bank, which the VBE protected-mode
    /// interface writes there.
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
        vbe.memory != VRAM_SIZE || !vbe.added.is_empty()
    }
}
