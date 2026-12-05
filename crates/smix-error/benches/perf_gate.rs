//! Benchmarks the string comparisons used to rank failure suggestions.

use criterion::{Criterion, criterion_group, criterion_main};
use smix_error::{edit_distance, similarity};
use std::hint::black_box;

fn perf_gate(c: &mut Criterion) {
    c.bench_function("similarity short typo", |b| {
        b.iter(|| similarity(black_box("Login"), black_box("Logon")))
    });
    c.bench_function("edit_distance medium", |b| {
        b.iter(|| edit_distance(black_box("Settings"), black_box("Setings")))
    });
}

criterion_group!(benches, perf_gate);
criterion_main!(benches);
