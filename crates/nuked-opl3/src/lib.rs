// nuked-opl3
// A Rust implementation of the Nuked-OPL3 chip core with a small device wrapper.
//
// Nuked OPL3 Copyright (C) 2013-2020 Nuke.YKT
// Copyright (C) 2026 Tony Gies (Rust port)
#![warn(missing_docs)]
#![doc = include_str!("./docs.md")]

/*
* Nuked OPL3 is free software: you can redistribute it and/or modify
* it under the terms of the GNU Lesser General Public License as
* published by the Free Software Foundation, either version 2.1
* of the License, or (at your option) any later version.
*
* Nuked OPL3 is distributed in the hope that it will be useful,
* but WITHOUT ANY WARRANTY; without even the implied warranty of
* MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
* GNU Lesser General Public License for more details.
*
* You should have received a copy of the GNU Lesser General Public License
* along with Nuked OPL3. If not, see <https://www.gnu.org/licenses/>.

*  Nuked OPL3 emulator.
*  Thanks:
*      MAME Development Team(Jarek Burczynski, Tatsuyuki Satoh):
*          Feedback and Rhythm part calculation information.
*      forums.submarine.org.uk(carbon14, opl3):
*          Tremolo and phase generator calculation information.
*      OPLx decapsulated(Matthew Gambrell, Olli Niemitalo):
*          OPL2 ROMs.
*      siliconpr0n.org(John McMaster, digshadow):
*          YMF262 and VRC VII decaps and die shots.
*/

mod core;

/// The upstream [Nuked-OPL3](https://github.com/nukeykt/Nuked-OPL3) version
/// this port is derived from.
pub const UPSTREAM_VERSION: &str = "1.8";

// OPL3 register addresses for registers not handled by Nuked-OPL3 directly.
const OPL_TIMER_1_REGISTER: u8 = 0x02;
const OPL_TIMER_2_REGISTER: u8 = 0x03;
const OPL_TIMER_CONTROL_REGISTER: u8 = 0x04;

const OPL_IRQ_FLAG: u8 = 0b1000_0000;
const OPL_TIMER_1_MASK: u8 = 0b0100_0000;
const OPL_TIMER_2_MASK: u8 = 0b0010_0000;
const OPL_TIMER_1_START: u8 = 0b0000_0001;
const OPL_TIMER_2_START: u8 = 0b0000_0010;

const OPL_TICK_RATE: f64 = 80.0; // Perform a timer tick every 80us.
const OPL_TIMER_1_RATE: u32 = 80; // Timer 1 tick rate is every 80us.
const OPL_TIMER_2_RATE: u32 = 320; // Timer 2 tick rate is every 320us.

#[derive(Debug)]
/// The `OplError` enum represents errors that can occur when using the `nuked-opl3` library.
pub enum OplError {
    /// The buffer slice provided was too small to contain the generated samples.
    BufferUndersized,
    /// The buffer slices provided to generate_4ch_stream were not equal in length.
    BufferMismatch,
    /// The specified register number is out of range.
    RegisterOutOfRange,
    /// Failed to lock the mutex for the OPL3 device.
    MutexLockFailed,
}

impl std::fmt::Display for OplError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            OplError::BufferUndersized => write!(f, "Buffer slice provided was too small"),
            OplError::BufferMismatch => write!(f, "Buffer slices must be equal in length"),
            OplError::RegisterOutOfRange => write!(f, "Register number out of range"),
            OplError::MutexLockFailed => write!(f, "Failed to lock mutex"),
        }
    }
}

impl std::error::Error for OplError {}

#[derive(Debug)]
/// The `Opl3RegisterFile` enum represents the two register files available on the OPL3 chip.
/// If in OPL2 mode, only the primary register file is available.
pub enum OplRegisterFile {
    /// Select the OPL2 register file.
    Primary,
    /// Select the extended OPL3 register file.
    Secondary,
}

/// The `Opl3DeviceStats` struct contains statistics about the OPL3 device.
/// It can be retrieved via the `get_stats` function on `Opl3Device`.
#[derive(Copy, Clone, Default)]
pub struct Opl3DeviceStats {
    /// The number of writes to the OPL3 data register since reset.
    pub data_writes: usize,
    /// The number of writes to the OPL3 address register since reset.
    pub addr_writes: usize,
    /// The number of reads from the OPL3 status register since reset.
    pub status_reads: usize,
    /// The number of samples generated since reset. A stereo pair (left and right) is considered
    /// one sample.
    pub samples_generated: usize,
}

/// The `Opl3Device` maintains two internal timers.
#[derive(Default, Debug)]
struct OplTimer {
    enabled: bool,
    masked: bool,
    rate: u32,
    preset: u8,
    counter: u8,
    usec_accumulator: f64,
    elapsed: bool,
}

