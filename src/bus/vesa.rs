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
        let mut memory = if adapter.takes_vesa_modes() {
            self.vesa.memory_bytes()
        } else {
            VRAM_SIZE
        };
        match self.toadforce.as_deref() {
            Some(card) => memory = memory.min(card.memory() as usize),
            None if self.vbe.vram.len() != memory => self.vbe.resize(memory),
            None => {}
        }
        self.vbe.memory = memory;
        self.vbe.added = self.vesa.modes_for(adapter, memory);
        crate::interrupts::vbe::install_mode_list(self, adapter);
    }

    /// The memory window's bank for the value `bank` of the CRTC's bank
    /// registers: the bits that count the banks there are.
    pub(super) fn vesa_bank(&self, bank: u32) -> u32 {
        bank & (self.vbe.memory / WINDOW_SIZE - 1) as u32
    }

    /// Whether the VESA BIOS has something else than an unset
    /// configuration gives it, which a saved state then keeps
    /// (`Vbe::save_modes`).
    pub(super) fn vesa_set(vbe: &crate::video::vbe::Vbe) -> bool {
        vbe.memory != VRAM_SIZE || !vbe.added.is_empty()
    }
}
