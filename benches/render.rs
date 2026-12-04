//! Host-side work the 3D cards' renderers share: the raster threads
//! handing out the rows of a frame (`common::pool`), on the 3dfx cards'
//! pool and on the ToadForce's.

mod common;

use common::pool;
use criterion::{Criterion, criterion_group, criterion_main};

fn pools(c: &mut Criterion) {
    let voodoo = pool::voodoo();
    let mut value = 0u16;
    c.bench_function("render/pool/voodoo/frame", |b| {
        b.iter(|| {
            value = value.wrapping_add(1);
            pool::voodoo_frame(&voodoo, value);
        })
    });
    c.bench_function("render/pool/voodoo/bands", |b| {
        b.iter(|| {
            value = value.wrapping_add(1);
            pool::voodoo_bands(&voodoo, value);
        })
    });
    let toadforce = pool::toadforce();
    c.bench_function("render/pool/toadforce/frame", |b| {
        b.iter(|| {
            value = value.wrapping_add(1);
            pool::toadforce_frame(&toadforce, value);
        })
    });
    c.bench_function("render/pool/toadforce/bands", |b| {
        b.iter(|| {
            value = value.wrapping_add(1);
            pool::toadforce_bands(&toadforce, value);
        })
    });
}

criterion_group!(benches, pools);
criterion_main!(benches);