impl OplTimer {
    fn new(rate: u32) -> Self {
        OplTimer {
            enabled: false,
            masked: false,
            rate,
            preset: 0,
            counter: 0,
            usec_accumulator: 0.0,
            elapsed: false,
        }
    }

    fn mask(&mut self, masked: bool) {
        self.masked = masked;
    }

    fn is_elapsed(&self) -> bool {
        if self.masked {
            false
        } else {
            self.elapsed
        }
    }

    fn enable(&mut self, state: bool) {
        self.enabled = state;
    }

    #[allow(dead_code)]
    fn reset(&mut self) {
        self.counter = self.preset;
        self.elapsed = false;
    }

    fn reset_elapsed(&mut self) {
        self.elapsed = false;
    }

    fn tick(&mut self, usec: f64) {
        self.usec_accumulator += usec;
        while self.usec_accumulator >= self.rate as f64 {
            self.usec_accumulator -= self.rate as f64;
            self.count();
        }
    }

    #[inline]
    fn count(&mut self) {
        if self.enabled {
            if self.counter == 255 {
                self.elapsed = true;
                self.counter = self.preset;
            } else {
                self.counter += 1;
            }
        }
    }
}

/// The `Opl3Device` struct provides convenience functions for fully implementing an OPL3 device on
/// top of Nuked-OPL3.
/// By keeping a copy of all registers written, we can implement a read_register function.
pub struct Opl3Device {
    addr_reg: [u8; 2],
    sample_rate: u32,
    registers: [[u8; 256]; 2],
    timers: [OplTimer; 2],
    stats: Opl3DeviceStats,
    inner_chip: Opl3Chip,
    samples_fpart: f64,
    usec_accumulator: f64,
}

impl Opl3Device {
    /// Create a new OPL3 device instance.
    /// `Opl3Device` is a convenience wrapper around the Nuked-OPL3's direct wrapper, `Opl3Chip`.
    /// It provides the rest of an OPL3 implementation on top of the chip, including register
    /// tracking and a read_register function.
    pub fn new(sample_rate: u32) -> Self {
        Opl3Device {
            addr_reg: [0, 0],
            sample_rate,
            registers: [[0; 256], [0; 256]],
            timers: [
                OplTimer::new(OPL_TIMER_1_RATE),
                OplTimer::new(OPL_TIMER_2_RATE),
            ],
            stats: Opl3DeviceStats::default(),
            inner_chip: Opl3Chip::new(sample_rate),
            samples_fpart: 0.0,
            usec_accumulator: 0.0,
        }
    }

    /// Retrieve the statistics for the OPL3 device in the form of an `Opl3DeviceStats` struct.
    ///
    /// # Returns
    /// An `Opl3DeviceStats` struct containing the statistics for the OPL3 device.
    pub fn stats(&self) -> Opl3DeviceStats {
        self.stats
    }

    /// Update the `Opl3Device` instance. This function should be called periodically to update the
    /// state of the OPL3 timers.
    /// # Arguments
    ///
    /// * `usec` - The number of microseconds that have passed since the last call to `run`.
    ///
    /// # Returns
    /// The number of samples that correspond to the specified microseconds that elapsed.
    /// The Opl3Device maintains a fractional accumulator, so you can use this returned value to
    /// determine how many samples to generate.
    pub fn run(&mut self, usec: f64) -> usize {
        self.usec_accumulator += usec;
        while self.usec_accumulator >= OPL_TICK_RATE {
            self.usec_accumulator -= OPL_TICK_RATE;
            self.timers[0].tick(OPL_TICK_RATE);
            self.timers[1].tick(OPL_TICK_RATE);
        }

        let samples_f = (usec / 1_000_000.0 * self.sample_rate as f64) + self.samples_fpart;

        let samples = samples_f as usize;
        self.samples_fpart = samples_f - samples_f.floor();

        samples
    }

    /// Read a byte from the OPL3 device's Status register.
    /// The Nuked-OPL3 library does not natively provide emulation of the OPL3 status register.
    /// The status register contains bits that indicate the status of the OPL3's timers. To properly
    /// emulate this timer state, it is necessary to call run() on the OPL3 device periodically.
    pub fn read_status(&mut self) -> u8 {
        self.stats.status_reads = self.stats.status_reads.saturating_add(1);

        let mut status_reg = 0;

        status_reg |= if self.timers[0].is_elapsed() {
            OPL_TIMER_1_MASK
        } else {
            0
        };

        status_reg |= if self.timers[1].is_elapsed() {
            OPL_TIMER_2_MASK
        } else {
            0
        };

        status_reg |= if self.timers[0].is_elapsed() || self.timers[1].is_elapsed() {
            OPL_IRQ_FLAG
        } else {
            0
        };

        status_reg
    }

