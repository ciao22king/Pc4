// Compiles the C++ frame-scaling kernels and links them into Rust.
fn main() {
    cc::Build::new()
        .cpp(true)
        .std("c++20")
        .include("cpp")
        // Frame scaling: AVX2 kernels behind a runtime feature check, so the
        // binary still runs on CPUs without AVX2 (they take the scalar path).
        .file("cpp/perf/upscale_kernels.cpp")
        // Container decryption: same idea, AES-NI when the CPU has it.
        .file("cpp/crypto/aes_cbc.cpp")
        .compile("pc4_backend");

    // The Vulkan loader is opened at run time (ash with libloading), so no
    // link flag and no Vulkan SDK are needed to build. The SPIR-V modules the
    // pipelines embed live in shaders/ and are compiled ahead of time.
    
    #[cfg(windows)]
    {
        let mut resource = winresource::WindowsResource::new();
        resource.set_icon("assets/icon.ico");
        resource.set("OriginalFilename", "pc4.exe");
        resource.set("FileDescription", "Pc4 PlayStation 4 emulator");
        resource.set("ProductName", "Pc4");
        resource.set("LegalCopyright", "GPL-2.0");
        resource.set("ProductVersion", env!("CARGO_PKG_VERSION"));
        resource.set("FileVersion", env!("CARGO_PKG_VERSION"));
        resource.compile().expect("cannot embed the Windows resources");
    }

    // Rebuild when the C++ sources change
    println!("cargo:rerun-if-changed=cpp/");
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=assets/icon.ico");
    println!("cargo:rerun-if-changed=shaders/");
}
