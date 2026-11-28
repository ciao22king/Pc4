// Compiles the C++ backend and links it into Rust.
fn main() {
    // Build the C++ backend through the cc crate
    cc::Build::new()
        .cpp(true)
        .std("c++20")
        .file("cpp/vulkan_backend/vulkan_renderer.cpp")
        .file("cpp/vulkan_backend/vulkan_swapchain.cpp")
        .file("cpp/vulkan_backend/vulkan_pipeline.cpp")
        .file("cpp/vulkan_backend/vulkan_memory.cpp")
        .file("cpp/vulkan_backend/gcn_translator.cpp")
        .file("cpp/shader_compiler/gcn_decoder.cpp")
        .file("cpp/shader_compiler/spirv_emitter.cpp")
        .file("cpp/shader_compiler/shader_cache.cpp")
        .file("cpp/audio_backend/audio_output.cpp")
        .file("cpp/audio_backend/snd_formats.cpp")
        // Frame scaling: AVX2 kernels behind a runtime feature check, so the
        // binary still runs on CPUs without AVX2 (they take the scalar path).
        .file("cpp/perf/upscale_kernels.cpp")
        .compile("pc4_backend");

    // The C++ backend does not call the Vulkan API yet, so the loader is not
    // linked. Add `cargo:rustc-link-lib=vulkan` back together with the first
    // real backend call, and only when the loader is actually required.
    
    // Rebuild when the C++ sources change
    println!("cargo:rerun-if-changed=cpp/");
    println!("cargo:rerun-if-changed=build.rs");
}