    /// Write a byte to the OPL3 device's Address register.
    /// This function, along with write_data, is likely the primary interface for an emulator
    /// implementing an OPL device.
    ///
    /// # Arguments
    ///
    /// * `addr` - The register address to write to the OPL3 device, in the range 0..=255.
    /// * `file` - The register file to write to. OPL3 devices have two register files, the Primary
    ///   and Secondary files. OPL2 devices only have the Primary register file.
    pub fn write_address(&mut self, addr: u8, file: OplRegisterFile) -> Result<(), OplError> {
        match file {
            OplRegisterFile::Primary => self.addr_reg[0] = addr,
            OplRegisterFile::Secondary => self.addr_reg[1] = addr,
        }
        Ok(())
    }

    /// Write a byte to the OPL3 device's Data register.
    /// This function, along with write_address, is likely the primary interface function for an
    /// emulator implementing an OPL device.
    ///
    /// The actual internal register to be written should be set by writing to the OPL3 address
    /// register via `write_address` before calling `write_data`.
    ///
    /// # Arguments
    ///
    /// * `data`     - The byte of data to write to the OPL3 device.
    /// * `buffered` - Whether to write the data in buffered mode. In buffered mode, Nuked-OPL3
    ///   will store the write in a buffer and execute it after any necessary delay.
    ///   This is useful for controlling the library manually, but if you are
    ///   implementing an emulator the software controlling the OPL3 module will
    ///   likely write registers with appropriate timings.
    /// * `file` - The register file to write to. OPL3 devices have two register files, the Primary
    ///   and Secondary files. OPL2 devices only have the Primary register file.
    pub fn write_data(
        &mut self,
        data: u8,
        file: OplRegisterFile,
        buffered: bool,
    ) -> Result<(), OplError> {
        let addr = match file {
            OplRegisterFile::Primary => self.addr_reg[0],
            OplRegisterFile::Secondary => self.addr_reg[1],
        };
        self.write_register(addr, data, file, buffered);
        Ok(())
    }

    /// Return the value of the given chip register from internal state.
    /// The OPL3 registers are not natively readable. `Opl3Device` keeps a copy of all registers
    /// written so that they can be queried. This internal state will become desynchronized if
    /// registers are written directly to the OPL3 chip.
    ///
    /// # Arguments
    ///
    /// * `reg`  - The internal register index to read.
    /// * `file` - The register file to write to. OPL3 devices have two register files, the Primary
    ///   and Secondary files. OPL2 devices only have the Primary register file
    ///
    /// # Returns
    ///
    /// The u8 value of the requested register.
    pub fn read_register(&self, reg: u8, file: OplRegisterFile) -> u8 {
        match file {
            OplRegisterFile::Primary => self.registers[0][reg as usize],
            OplRegisterFile::Secondary => self.registers[1][reg as usize],
        }
    }

    /// Write to the specified register directly. This will update the internal state of the
    /// Opl3Device so that the register value can later be read.
    ///
    /// # Arguments
    ///
    /// * `reg` - The internal register index to write.
    /// * `value` - The value to write to the register.
    /// * `buffered` - Whether to write the data in buffered mode. In buffered mode, Nuked-OPL3
    ///   will store the write in a buffer and execute it after any necessary delay.
    ///   This is useful for controlling the library manually, but if you are
    ///   implementing an emulator the software controlling the OPL3 module will
    ///   likely write registers with appropriate timings.
    /// * `file` - The register file to write to. OPL3 devices have two register files, the Primary
    ///   and Secondary files. OPL2 devices only have the Primary register file
    pub fn write_register(&mut self, reg: u8, value: u8, file: OplRegisterFile, buffered: bool) {
        let reg16 = match file {
            OplRegisterFile::Primary => {
                self.registers[0][reg as usize] = value;
                reg as u16
            }
            OplRegisterFile::Secondary => {
                self.registers[1][reg as usize] = value;
                reg as u16 | 0x100
            }
        };

        // We need to intercept certain register addresses that Nuked-OPL3 doesn't emulate, namely
        // the timer registers.
        if let OplRegisterFile::Primary = file {
            match reg {
                OPL_TIMER_1_REGISTER => {
                    self.timers[0].counter = value;
                    self.timers[0].preset = value;
                }
                OPL_TIMER_2_REGISTER => {
                    self.timers[1].counter = value;
                    self.timers[1].preset = value;
                }
                OPL_TIMER_CONTROL_REGISTER => {
                    if (value & OPL_IRQ_FLAG) != 0 {
                        // Reset the timer and IRQ flags in the status register.
                        // All other bits are ignored when this bit is set.
                        self.timers[0].reset_elapsed();
                        self.timers[1].reset_elapsed();
                    } else {
                        // Mask & enable the timers based on the timer start bits.
                        self.timers[0].mask((value & OPL_TIMER_1_MASK) != 0);
                        self.timers[1].mask((value & OPL_TIMER_2_MASK) != 0);
                        self.timers[0].enable((value & OPL_TIMER_1_START) != 0);
                        self.timers[1].enable((value & OPL_TIMER_2_START) != 0);
                    }
                }
                _ => {}
            }
        }

        self.stats.data_writes = self.stats.data_writes.saturating_add(1);
        if buffered {
            self.inner_chip.write_register_buffered(reg16, value);
        } else {
            self.inner_chip.write_register(reg16, value);
        }
    }

