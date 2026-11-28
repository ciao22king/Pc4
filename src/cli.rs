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
    };

    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--fullscreen" | "-f" => result.fullscreen = true,
            "--no-jit" => result.jit = false,
            "--nogui" | "--headless" => result.headless = true,
            "--opengl" => result.backend = VideoBackend::OpenGL,
            "--null-gpu" => result.backend = VideoBackend::Null,
            "--print-plan" => result.print_plan = true,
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
