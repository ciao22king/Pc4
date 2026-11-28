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
    };

    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--fullscreen" | "-f" => result.fullscreen = true,
            "--no-jit" => result.jit = false,
            "--nogui" | "--headless" => result.headless = true,
            "--opengl" => result.backend = VideoBackend::OpenGL,
            "--null-gpu" => result.backend = VideoBackend::Null,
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