    /// Reset the Opl3Device.
    /// Reset the state of the OPL3 device, including the internal registers and the internal
    /// Nuked-OPL3 instance.
    ///
    /// # Arguments
    ///
    /// * `sample_rate` - An option that either contains the new sample rate to reinitialize with
    ///   or None to keep the current sample rate.
    ///
    /// # Returns
    ///
    /// A Result containing either `()` on success or an `OplError` on failure.
    pub fn reset(&mut self, sample_rate: Option<u32>) -> Result<(), OplError> {
        let new_sample_rate = sample_rate.unwrap_or(self.sample_rate);
        self.inner_chip.reset(new_sample_rate);
        self.registers = [[0; 256]; 2];
        self.stats = Opl3DeviceStats::default();
        Ok(())
    }

    /// Generate a 2 channel audio sample in interleaved i16 format.
    ///
    /// # Arguments
    ///
    /// * `sample` - A mutable reference to a two-element slice that will receive the audio sample.
    ///   The first element will contain the left channel sample, and the second element
    ///   will contain the right channel sample.
    ///
    /// # Returns
    ///
    /// A Result containing either `()` on success or an `OplError` on failure.
    pub fn generate(&mut self, sample: &mut [i16]) -> Result<(), OplError> {
        self.inner_chip.generate(sample)?;
        self.stats.samples_generated = self.stats.samples_generated.saturating_add(1);
        Ok(())
    }

    /// Generate a stream of 2 channel, interleaved audio samples in i16 format.
    ///
    /// # Arguments
    ///
    /// * `buffer` - A mutable reference to a buffer slice that will be filled with stereo, i
    ///   interleaved audio samples.
    ///
    /// # Returns
    ///
    /// A Result containing either `()` on success or an `OplError` on failure.
    pub fn generate_samples(&mut self, buffer: &mut [i16]) -> Result<(), OplError> {
        self.inner_chip.generate_stream(buffer)?;
        self.stats.samples_generated = self
            .stats
            .samples_generated
            .saturating_add(buffer.len() / 2);
        Ok(())
    }
}

/// rust-dos: what a channel plays, as `Opl3Chip::channel_views` sees it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ChannelView {
    /// One of its operators is keyed on.
    pub key_on: bool,
    /// Its frequency number and block (octave): the note.
    pub f_num: u16,
    /// See `f_num`.
    pub block: u8,
    /// Its loudest operator's envelope: 0 silent, 255 full.
    pub level: u8,
    /// Half of a 4-operator voice (OPL3).
    pub four_op: bool,
    /// A rhythm-mode drum channel (6 to 8).
    pub drum: bool,
    /// It goes to an output.
    pub heard: bool,
}

/// The `Opl3Chip` struct provides a safe interface for interacting with the Nuked-OPL3-compatible core.
pub struct Opl3Chip {
    chip: core::Chip,
}

impl Opl3Chip {
    /// Creates a new OPL3 chip instance. The chip is initialized with the given sample rate.
    ///
    /// # Arguments
    ///
    /// * `sample_rate` - The sample rate to initialize the OPL3 chip with.
    ///
    /// # Returns
    ///
    /// The new Opl3Chip instance.
    ///
    /// # Example
    ///
    /// ```
    /// use nuked_opl3::Opl3Chip;
    ///
    /// let mut chip = Opl3Chip::new(44100);
    /// ```
    pub fn new(sample_rate: u32) -> Self {
        Opl3Chip {
            chip: core::Chip::new(sample_rate),
        }
    }

    /// Reinitialize the OPL3 chip instance.
    ///
    /// # Arguments
    ///
    /// * `sample_rate` - The sample rate to initialize the OPL3 chip with.
    ///   I have not tested the effects of reinitializing the chip with a different
    ///   sample rate than the one initially used.
    ///
    /// # Example
    ///
    /// ```
    /// use nuked_opl3::Opl3Chip;
    ///
    /// let mut chip = Opl3Chip::new(44100);
    /// chip.reset(44100);
    /// ```
    pub fn reset(&mut self, sample_rate: u32) {
        self.chip.reset(sample_rate);
    }

