//! Installing, configuring and resetting the sound cards.

use super::*;

impl Bus {
    /// Install (or with None remove) the CMS chips: a Game Blaster, or
    /// those in an SB 2.0's sockets.
    pub fn configure_cms(&mut self, config: Option<crate::gameblaster::CmsConfig>) {
        self.audio_catch_up();
        self.cms = config.map(|c| Box::new(crate::gameblaster::GameBlaster::new(c)));
    }

    /// Install (or with None remove) the Gravis Ultrasound.
    pub fn configure_gus(&mut self, config: Option<crate::gus::GusConfig>) {
        let now = self.clock.now_ticks();
        self.gus = config.filter(|c| c.enabled).map(|c| crate::gus::Gus::new(c, now));
        self.sync_gus_irq();
        self.clock.schedule(self.next_event());
    }

    /// Replace the sound hardware: the Sound Blaster (None removes it) and
    /// the FM chip (`true` is an OPL3, `false` an OPL2).
    pub fn configure_sound(
        &mut self,
        sb: Option<crate::sb::SbConfig>,
        chip: impl Into<crate::opl::Chip>,
    ) {
        // The sound up to now is the old card's: mix it before the card
        // goes, so the new one's frames start where the mixer is.
        self.audio_catch_up();
        let now = self.clock.now_ticks();
        self.sb = sb.map(|config| crate::sb::SoundBlaster::new(config, now));
        self.isapnp = sb.filter(|sb| sb.model == crate::sb::SbModel::Sb16Vibra).map(|sb| crate::isapnp::IsaPnp::vibra16c(&sb));
        self.opl = crate::opl::Opl::with_chip(chip.into());
        self.configure_awe();
        self.sync_sb_irq();
        self.clock.schedule(self.next_event());
    }

    /// Power-on state of the sound hardware, when a program ends. The
    /// Ultrasound keeps its DRAM, and when a resident program has hooked
    /// its interrupt (a MIDI driver like ULTRAMID), its settings too: only
    /// its voices stop. A ViBRA16C keeps its Plug and Play configuration,
    /// as the card does until RESET DRV, so a DOS configuration tool's
    /// resources outlast it: a reboot (`power_on_sound`) gives the BIOS's.
    pub fn reset_sound(&mut self) {
        let config = self.sb.as_ref().map(|sb| sb.config);
        let chip = self.opl.chip();
        let pnp = self.isapnp.take();
        self.configure_sound(config, chip);
        if self.isapnp.is_some() && pnp.is_some() {
            self.isapnp = pnp;
            self.route_isapnp_audio();
        }
        self.dma = crate::dma::Dma::new();
        self.mpu.reset();
        self.tandy_sound = crate::sn76489::Sn76489::new(self.tandy_sound.variant());
        let cms = self.cms.as_ref().map(|cms| cms.config());
        self.configure_cms(cms);
        self.cdaudio.reset();
        self.sb_frame = (0, 0);
        let hooked = self.gus.as_ref().and_then(|gus| gus.irq()).is_some_and(|irq| {
            let vector = if irq < 8 { 0x08 + irq as usize } else { 0x70 + irq as usize - 8 };
            let entry = (self.read_16(vector * 4 + 2) as u32) << 16 | self.read_16(vector * 4) as u32;
            entry != crate::bios::default_ivt()[vector]
        });
        if let Some(gus) = &mut self.gus {
            if hooked { gus.silence() } else { gus.power_on() }
        }
        // The AWE32 keeps its sample RAM and settings, which drivers
        // loaded; its voices stop.
        if let Some(awe) = &mut self.awe {
            awe.silence();
        }
        self.reset_adlib_gold();
        if self.reelmagic.is_some() {
            self.configure_reelmagic(false);
            self.configure_reelmagic(true);
        }
        self.sync_gus_irq();
        self.clock.schedule(self.next_event());
    }

