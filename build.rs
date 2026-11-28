// Compiles the C++ backend and links it into Rust.
fn main() {
    // Build the C++ backend through the cc crate
    cc::Build::new()
        .cpp(true)
        .std("c++20")
        .flag_if_supported("-mavx2")
        .flag_if_supported("-msse4.2")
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
        .compile("pc4_backend");

    // Linking Vulkan
    println!("cargo:rustc-link-lib=vulkan");
    
    // Rebuild when the C++ sources change
    println!("cargo:rerun-if-changed=cpp/");
    println!("cargo:rerun-if-changed=build.rs");
}
