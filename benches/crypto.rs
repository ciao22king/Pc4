//! AES-CBC throughput: AES-NI against the portable tables and the Rust reference.

use criterion::{criterion_group, criterion_main, BenchmarkId, Criterion, Throughput};
use pc4_core::crypto;

fn payload(blocks: usize) -> Vec<u8> {
    let mut state = 0x9e37_79b9_7f4a_7c15u64;
    (0..blocks * 16)
        .map(|_| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state >> 24) as u8
        })
        .collect()
}

fn bench_decrypt(c: &mut Criterion) {
    let key = (0u8..32).collect::<Vec<_>>();
    let iv = [0x42u8; 16];
    let plain = payload(64 * 1024);
    let cipher = crypto::encrypt_cbc(&key, &iv, &plain).expect("encrypt");

    let mut group = c.benchmark_group("aes_cbc_decrypt_1mib");
    group.throughput(Throughput::Bytes(cipher.len() as u64));

    group.bench_function(BenchmarkId::new("dispatched", crypto::backend_label()), |b| {
        b.iter(|| crypto::decrypt_cbc(&key, &iv, &cipher).expect("decrypt"));
    });
    group.bench_function("rust_reference", |b| {
        b.iter(|| crypto::decrypt_cbc_reference(&key, &iv, &cipher).expect("decrypt"));
    });

    group.finish();
}

criterion_group!(benches, bench_decrypt);
criterion_main!(benches);