    /// Generate an audio sample.
    ///
    /// Internally, this calls the 4-channel generator and returns samples for the first 2 channels.
    ///
    /// # Arguments
    ///
    /// * `sample` - A mutable slice of 2 elements that will receive the sample.
    ///
    /// # Returns
    ///
    /// A Result containing either `()` on success or an `OplError` on failure.
    ///
    /// # Example
    ///
    /// ```
    /// use nuked_opl3::Opl3Chip;
    ///
    /// let mut chip = Opl3Chip::new(44100);
    /// let mut buffer = [0i16; 2];
    /// _ = chip.generate(&mut buffer);
    /// ```
    pub fn generate(&mut self, sample: &mut [i16]) -> Result<(), OplError> {
        if sample.len() < 2 {
            return Err(OplError::BufferUndersized);
        }
        self.chip.generate(sample);
        Ok(())
    }

    /// Generate a resampled audio sample.
    ///
    /// # Arguments
    ///
    /// * `sample` - A mutable slice of 2 elements that will receive the sample.
    ///
    /// # Returns
    ///
    /// A Result containing either `()` on success or an `OplError` on failure.
    ///
    /// # Example
    ///
    /// ```
    /// use nuked_opl3::Opl3Chip;
    ///
    /// let mut chip = Opl3Chip::new(44100);
    /// let mut buffer = [0i16; 2];
    /// _ = chip.generate_resampled(&mut buffer);
    /// ```
    pub fn generate_resampled(&mut self, sample: &mut [i16]) -> Result<(), OplError> {
        if sample.len() < 2 {
            return Err(OplError::BufferUndersized);
        }
        self.chip.generate_resampled(sample);
        Ok(())
    }

    /// Writes a value to an OPL register.
    ///
    /// # Arguments
    ///
    /// * `reg` - The register to write to.
    /// * `value` - The value to write to the register.
    ///
    /// # Example
    ///
    /// ```
    /// use nuked_opl3::Opl3Chip;
    ///
    /// let mut chip = Opl3Chip::new(44100);
    /// chip.write_register(0x20, 0x01);
    /// ```
    pub fn write_register(&mut self, reg: u16, value: u8) {
        self.chip.write_reg(reg, value);
    }

    /// Write a value to an OPL register, in buffered mode.
    ///
    /// The OPL3 normally requires a delay between register writes. This function
    /// will queue the write operation and execute it after any necessary delay.
    ///
    /// # Arguments
    ///
    /// * `reg` - The register to write to.
    /// * `value` - The value to write to the register.
    ///
    /// # Example
    ///
    /// ```
    /// use nuked_opl3::Opl3Chip;
    ///
    /// let mut chip = Opl3Chip::new(44100);
    /// chip.write_register_buffered(0x20, 0x01);
    /// ```
    pub fn write_register_buffered(&mut self, reg: u16, value: u8) {
        self.chip.write_reg_buffered(reg, value);
    }

    /// Generates a stream of resampled audio samples.
    ///
    /// The number of samples generated is determined by the size of the buffer provided.
    ///
    /// # Arguments
    ///
    /// * `buffer` - A mutable reference to a slice of i16 that will be filled with resampled audio
    ///   samples.
    ///
    /// # Returns
    ///
    /// A Result containing either `()` on success or an `OplError` on failure.
    ///
    /// # Example
    ///
    /// ```
    /// use nuked_opl3::Opl3Chip;
    ///
    /// let mut chip = Opl3Chip::new(44100);
    /// let mut buffer = [0i16; 1024 * 2];
    /// _ = chip.generate_stream(&mut buffer);
    /// ```
    pub fn generate_stream(&mut self, buffer: &mut [i16]) -> Result<(), OplError> {
        if buffer.len() < 2 {
            return Err(OplError::BufferUndersized);
        }
        self.chip.generate_stream(buffer, buffer.len() / 2);
        Ok(())
    }

    /// Return the number of slots that are not fully released and silent.
    ///
    /// This is intended for lightweight playback diagnostics and status UIs.
    /// It does not affect synthesis state.
    pub fn active_voice_count(&self) -> usize {
        self.chip.active_voice_count()
    }

    /// rust-dos: whether the chip's output can't change until a register
    /// is written: every slot that sounds, and every one that modulates
    /// it, holds its phase, its envelope and its feedback.
    pub fn is_frozen(&self) -> bool {
        self.chip.is_frozen()
    }

    /// rust-dos: the next resampled frame of a chip `is_frozen` found
    /// frozen, which is the last one, without working out its slots: only
    /// its clocks move, as `generate_resampled` would move them.
    pub fn advance_frozen(&mut self) {
        self.chip.advance_frozen();
    }

    /// rust-dos: leave the channels whose bits are set (bit 0 channel 0,
    /// up to bit 17) out of the mix; the chip goes on as before.
    pub fn set_mute(&mut self, mask: u32) {
        self.chip.set_mute(mask);
    }

