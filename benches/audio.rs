//! Audio synthesis on the emulation thread: what one video frame's worth of
//! sound (a 60th of a second) costs the chips that render it a sample at a
//! time.
//!
//! The AWE32 scenarios play all 32 voices from a looped sample in the
//! card's RAM, as a General MIDI piece does through a SoundFont driver,
//! with the voices' resonant filter set the ways SoundFont presets set it.

mod common;

use common::awe32::{FRAMES, PRESETS, Ports, frame, notes_on, set_up};
use criterion::{BenchmarkId, Criterion, criterion_group, criterion_main};
use rust_dos::awe32::Emu8000;
use rust_dos::bus::Bus;
use rust_dos::sb::{SbConfig, SbModel};
use std::hint::black_box;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// `iters` video frames from `frame`, timed. The notes start again before
/// each Criterion sample and run past the volume attack first, so every
/// sample measures notes 70 ms to a few seconds old.
fn time_frames<C: Ports>(chip: &mut C, iters: u64, frame: impl Fn(&mut C) -> f32) -> Duration {
    notes_on(chip);
    for _ in 0..4 {
        frame(chip);
    }
    let start = Instant::now();
    for _ in 0..iters {
        black_box(frame(chip));
    }
    start.elapsed()
}

/// One video frame of 32 voices with each filter preset, rendered by the
/// chip alone.
fn awe32_voices(c: &mut Criterion) {
    let mut group = c.benchmark_group("audio/awe32_32_voices");
    for preset in PRESETS {
        let mut chip = Emu8000::new(0x220, Arc::from([]), 512, 0);
        set_up(&mut chip, preset);
        // A silent chip would time nothing worth measuring.
        notes_on(&mut chip);
        let sounds = (0..FRAMES).map(|_| chip.render()).any(|(l, r)| l != 0.0 || r != 0.0);
        assert!(sounds, "{}: the voices are silent", preset.name);
        group.bench_with_input(BenchmarkId::from_parameter(preset.name), &preset, |b, _| {
            b.iter_custom(|iters| time_frames(&mut chip, iters, frame))
        });
    }
    group.finish();
}

/// The same through the whole machine: a bus with an AWE32 at 220h, the
/// driver's port writes, and each iteration a 60th of a second of emulated
/// time mixed into the output queue, as the emulation thread does between
/// two video frames.
fn awe32_machine(c: &mut Criterion) {
    let frame = |bus: &mut Bus| {
        bus.clock.icount += 1000 * 1000 / 60;
        if bus.clock.icount >= bus.clock.deadline {
            bus.service_timers();
        }
        bus.audio_catch_up();
        let n = bus.audio_out.len();
        bus.audio_out.clear();
        n as f32
    };
    let mut group = c.benchmark_group("audio/awe32_machine");
    for preset in PRESETS {
        let mut bus = Bus::new(PathBuf::from("."));
        bus.set_cycles_per_ms(1000);
        bus.set_awe_setup(Arc::from([]), 512);
        bus.configure_sound(Some(SbConfig { model: SbModel::Awe32, ..SbConfig::default() }), true);
        set_up(&mut bus, preset);
        notes_on(&mut bus);
        bus.clock.icount += 1000 * 1000 / 60;
        if bus.clock.icount >= bus.clock.deadline {
            bus.service_timers();
        }
        bus.audio_catch_up();
        assert!(bus.audio_out.iter().any(|&s| s != 0), "{}: the voices are silent", preset.name);
        bus.audio_out.clear();
        group.bench_with_input(BenchmarkId::from_parameter(preset.name), &preset, |b, _| {
            b.iter_custom(|iters| time_frames(&mut bus, iters, frame))
        });
    }
    group.finish();
}

criterion_group!(benches, awe32_voices, awe32_machine);
criterion_main!(benches);
