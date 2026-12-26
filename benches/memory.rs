//! Extended and expanded memory: what the XMS driver's and the EMS
//! driver's block moves cost, as real-mode programs use them to keep their
//! data above 1 MB and fetch it into conventional memory (a level's
//! graphics, a sound bank, a disk cache's sectors).

mod common;

use common::memory::{buffer, ems_machine, ems_move, xms_machine, xms_move};
use criterion::{BenchmarkId, Criterion, criterion_group, criterion_main};
use std::hint::black_box;

/// XMS moves from an extended memory block into conventional memory, and
/// from one block to another, in the sizes programs move: a 16 KB chunk,
/// 64 KB (a segment's worth), and 1 MB between blocks.
fn xms_moves(c: &mut Criterion) {
    let (mut cpu, from, to) = xms_machine("xms_moves");
    let buffer = buffer();
    let mut group = c.benchmark_group("memory/xms_to_conventional");
    for len in [0x4000u32, 0x1_0000 - 2] {
        group.bench_with_input(BenchmarkId::from_parameter(len), &len, |b, &len| {
            b.iter(|| {
                xms_move(&mut cpu, len, from, 0x1000, 0, buffer);
                black_box(cpu.bus.read_8(0x20000));
            })
        });
    }
    group.finish();
    let mut group = c.benchmark_group("memory/conventional_to_xms");
    let len = 0x1_0000 - 2;
    group.bench_with_input(BenchmarkId::from_parameter(len), &len, |b, &len| {
        b.iter(|| xms_move(&mut cpu, len, 0, buffer, to, 0x2000))
    });
    group.finish();
    c.bench_function("memory/xms_to_xms/1048576", |b| {
        b.iter(|| xms_move(&mut cpu, 0x10_0000, from, 0, to, 0))
    });
}

/// EMS function 57h, AL=0: move 64 KB from logical page 0 of a handle
/// into conventional memory, as an EMS game fetches a level's data without
/// mapping it.
fn ems_moves(c: &mut Criterion) {
    let mut cpu = ems_machine("ems_moves");
    c.bench_function("memory/ems_to_conventional/65536", |b| {
        b.iter(|| black_box(ems_move(&mut cpu)))
    });
}

criterion_group!(benches, xms_moves, ems_moves);
criterion_main!(benches);
