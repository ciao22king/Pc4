//! CLI argument parsing

use std::path::PathBuf;
use crate::VideoBackend;

pub struct CliArgs {
    pub game_path: Option<PathBuf>,
    pub backend: VideoBackend,
    pub fullscreen: bool,
    pub jit: bool,
    pub threads: Option<usize>,
}

pub fn parse_args() -> CliArgs {
    let mut args = std::env::args().skip(1);
    let mut result = CliArgs {
        game_path: None,
        backend: VideoBackend::Vulkan,
        fullscreen: false,
        jit: true,
        threads: None,
    };

    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--fullscreen" | "-f" => result.fullscreen = true,
            "--no-jit" => result.jit = false,
            "--opengl" => result.backend = VideoBackend::OpenGL,
            "--null-gpu" => result.backend = VideoBackend::Null,
            "--threads" => {
                if let Some(t) = args.next() {
                    result.threads = t.parse().ok();
                }
            }
            path if !path.starts_with('-') => {
                result.game_path = Some(PathBuf::from(path));
            }
            _ => {}
        }
    }

    result
}