    /// rust-dos: what each of the 18 channels plays.
    pub fn channel_views(&self) -> [ChannelView; 18] {
        std::array::from_fn(|ch| self.chip.channel_view(ch))
    }

    /// Generate a 4 channel audio sample.
    ///
    /// # Arguments
    ///
    /// * `sample` - A mutable, 4-element slice of i16 that will receive the sample.
    ///
    /// # Returns
    ///
    /// A Result containing either `()` on success or an `OplError` on failure.
    ///
    /// # Example
    ///
    /// ```
    /// use nuked_opl3::Opl3Chip;
    ///
    /// let mut chip = Opl3Chip::new(44100);
    /// let mut buffer = [0i16; 4];
    /// _ = chip.generate_4ch(&mut buffer);
    /// ```
    pub fn generate_4ch(&mut self, sample: &mut [i16]) -> Result<(), OplError> {
        if sample.len() < 4 {
            return Err(OplError::BufferUndersized);
        }
        self.chip.generate_4ch(sample);
        Ok(())
    }

    /// Generate a 4-channel resampled audio sample.
    ///
    /// # Arguments
    ///
    /// * `sample` - A mutable, 4-element slice of i16 that will receive the sample.
    ///
    /// # Returns
    ///
    /// A Result containing either `()` on success or an `OplError` on failure.
    ///
    /// # Example
    ///
    /// ```
    /// use nuked_opl3::Opl3Chip;
    ///
    /// let mut chip = Opl3Chip::new(44100);
    /// let mut buffer = [0i16; 4];
    /// _ = chip.generate_4ch_resampled(&mut buffer);
    /// ```
    pub fn generate_4ch_resampled(&mut self, sample: &mut [i16]) -> Result<(), OplError> {
        if sample.len() < 4 {
            return Err(OplError::BufferUndersized);
        }
        self.chip.generate_4ch_resampled(sample);
        Ok(())
    }

    /// Generates a stream of 4-channel audio samples, resampled to the configured sample rate.
    /// The OPL3 was capable of 4-channel output, although this feature was not widely used. Most
    /// cards simply didn't provide 4-channel outputs, although there now exist modern reproduction
    /// cards that do.
    ///
    /// The number of samples is determined by the size of the input buffers.
    ///
    /// # Arguments
    ///
    /// * `buffer1` - A mutable reference to a slice that will be filled with the first stereo
    ///   audio samples, interleaved between left and right channels.
    /// * `buffer2` - A mutable reference to a slice that will be filled with audio samples for the
    ///   channels 2 and 3.
    ///   The length of buffer1 should equal the length of buffer2.
    ///
    /// # Returns
    ///
    /// A Result containing either `()` on success or an `OplError` on failure.
    ///
    /// # Example
    ///
    /// ```
    /// use nuked_opl3::Opl3Chip;
    ///
    /// let mut chip = Opl3Chip::new(44100);
    /// let mut buffer1 = [0i16; 1024 * 2];
    /// let mut buffer2 = [0i16; 1024 * 2];
    /// _ = chip.generate_4ch_stream(&mut buffer1, &mut buffer2);
    /// ```
    pub fn generate_4ch_stream(
        &mut self,
        buffer1: &mut [i16],
        buffer2: &mut [i16],
    ) -> Result<(), OplError> {
        if buffer1.len() != buffer2.len() {
            return Err(OplError::BufferMismatch);
        }
        if buffer1.len() < 4 || buffer2.len() < 4 {
            return Err(OplError::BufferUndersized);
        }
        self.chip
            .generate_4ch_stream(buffer1, buffer2, buffer1.len() / 2);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timer_reloads_from_preset() {
        let mut device = Opl3Device::new(44_100);

        device.write_register(OPL_TIMER_1_REGISTER, 254, OplRegisterFile::Primary, false);
        device.write_register(
            OPL_TIMER_CONTROL_REGISTER,
            OPL_TIMER_1_START,
            OplRegisterFile::Primary,
            false,
        );

        device.run(OPL_TIMER_1_RATE as f64);
        assert_eq!(device.read_status(), 0);

        device.run(OPL_TIMER_1_RATE as f64);
        assert_eq!(device.read_status(), OPL_IRQ_FLAG | OPL_TIMER_1_MASK);
        assert_eq!(device.timers[0].counter, 254);
    }

    #[test]
    fn operator_registers_without_an_operator_are_ignored() {
        // Offsets 0x06, 0x07, 0x0e, 0x0f and 0x16 to 0x1f of each operator
        // register block have no operator slot. Civilization's AdLib
        // driver writes some of them; such a write reaches no slot. On the
        // second register file, main's debug builds panicked with an
        // overflow in decoded_slot.
        let file = |secondary: bool| {
            if secondary {
                OplRegisterFile::Secondary
            } else {
                OplRegisterFile::Primary
            }
        };
        let chip_state = |device: &Opl3Device| format!("{:?}", device.inner_chip.chip);
        let mut device = Opl3Device::new(44_100);
        let before = chip_state(&device);
        for secondary in [false, true] {
            for base in [0x20u8, 0x40, 0x60, 0x80, 0xe0] {
                for offset in [0x06u8, 0x07, 0x0e, 0x0f].into_iter().chain(0x16..=0x1f) {
                    device.write_register(base + offset, 0xff, file(secondary), false);
                }
            }
        }
        assert_eq!(chip_state(&device), before);

        // The comparison sees a write that reaches a slot, in either file.
        for secondary in [false, true] {
            let before = chip_state(&device);
            device.write_register(0x20, 0xff, file(secondary), false);
            assert_ne!(chip_state(&device), before);
        }
    }

    #[test]
    fn stats_track_generated_samples() {
        let mut device = Opl3Device::new(44_100);

        assert_eq!(device.stats().samples_generated, 0);

        let mut sample = [0i16; 2];
        device.generate(&mut sample).unwrap();
        assert_eq!(device.stats().samples_generated, 1);

        let mut buffer = [0i16; 8];
        device.generate_samples(&mut buffer).unwrap();
        assert_eq!(device.stats().samples_generated, 5);

        let mut undersized = [0i16; 1];
        assert!(matches!(
            device.generate(&mut undersized),
            Err(OplError::BufferUndersized)
        ));
        assert_eq!(device.stats().samples_generated, 5);

        device.reset(None).unwrap();
        assert_eq!(device.stats().samples_generated, 0);
    }
}

/// rust-dos: the work left out for each sample changes no output. (The
/// stereo extension has another mix, so other samples.)
#[cfg(all(test, not(feature = "stereo-ext")))]
mod output_tests {
    use super::*;

