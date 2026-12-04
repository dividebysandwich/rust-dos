//! The AWE32's 32 voices set up as a SoundFont driver sets them, with the
//! filter presets SoundFont presets use: what `benches/audio.rs` times and
//! `benches/icount.rs` counts.

use rust_dos::awe32::Emu8000;
use rust_dos::bus::Bus;
use std::sync::Arc;

/// Frames of one 60 Hz video frame at 44.1 kHz.
pub const FRAMES: usize = 735;

// The chip's ports, for a card at 220h.
pub const DATA0: u16 = 0x620;
pub const DATA1: u16 = 0xA20;
pub const DATA2: u16 = 0xA22;
pub const DATA3: u16 = 0xE20;
pub const POINTER: u16 = 0xE22;
/// Where the sample goes: the start of RAM, plus the guard words drivers
/// leave before a sample.
pub const SAMPLE: u32 = 0x20_0010;
pub const SAMPLE_WORDS: u32 = 4096;

/// Word writes to the chip's ports: on the chip itself, or through the
/// machine's bus as a driver makes them.
pub trait Ports {
    fn out(&mut self, port: u16, value: u16);
}

impl Ports for Emu8000 {
    fn out(&mut self, port: u16, value: u16) {
        self.write_word(port, value);
    }
}

impl Ports for Bus {
    fn out(&mut self, port: u16, value: u16) {
        self.io_write_wide(port, value as u32, 2);
    }
}

pub fn select(chip: &mut impl Ports, reg: u16, voice: u16) {
    chip.out(POINTER, reg << 5 | voice);
}

pub fn write16(chip: &mut impl Ports, port: u16, reg: u16, voice: u16, value: u16) {
    select(chip, reg, voice);
    chip.out(port, value);
}

pub fn write32(chip: &mut impl Ports, port: u16, reg: u16, voice: u16, value: u32) {
    select(chip, reg, voice);
    chip.out(port, value as u16);
    chip.out(port + 2, (value >> 16) as u16);
}

/// How a preset sets a voice's filter and its modulation.
#[derive(Clone, Copy)]
pub struct Preset {
    pub name: &'static str,
    /// IFATN's high byte: the initial cutoff (FFh open).
    pub cutoff: u8,
    /// The filter's Q, 0 to 15.
    pub q: u8,
    /// PEFE's low byte: the modulation envelope's depth on the cutoff.
    pub env_to_filter: u8,
    /// FMMOD's low byte: LFO1's depth on the cutoff.
    pub lfo_to_filter: u8,
}

pub const PRESETS: [Preset; 4] = [
    // Most of the ROM's General MIDI presets: the filter open, no Q.
    Preset {
        name: "open",
        cutoff: 0xFF,
        q: 0,
        env_to_filter: 0,
        lfo_to_filter: 0,
    },
    // A fixed low-pass: piano, strings.
    Preset {
        name: "static",
        cutoff: 0x90,
        q: 4,
        env_to_filter: 0,
        lfo_to_filter: 0,
    },
    // A filter envelope sweeping the cutoff: brass, synth bass, plucks.
    Preset {
        name: "filter_env",
        cutoff: 0x60,
        q: 6,
        env_to_filter: 0x50,
        lfo_to_filter: 0,
    },
    // LFO1 wobbling the cutoff: pads and synth leads.
    Preset {
        name: "filter_lfo",
        cutoff: 0x80,
        q: 6,
        env_to_filter: 0,
        lfo_to_filter: 0x30,
    },
];

/// A sawtooth in RAM and every voice set up from `preset`, its engine off.
pub fn set_up(chip: &mut impl Ports, preset: Preset) {
    // The sample, through SMALW and SMLD.
    write32(chip, DATA1, 1, 22, SAMPLE);
    select(chip, 1, 26);
    for i in 0..SAMPLE_WORDS {
        let saw = ((i % 128) as i32 * 512 - 32768) as i16;
        chip.out(DATA1, saw as u16);
    }
    for v in 0..32 {
        write16(chip, DATA1, 5, v, 0x0080);
        // Volume envelope: fast attack, sustain near full.
        write16(chip, DATA1, 4, v, 0x8000);
        write16(chip, DATA2, 4, v, 0x7F7F);
        // Modulation envelope: a 90 ms attack, then a 2 s decay, so the
        // cutoff moves all through a measurement.
        write16(chip, DATA1, 6, v, 0x8000);
        write16(chip, DATA2, 6, v, 0x7F40);
        write16(chip, DATA1, 7, v, 0x2010);
        // LFO1 at about 5 Hz, no delay.
        write16(chip, DATA2, 5, v, 0x8000);
        write16(chip, DATA3, 4, v, 0x0077);
        // Pitches spread over two octaves.
        write16(chip, DATA3, 0, v, 0xD000 + (v * 0x100));
        write16(chip, DATA3, 1, v, (preset.cutoff as u16) << 8 | 0x10);
        write16(chip, DATA3, 2, v, preset.env_to_filter as u16);
        write16(chip, DATA3, 3, v, preset.lfo_to_filter as u16);
        let pan = (v as u32 * 8) << 24;
        write32(chip, DATA0, 6, v, pan | (SAMPLE - 1));
        write32(chip, DATA0, 7, v, SAMPLE + SAMPLE_WORDS - 1);
        write32(chip, DATA1, 0, v, (preset.q as u32) << 28 | (SAMPLE - 1));
    }
}

/// Note-on for all 32 voices: the engine off, then on, which starts both
/// envelopes.
pub fn notes_on(chip: &mut impl Ports) {
    for v in 0..32 {
        write16(chip, DATA1, 5, v, 0x0080);
        write16(chip, DATA1, 0, v, (SAMPLE - 1) as u16);
        write16(chip, DATA1, 5, v, 0x7F7F);
    }
}

/// One video frame of the chip's own output, summed.
pub fn frame(chip: &mut Emu8000) -> f32 {
    let mut sum = 0.0;
    for _ in 0..FRAMES {
        let (l, r) = chip.render();
        sum += l + r;
    }
    sum
}

/// A chip with every voice set up from `preset` and its notes started,
/// four frames on, past the volume attack.
pub fn playing(preset: Preset) -> Emu8000 {
    let mut chip = Emu8000::new(0x220, Arc::from([]), 512, 0);
    set_up(&mut chip, preset);
    notes_on(&mut chip);
    for _ in 0..4 {
        frame(&mut chip);
    }
    chip
}
