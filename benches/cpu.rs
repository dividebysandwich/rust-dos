//! Guest code on the two engines: a DOS program's loop of arithmetic,
//! memory accesses, calls and a port write now and then, run for a slice
//! of emulated time on the interpreter and on the dynamic recompiler.
//!
//! The profiled variants run the same with a profile started
//! (`rust_dos::profile`), which shows what profiling costs, and the plain
//! ones compared with a baseline from before a change show what the
//! profiler's hooks cost while it is off.

mod common;

use common::guest::{running, slice};
use criterion::{Criterion, criterion_group, criterion_main};
use rust_dos::cpu::CoreMode;

fn engines(c: &mut Criterion) {
    for (name, core) in [("interpreter", CoreMode::Normal), ("recompiler", CoreMode::Dynamic)] {
        let mut cpu = running(&format!("cpu_{}", name), core);
        c.bench_function(&format!("cpu/{}", name), |b| b.iter(|| slice(&mut cpu)));
    }
}

fn profiled(c: &mut Criterion) {
    use rust_dos::profile::session::{Options, Session};
    for (name, core) in [("interpreter", CoreMode::Normal), ("recompiler", CoreMode::Dynamic)] {
        let mut cpu = running(&format!("cpu_profiled_{}", name), core);
        let mut session = Session::start(&mut cpu, Options::default()).unwrap();
        c.bench_function(&format!("cpu/{}/profiled", name), |b| b.iter(|| slice(&mut cpu)));
        session.stop(&mut cpu);
    }
}

criterion_group!(benches, engines, profiled);
criterion_main!(benches);