    /// A generator of the scripts' numbers (xorshift64).
    struct Random(u64);

    impl Random {
        fn below(&mut self, n: u32) -> u32 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            (self.0 >> 20) as u32 % n
        }
    }

    /// What a script writes besides notes on any channel.
    #[derive(Clone, Copy, Debug, PartialEq)]
    enum Script {
        Opl2,
        Rhythm,
        /// The drums of channels 7 and 8 without a frequency: the noise
        /// still moves the snare drum, heard in an OPL3 waveform.
        StillDrums,
        Opl3,
        FourOperators,
        /// Notes stopped by a frequency of 0, without a release.
        Stopped,
        /// The same through the buffer that spaces writes out.
        Buffered,
    }

    /// Plays 200 rounds of random writes, with 1 to 2000 frames after
    /// each, and gives a hash (FNV-1a) of every frame's four channels, and
    /// of the voices active and whether the chip is frozen after each round.
    fn play(script: Script) -> u64 {
        let mut random = Random(0x9E37_79B9_7F4A_7C15 ^ script as u64);
        let mut chip = Opl3Chip::new(44_100);
        let mut hash = 0xCBF2_9CE4_8422_2325u64;
        let mut add = |value: u16| {
            for byte in value.to_le_bytes() {
                hash = (hash ^ byte as u64).wrapping_mul(0x100_0000_01B3);
            }
        };
        let opl3 = matches!(
            script,
            Script::Opl3 | Script::FourOperators | Script::StillDrums
        );
        if opl3 {
            chip.write_register(0x105, 1);
        }
        if script == Script::StillDrums {
            chip.write_register(0xF4, 4);
        }
        if script == Script::FourOperators {
            chip.write_register(0x104, 0x3F);
        }
        for _ in 0..200 {
            for _ in 0..random.below(16) {
                let channel = random.below(if script == Script::StillDrums { 7 } else { 9 }) as u16;
                let slot = [0, 1, 2, 8, 9, 10, 16, 17, 18][channel as usize];
                let slot = slot + 3 * random.below(2) as u16;
                let value = random.below(256) as u8;
                let stopped = match script {
                    Script::Stopped | Script::Buffered => true,
                    Script::Rhythm => random.below(2) == 0,
                    _ => false,
                };
                let (reg, value) = match random.below(12) {
                    0 => (0x20 + slot, value),
                    1 => (0x40 + slot, value & 0x1F),
                    2 => (0x60 + slot, value | 0x80),
                    3 => (0x80 + slot, if stopped { value & 0xF0 } else { value }),
                    4 => (0xE0 + slot, value & 7),
                    5 => (0xA0 + channel, if stopped { 0 } else { value }),
                    6..=8 => (0xB0 + channel, if stopped { value & 0x20 } else { value }),
                    // Heard on the left, on the right or on both.
                    9 if value & 0x30 == 0 => (0xC0 + channel, value | 0x30),
                    9 => (0xC0 + channel, value),
                    10 if matches!(script, Script::Rhythm | Script::StillDrums) => {
                        (0xBD, value | 0x20)
                    }
                    10 => (0xBD, value & 0xC0),
                    _ => (0xB0 + channel, value & 0x1F),
                };
                let bank = if opl3 && reg != 0xBD {
                    random.below(2) as u16
                } else {
                    0
                };
                if script == Script::Buffered {
                    chip.write_register_buffered(bank << 8 | reg, value);
                } else {
                    chip.write_register(bank << 8 | reg, value);
                }
            }
            if random.below(20) == 0 {
                chip.set_mute(random.below(1 << 18) & random.below(1 << 18));
            }
            let frames = [1, 3, 100, 2000][random.below(4) as usize];
            for _ in 0..1 + random.below(frames) {
                let mut frame = [0; 4];
                chip.generate_4ch_resampled(&mut frame).unwrap();
                frame.into_iter().for_each(|sample| add(sample as u16));
            }
            add(chip.active_voice_count() as u16);
            add(chip.is_frozen() as u16);
        }
        hash
    }