    /// Turn the PC speaker off: port 61h as the BIOS's POST leaves it, the
    /// speaker data bit clear, channel 2's gate as `pit2_gate_at_start`
    /// has it and the check enables as they were. For a program the
    /// emulator ended itself (its close, a divide overflow): nothing of it
    /// is left to switch off a note it was playing. A program that ends
    /// through DOS keeps the speaker as it left it, as on a real PC.
    pub fn silence_speaker(&mut self) {
        self.set_pit2_gate_at_start(self.pit2_gate_at_start);
    }

    /// Power-on state of the sound hardware, at a reboot: as at a
    /// program's end, with a ViBRA16C back at the resources the BIOS gives
    /// it.
    pub fn power_on_sound(&mut self) {
        self.isapnp = None;
        self.reset_sound();
    }

    /// The AWE32's ROM and RAM size (KB), for the card from now on. A card
    /// there is takes the ROM at once; a new RAM size makes a new card.
    pub fn set_awe_setup(&mut self, rom: std::sync::Arc<[i16]>, ram_kb: u32) {
        if let Some(awe) = &mut self.awe {
            awe.set_rom(rom.clone());
            if awe.ram_kb() != ram_kb.min(crate::awe32::MAX_RAM_KB) {
                self.awe = None;
            }
        }
        self.awe_rom = rom;
        self.awe_ram_kb = ram_kb;
        self.configure_awe();
    }

    /// Whether the AWE32 has its ROM.
    pub fn awe_has_rom(&self) -> bool {
        !self.awe_rom.is_empty()
    }

    /// The EMU8000 the Sound Blaster has: kept while the card stays an
    /// AWE32 at the same base, made when it becomes one.
    fn configure_awe(&mut self) {
        let base = self.sb.as_ref().filter(|sb| sb.config.model == crate::sb::SbModel::Awe32).map(|sb| sb.config.base);
        match base {
            None => self.awe = None,
            Some(base) if self.awe.as_ref().is_some_and(|awe| awe.base == base.wrapping_add(0x400)) => {}
            Some(base) => {
                let now = self.awe_frames();
                self.awe = Some(Box::new(crate::awe32::Emu8000::new(base, self.awe_rom.clone(), self.awe_ram_kb, now)));
            }
        }
    }

    /// Initialise the EMU8000 as `AWEUTIL /S` does.
    pub fn awe_init(&mut self) {
        self.audio_catch_up();
        let now = self.awe_frames();
        if let Some(awe) = &mut self.awe {
            awe.power_on(now);
        }
    }

    /// Apply the memory fixes (`game_fixes::Kind::MemoryAtSoundReset`)
    /// whose code is in conventional memory, as a program resets the DSP
    /// or the FM chip's timer flags.
    pub(super) fn apply_memory_fixes(&mut self) {
        let end = self.ram.len().min(0xA0000);
        let found =
            crate::game_fixes::find_code(&self.ram[..end], |fix| self.game_fix_enabled(fix));
        for (fix, code, base) in found {
            let data: Vec<_> =
                crate::game_fixes::data_writes(&self.ram[..end], code, base).collect();
            // Data that no longer holds what the fix lists is left alone;
            // the log says so, since the fix then does less.
            let data_note = match (code.data.is_empty(), data.is_empty()) {
                (true, _) => "",
                (false, false) => ", data rewritten",
                (false, true) => ", data left (not as listed)",
            };
            for (addr, byte) in crate::game_fixes::writes(code, base).chain(data) {
                self.write_8(addr, byte);
            }
            self.log_string(&format!(
                "[game fix] {}: {} ({}): code at {:05X} patched{}",
                fix.name, fix.game, fix.reason, base, data_note
            ));
            self.game_fix_applied(fix.name);
        }
    }

    /// Notes that the game fix `name` has applied, once
    /// (`game_fixes_applied`).
    pub fn game_fix_applied(&mut self, name: &'static str) {
        if !self.game_fixes_applied.contains(&name) {
            self.game_fixes_applied.push(name);
        }
    }

    /// Whether the `game_fixes` settings let `fix` apply.
    pub fn game_fix_enabled(&self, fix: &crate::game_fixes::Fix) -> bool {
        crate::game_fixes::enabled(
            fix,
            self.game_fixes,
            self.game_fixes_only.as_deref(),
            &self.game_fixes_off,
        )
    }

