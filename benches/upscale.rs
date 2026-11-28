//! Measures the two halves of the scaling pipeline against each other.
//!
//! Run with: cargo bench --bench upscale

use criterion::{criterion_group, criterion_main, BenchmarkId, Criterion, Throughput};
use pc4_core::perf::{upscale::Backend, Filter, Frame, Upscaler};
use std::hint::black_box;

const SOURCE: (u32, u32) = (1286, 724);
const TARGET: (u32, u32) = (1920, 1080);

fn frame(width: u32, height: u32) -> Frame {
    let mut frame = Frame::new(width, height);
    let mut state = 0x2545_F491_4F6C_DD1Du64;
    for byte in frame.data.iter_mut() {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        *byte = (state & 0xFF) as u8;
    }
    frame
}

fn bench_upscale(c: &mut Criterion) {
    let source = frame(SOURCE.0, SOURCE.1);
    let mut target = Frame::new(TARGET.0, TARGET.1);

    let mut group = c.benchmark_group("upscale_1286x724_to_1920x1080");
    group.throughput(Throughput::Elements((TARGET.0 * TARGET.1) as u64));

    for filter in [Filter::Bilinear, Filter::CatmullRom, Filter::Lanczos2] {
        for backend in [Backend::Rust, Backend::Native] {
            let label = format!("{}_{}", filter.label(), backend.label());
            let mut upscaler =
                Upscaler::with_backend(filter, 0.3, SOURCE, TARGET, backend).unwrap();
            group.bench_with_input(BenchmarkId::new("frame", label), &filter, |b, _| {
                b.iter(|| {
                    upscaler.run(black_box(&source), &mut target).unwrap();
                });
            });
        }
    }

    group.finish();
}

fn bench_sharpen(c: &mut Criterion) {
    let mut group = c.benchmark_group("sharpen_1920x1080");
    group.throughput(Throughput::Elements((TARGET.0 * TARGET.1) as u64));

    let mut reference = frame(TARGET.0, TARGET.1);
    group.bench_function("rust_reference", |b| {
        b.iter(|| pc4_core::perf::upscale::sharpen(black_box(&mut reference), 0.5));
    });

    let mut native = frame(TARGET.0, TARGET.1);
    group.bench_function("cpp_avx2", |b| {
        b.iter(|| pc4_core::perf::upscale::sharpen_native(black_box(&mut native), 0.5));
    });

    group.finish();
}

criterion_group!(benches, bench_upscale, bench_sharpen);
criterion_main!(benches);