    /// The hashes are those of nuked-opl3 0.1.0's synthesis, which works
    /// out every operator and channel for every sample.
    #[test]
    fn scripts_give_the_output_of_the_full_synthesis() {
        let expected = [
            (Script::Opl2, 0x0E07_0592_6A2B_4581),
            (Script::Rhythm, 0xE0BB_BF4D_2309_0BE6),
            (Script::StillDrums, 0x0D87_8543_7583_4D52),
            (Script::Opl3, 0x002D_B239_2129_B70A),
            (Script::FourOperators, 0x5ADC_BF0D_95D4_6012),
            (Script::Stopped, 0xE082_BD8A_BB86_A116),
            (Script::Buffered, 0xA15A_DCEA_70AE_EEB3),
        ];
        let played = expected.map(|(script, _)| (script, play(script)));
        assert_eq!(played, expected);
    }

    /// An operator with feedback, stopped where its sine turns negative and
    /// released to silence, gives 0, 0 and -1 in turn: its feedback moves
    /// the phase over that point and back. It never becomes still.
    #[test]
    fn feedback_that_goes_round_keeps_an_operator_running() {
        let mut chip = Opl3Chip::new(49_716);
        let left = |chip: &mut Opl3Chip| {
            let mut frame = [0; 2];
            chip.generate(&mut frame).unwrap();
            frame[0]
        };
        // Channel 0's first operator moves half a wave in the one sample
        // played, attacks at once and has the fastest release. Both
        // operators are heard; the second one never attacks.
        for (reg, value) in [(0x20, 0x08), (0x60, 0xF0), (0x80, 0x0F), (0xC0, 0x0F)] {
            chip.write_register(reg, value);
        }
        chip.write_register(0xB0, 0x3E);
        left(&mut chip);
        chip.write_register(0xB0, 0x00);
        for _ in 0..300 {
            left(&mut chip);
        }
        assert_eq!(chip.active_voice_count(), 0);
        let heard: Vec<i16> = (0..30).map(|_| left(&mut chip)).collect();
        assert!(
            heard
                .chunks(3)
                .all(|frames| frames.iter().sum::<i16>() == -1),
            "{heard:?}"
        );
        assert_eq!(chip.chip.still() & 0b1001, 0b1000);
    }

    /// A program that knows only the OPL2 leaves the second bank's
    /// operators as the reset has them: they are left out until one of
    /// their registers is written.
    #[test]
    fn unused_operators_are_left_out() {
        const SECOND_BANK: u64 = 0x3FFFF << 18;
        let mut chip = Opl3Chip::new(44_100);
        let mut frame = [0; 2];
        let mut render = |chip: &mut Opl3Chip, frames| {
            (0..frames).for_each(|_| chip.generate_resampled(&mut frame).unwrap());
            frame
        };
        for (reg, value) in [(0x20, 0x21), (0x23, 0x21), (0x60, 0xF0), (0x63, 0xF0)] {
            chip.write_register(reg, value);
        }
        chip.write_register(0xA0, 0x44);
        chip.write_register(0xB0, 0x32);
        render(&mut chip, 10);
        assert_eq!(chip.chip.still() & SECOND_BANK, SECOND_BANK);
        assert_eq!(chip.chip.still() & 0b1001, 0, "the note's operators run");
        chip.write_register(0x105, 1);
        chip.write_register(0x1A0, 0x44);
        chip.write_register(0x1B0, 0x32);
        render(&mut chip, 10);
        assert_eq!(
            chip.chip.still() & SECOND_BANK,
            SECOND_BANK & !(0b1001 << 18)
        );
    }
}
