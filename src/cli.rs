//! CLI argument parsing

use std::path::PathBuf;
use pc4_core::VideoBackend;

pub struct CliArgs {
    pub game_path: Option<PathBuf>,
    pub backend: VideoBackend,
    pub fullscreen: bool,
    pub jit: bool,
    pub headless: bool,
    pub threads: Option<usize>,
    /// Print the detected hardware and the rendering plan, then exit.
    pub print_plan: bool,
    /// Render scale override, 0.5 to 1.0.
    pub render_scale: Option<f32>,
    /// Unpack this package, then exit.
    pub extract: Option<PathBuf>,
    /// Where the package goes; defaults to `<name>.extracted` next to it.
    pub out_dir: Option<PathBuf>,
    /// Key and IV for encrypted package entries, overriding the environment.
    pub pkg_key: Option<String>,
    pub pkg_iv: Option<String>,
    /// Print the version and exit.
    pub version: bool,
    /// Skip the loading-screen preload; assets are read on first use.
    pub no_preload: bool,
    /// Preload cache cap in megabytes. Zero derives it from installed RAM.
    pub preload_budget: Option<u32>,
    /// Print the Vulkan device and exit.
    pub gpu_info: bool,
    /// Draw and read back a frame on the GPU, then exit.
    pub gpu_selftest: bool,
}

pub fn parse_args() -> CliArgs {
    let mut args = std::env::args().skip(1);
    let mut result = CliArgs {
        game_path: None,
        backend: VideoBackend::Vulkan,
        fullscreen: false,
        jit: true,
        headless: false,
        threads: None,
        print_plan: false,
        render_scale: None,
        extract: None,
        out_dir: None,
        pkg_key: None,
        pkg_iv: None,
        version: false,
        no_preload: false,
        preload_budget: None,
        gpu_info: false,
        gpu_selftest: false,
    };

    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--fullscreen" | "-f" => result.fullscreen = true,
            "--no-jit" => result.jit = false,
            "--nogui" | "--headless" => result.headless = true,
            "--opengl" => result.backend = VideoBackend::OpenGL,
            "--null-gpu" => result.backend = VideoBackend::Null,
            "--print-plan" => result.print_plan = true,
            "--gpu-info" => result.gpu_info = true,
            "--gpu-selftest" => result.gpu_selftest = true,
            "--extract" => {
                if let Some(value) = args.next() {
                    result.extract = Some(PathBuf::from(value));
                }
            }
            "--out" => {
                if let Some(value) = args.next() {
                    result.out_dir = Some(PathBuf::from(value));
                }
            }
            "--pkg-key" => result.pkg_key = args.next(),
            "--pkg-iv" => result.pkg_iv = args.next(),
            "--version" | "-V" => result.version = true,
            "--no-preload" => result.no_preload = true,
            "--preload-budget" => {
                result.preload_budget = args
                    .next()
                    .and_then(|value| value.parse().ok())
            }
            "--render-scale" => {
                if let Some(value) = args.next() {
                    result.render_scale = value.parse().ok();
                }
            }
            "--threads" => {
                if let Some(t) = args.next() {
                    result.threads = t.parse().ok();
                }
            }
            "--help" | "-h" => {
                println!(
                    "Pc4 PS4 Emulator v{}\n\
                     Usage: pc4 [OPTIONS] [GAME_PATH]\n\n\
                     Options:\n\
                     \x20 -f, --fullscreen   Start in fullscreen\n\
                     \x20 --no-jit           Use software interpreter instead of LLVM JIT\n\
                     \x20 --nogui            Run without GUI (headless CLI mode)\n\
                     \x20 --opengl           Use OpenGL backend\n\
                     \x20 --null-gpu         Use Null GPU backend (testing)\n\
                     \x20 --threads <N>      Number of CPU threads\n\
                     \x20 --render-scale <S> Render scale from 0.5 to 1.0 (default 1.0)\n\
                     \x20 --print-plan       Print detected hardware and rendering plan\n\
                     \x20 --gpu-info         Print the Vulkan device and exit\n\
                     \x20 --gpu-selftest     Draw and read back a frame on the GPU, then exit\n\
                     \x20 --extract <PKG>    Unpack a package and exit\n\
                     \x20 --out <DIR>        Where --extract writes (default: <name>.extracted)\n\
                     \x20 --pkg-key <HEX>    Key for encrypted package entries\n\
                     \x20 --pkg-iv <HEX>     IV for encrypted package entries\n\
                     \x20 --no-preload       Read assets on use, not before launch\n\
                     \x20 --preload-budget   Cache cap in MB (0 = from RAM)\n\
                     \x20 -V, --version      Print the version\n\
                     \x20 -h, --help         Show this help",
                    env!("CARGO_PKG_VERSION")
                );
                std::process::exit(0);
            }
            path if !path.starts_with('-') => {
                result.game_path = Some(PathBuf::from(path));
            }
            _ => {}
        }
    }

    result
}