    /// Log each fix that a `game_fixes` list allows, and that is for the
    /// program file `file` by its name, that doesn't apply to it as it
    /// starts at `start` from `path` (`game_fixes::listed_misses`).
    pub fn log_listed_misses(
        &mut self,
        start: crate::game_fixes::Start,
        path: &str,
        file: &[u8],
    ) {
        let Some(only) = self.game_fixes_only.as_deref().filter(|_| self.game_fixes) else {
            return;
        };
        let is_file = |p: &str| self.disk.is_file(p);
        let mut misses = crate::game_fixes::listed_misses(start, path, file, is_file, only);
        misses.retain(|fix| self.game_fix_enabled(fix));
        for fix in misses {
            self.log_string(&format!(
                "[game fix] {}: game_fixes lists it, but {} isn't the file of {} it is for",
                fix.name,
                path,
                fix.game
            ));
        }
    }

    /// The Sound Blaster's resources now, as a BLASTER string: the base,
    /// IRQ and DMA channels a Plug and Play configuration or the SB16's
    /// mixer (80h and 81h) moved it to, with a line it has none of left
    /// out. None without a card, or while a ViBRA16C's audio device is
    /// inactive.
    pub fn sb_blaster(&self) -> Option<String> {
        let sb = self.sb.as_ref()?;
        let config = sb.config;
        let base = self.sb_base()?;
        let (dma8, dma16) = sb.dma();
        let mut s = format!("A{:X}", base);
        if let Some(irq) = sb.irq {
            s.push_str(&format!(" I{}", irq));
        }
        if let Some(dma) = dma8 {
            s.push_str(&format!(" D{}", dma));
        }
        if config.model.is_sb16() {
            if let Some(dma) = dma16 {
                s.push_str(&format!(" H{}", dma));
            }
            s.push_str(" P330");
        }
        if config.model == crate::sb::SbModel::Awe32 {
            s.push_str(&format!(" E{:X}", base + 0x400));
        }
        s.push_str(&format!(" T{}", config.model.blaster_type()));
        Some(s)
    }

    /// Give the Sound Blaster the IRQ and DMA channels the ViBRA16C's audio
    /// device has: none while it is inactive.
    pub(super) fn route_isapnp_audio(&mut self) {
        let Some(pnp) = &self.isapnp else { return };
        let audio = pnp.audio();
        if let Some(sb) = &mut self.sb {
            match audio {
                Some(audio) => sb.set_lines(audio.irq, audio.dma8, audio.dma16),
                None => sb.set_lines(None, None, None),
            }
        }
        self.sync_sb_irq();
    }
}

#[cfg(test)]
mod tests {
    use crate::bus::Bus;
    use crate::sb::SbConfig;

    /// Render `ms` of sound in steps of 10 ms, as the window does, and
    /// return the left samples.
    fn render(bus: &mut Bus, ms: u64) -> Vec<i16> {
        let mut left = Vec::new();
        for _ in 0..ms / 10 {
            bus.clock.icount += 10_000;
            bus.audio_catch_up();
            left.extend(bus.audio_out.drain(..).step_by(2));
        }
        left
    }

    /// A level the DAC holds, once the card's output coupling has taken
    /// it out of the sound, lets the mixer skip its frames as silence, as
    /// a card at the centre does. The next sample still comes through.
    #[test]
    fn a_held_level_faded_out_lets_the_mixer_rest() {
        let mut bus = Bus::new(std::path::PathBuf::from("."));
        bus.set_cycles_per_ms(1000);
        bus.configure_sound(Some(SbConfig::default()), true);
        bus.io_write(0x226, 1);
        bus.io_write(0x226, 0);
        let _ = bus.io_read(0x22A);
        render(&mut bus, 10);
        bus.io_write(0x22C, 0x10);
        bus.io_write(0x22C, 0xC0);
        let faded = render(&mut bus, 4000);
        let peak = faded.iter().max().unwrap();
        assert!(*peak > 10000, "{}", peak);
        assert_eq!(faded[faded.len() - 1], 0);
        assert!(bus.audio_settled && bus.audio_quiet(), "the mixer rests");
        bus.io_write(0x22C, 0x10);
        bus.io_write(0x22C, 0x40);
        assert!(!bus.audio_quiet(), "a new level is heard");
        let step = render(&mut bus, 10);
        let low = step.iter().min().unwrap();
        assert!(*low < -20000, "{}", low);
    }

