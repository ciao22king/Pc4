// Compiles the C++ frame-scaling kernels and links them into Rust.
fn main() {
    cc::Build::new()
        .cpp(true)
        .std("c++20")
        // Frame scaling: AVX2 kernels behind a runtime feature check, so the
        // binary still runs on CPUs without AVX2 (they take the scalar path).
        .file("cpp/perf/upscale_kernels.cpp")
        // Container decryption: same idea, AES-NI when the CPU has it.
        .file("cpp/crypto/aes_cbc.cpp")
        .compile("pc4_backend");

    // The C++ backend does not call the Vulkan API yet, so the loader is not
    // linked. Add `cargo:rustc-link-lib=vulkan` back together with the first
    // real backend call, and only when the loader is actually required.
    
    // Rebuild when the C++ sources change
    println!("cargo:rerun-if-changed=cpp/");
    println!("cargo:rerun-if-changed=build.rs");
}
