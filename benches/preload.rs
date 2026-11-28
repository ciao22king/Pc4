//! What the loading screen buys: the same reads, once from disk and once from
//! the preload cache.
//!
//! The disk numbers are this machine's page cache being nice, not a cold NVMe
//! queue, so treat them as a lower bound on the win.

use std::fs;
use std::hint::black_box;
use std::path::PathBuf;

use criterion::{criterion_group, criterion_main, BatchSize, Criterion, Throughput};
use pc4_core::preload::{self, AssetCache, Budget, Progress};

const FILES: usize = 256;
const FILE_SIZE: usize = 64 * 1024;

fn corpus() -> PathBuf {
    let dir = std::env::temp_dir().join("pc4-preload-bench");
    if dir.join("textures").join("t255.gnf").is_file() {
        return dir;
    }
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("textures")).unwrap();
    let block: Vec<u8> = (0..FILE_SIZE).map(|i| (i % 251) as u8).collect();
    for index in 0..FILES {
        fs::write(dir.join("textures").join(format!("t{index}.gnf")), &block).unwrap();
    }
    dir
}

fn cached(paths: &[PathBuf], cache: &AssetCache) {
    for path in paths {
        black_box(cache.get(path).map(|data| data.len()));
    }
}

fn on_disk(paths: &[PathBuf]) {
    for path in paths {
        let read = fs::read(path).map(|data| data.len());
        black_box(read.ok());
    }
}

fn preload_bench(c: &mut Criterion) {
    let dir = corpus();
    let cache = AssetCache::new(Budget::from_megabytes(256));
    let progress = Progress::new();
    preload::preload(&dir, cache.budget(), &cache, &progress);

    let paths: Vec<PathBuf> = preload::manifest(&dir)
        .into_iter()
        .map(|asset| dir.join(asset.path))
        .collect();
    assert!(paths.iter().all(|path| cache.contains(path)), "corpus is preloaded");

    let mut group = c.benchmark_group("first-read");
    group.throughput(Throughput::Bytes((paths.len() * FILE_SIZE) as u64));
    group.bench_function("from the preload cache", |b| {
        b.iter(|| cached(black_box(&paths), &cache))
    });
    group.bench_function("from the file system", |b| {
        b.iter_batched(
            || (),
            |()| on_disk(black_box(&paths)),
            BatchSize::LargeInput,
        )
    });
    group.finish();

    // Opening through the VFS, which is the path the guest actually takes.
    let mut group = c.benchmark_group("preload-pass");
    group.throughput(Throughput::Bytes((paths.len() * FILE_SIZE) as u64));
    group.bench_function("manifest, plan and read", |b| {
        b.iter(|| {
            let cache = AssetCache::new(Budget::from_megabytes(256));
            let progress = Progress::new();
            let report = preload::preload(black_box(dir.as_path()), cache.budget(), &cache, &progress);
            black_box((report.files, report.bytes));
        })
    });
    group.finish();
}

criterion_group!(benches, preload_bench);
criterion_main!(benches);