    /// The speaker held high, its level taken out by its filter, lets the
    /// mixer rest also when the frame being made starts between two ticks,
    /// as after a long pause skipped or a version 9 state loaded.
    #[test]
    fn a_speaker_held_high_rests_from_a_frame_start() {
        use crate::bus::frame_tick;
        let mut bus = Bus::new(std::path::PathBuf::from("."));
        bus.set_cycles_per_ms(1000);
        // The data bit with the gate low: channel 2's output is high.
        bus.io_write(0x61, 0x02);
        render(&mut bus, 2000);
        assert!(bus.audio_quiet(), "the speaker rests at its level");
        let frame = (1..100)
            .map(|n| bus.audio_frames - n)
            .find(|&f| frame_tick(f).fract() != 0.0);
        bus.audio_frames = frame.unwrap();
        bus.speaker_high = 0.0;
        bus.speaker_until = frame_tick(bus.audio_frames);
        assert!(bus.audio_quiet(), "and from the start of a frame");
    }

    /// The speaker's clock moved past frames in one go while it holds a
    /// level leaves the state, the band-limiting's included, and gives the
    /// levels that stepping through the frames does: with the data bit
    /// clear from a clock between two eighths, with the output held high
    /// from a clock within an eighth, and with the band-limiting still
    /// taking a step out.
    #[test]
    fn holding_the_speaker_matches_stepping_it() {
        use crate::bus::frame_tick;
        let setups: [&dyn Fn(&mut Bus); 4] = [
            &|bus| bus.speaker_take_in(frame_tick(100) + 1.3),
            &|bus| {
                bus.speaker_data = true;
                bus.speaker_take_in(frame_tick(100) + 1.3);
            },
            &|bus| {
                bus.speaker_data = true;
                bus.speaker_take_in(frame_tick(100) + 0.7);
                bus.speaker_data = false;
                bus.speaker_take_in(frame_tick(105) + 0.4);
            },
            &|bus| {
                bus.speaker_data = true;
                bus.speaker_take_in(frame_tick(50));
            },
        ];
        let state = |bus: &Bus| {
            let mut mixer = bus.mixer.clone();
            mixer.speaker_parts = 0;
            mixer.speaker_parts_held = 0;
            format!("{} {} {:?}", bus.speaker_high.to_bits(), bus.speaker_until.to_bits(), mixer)
        };
        for (i, setup) in setups.iter().enumerate() {
            let first = bus_frame(*setup);
            for frames in [1, 2, 30, 500] {
                let mut stepped = Bus::new(std::path::PathBuf::from("."));
                let mut held = Bus::new(std::path::PathBuf::from("."));
                setup(&mut stepped);
                setup(&mut held);
                let to = first + frames;
                let a: Vec<u32> = (first..to).map(|n| stepped.speaker_frame(n).to_bits()).collect();
                let mut level = None;
                let b: Vec<u32> = (first..to)
                    .map(|n| held.speaker_frame_of(n, to, &mut level).to_bits())
                    .collect();
                assert_eq!(a, b, "setup {} over {} frames", i, frames);
                assert_eq!(state(&held), state(&stepped), "setup {} over {} frames", i, frames);
                assert_eq!(
                    held.mixer.speaker_parts + held.mixer.speaker_parts_held,
                    stepped.mixer.speaker_parts
                );
                if frames == 500 {
                    assert!(held.mixer.speaker_parts_held > 0, "setup {} holds", i);
                }
            }
        }
    }

    /// The mix frame the speaker's clock is in after `setup`.
    fn bus_frame(setup: &dyn Fn(&mut Bus)) -> u64 {
        let mut bus = Bus::new(std::path::PathBuf::from("."));
        setup(&mut bus);
        crate::bus::part_at(bus.speaker_until) / crate::bus::SPEAKER_PARTS
    }
}
