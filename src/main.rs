// Release builds on Windows are a GUI application, not a console one: without
// this, double-clicking pc4.exe opens a terminal window behind the emulator.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

//! Pc4 - PS4 Emulator
//!
//! Main entry point. Launches the desktop GUI by default, or headless CLI
//! mode when `--nogui` is specified.
//!
//! LEGAL NOTICE: This project includes zero Sony firmware, BIOS, keys, or
//! copyrighted system files. Emulation is implemented via independent HLE.

use anyhow::Result;
use std::path::PathBuf;
use tracing::{error, info, warn};
use tracing_subscriber::EnvFilter;

mod cli;

use pc4_core::{
    perf::{HardwareProfile, PerformancePlan, PerformanceSettings, Tier},
    ui::Pc4App,
    utils::log::{push_log, LogLevel},
    Emulator, EmulatorConfig,
};

/// Window icon, decoded from the PNG that the packages also ship.
fn window_icon() -> egui::IconData {
    let bytes = include_bytes!("../assets/icon.png");
    match image::load_from_memory(bytes) {
        Ok(image) => {
            let image = image.to_rgba8();
            let (width, height) = image.dimensions();
            egui::IconData {
                rgba: image.into_raw(),
                width,
                height,
            }
        }
        // The bytes are compiled in, so this cannot happen in a shipped build.
        Err(error) => {
            warn!("Icon could not be decoded: {error}");
            egui::IconData::default()
        }
    }
}

fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| EnvFilter::new("pc4=info")),
        )
        .with_target(true)
        .init();

    let args = cli::parse_args();

    if args.version {
        println!("Pc4 {} ({})", env!("CARGO_PKG_VERSION"), std::env::consts::ARCH);
        return Ok(());
    }

    if args.gpu_info {
        return print_gpu_info();
    }

    if args.gpu_selftest {
        return run_gpu_selftest();
    }

    if let Some(package) = &args.extract {
        return extract_package(package, args.out_dir.clone(), args.pkg_key, args.pkg_iv);
    }

    let profile = HardwareProfile::detect();

    // Entry-level hardware gets a lower render scale out of the box; stronger
    // machines start at native resolution.
    let mut performance = match profile.tier() {
        Tier::Entry => PerformancePlan::recommend(&profile, 60),
        _ => PerformanceSettings::default(),
    };
    if let Some(scale) = args.render_scale {
        performance.render_scale = scale.clamp(0.5, 1.0);
    }

    let config = EmulatorConfig {
        game_path: args.game_path.clone(),
        video_backend: args.backend,
        fullscreen: args.fullscreen,
        enable_jit: args.jit,
        cpu_threads: args.threads.unwrap_or_else(|| profile.recommended_threads()),
        shader_cache_path: default_cache_dir().join("shaders"),
        performance,
        output_size: (1920, 1080),
        preload: pc4_core::preload::Settings {
            enabled: !args.no_preload,
            budget_mb: args.preload_budget.unwrap_or(0),
        },
    };

    validate_legal_requirements(&config)?;

    if args.print_plan {
        print_plan(&config);
        return Ok(());
    }

    push_log(
        LogLevel::Info,
        "core",
        format!(
            "Pc4 PS4 Emulator v{} initialized (No Sony BIOS/firmware)",
            env!("CARGO_PKG_VERSION")
        ),
    );

    if args.headless {
        info!("Pc4 PS4 Emulator v{} (headless)", env!("CARGO_PKG_VERSION"));
        let mut emulator = Emulator::new(config)?;
        emulator.run()?;
        return Ok(());
    }

    // Launch desktop GUI
    let initial_game = args.game_path;
    let native_options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(concat!("Pc4 — PS4 Emulator v", env!("CARGO_PKG_VERSION")))
            .with_inner_size([1180.0, 740.0])
            .with_min_inner_size([820.0, 540.0])
            .with_icon(window_icon()),
        ..Default::default()
    };

    eframe::run_native(
        "Pc4",
        native_options,
        Box::new(move |cc| Ok(Box::new(Pc4App::new(cc, initial_game)))),
    )
    .map_err(|e| anyhow::anyhow!("Failed to launch GUI: {}", e))?;

    Ok(())
}

/// Prints the Vulkan device the emulator will render on, then exits.
fn print_gpu_info() -> Result<()> {
    match pc4_core::gpu::vulkan::probe() {
        Ok(report) => {
            println!("Pc4 Vulkan device");
            println!("{report}");
            Ok(())
        }
        Err(error) => {
            eprintln!("Vulkan unavailable: {error:#}");
            std::process::exit(1);
        }
    }
}

/// Draws a frame on the GPU, reads it back and checks the pixels. This is the
/// check the release workflow runs on the packaged artifacts.
fn run_gpu_selftest() -> Result<()> {
    let memory = std::sync::Arc::new(pc4_core::memory::MemorySystem::new(
        256 * 1024 * 1024,
    )?);
    let size = (256, 144);
    let mut backend = pc4_core::gpu::vulkan::VulkanBackend::new(
        default_cache_dir().join("shaders"),
        size,
        size,
        false,
        Some(memory),
    )?;

    let report = backend.selftest()?;
    println!("Pc4 Vulkan self-test");
    println!("  device      {}", report.device);
    println!("  api         {}", report.api_version);
    println!(
        "  upload      top {} bottom {}",
        hex_pixel(report.upload_pixels[0]),
        hex_pixel(report.upload_pixels[1])
    );
    println!(
        "  guest draw  {} px left, {} px right",
        report.draw_coverage.0, report.draw_coverage.1
    );
    println!(
        "  GCN shader  {} px left, {} px right",
        report.shader_coverage.0, report.shader_coverage.1
    );
    println!("  frames      {}", report.frames);
    println!("  result      passed");
    Ok(())
}

fn hex_pixel(pixel: [u8; 4]) -> String {
    format!(
        "{:02x}{:02x}{:02x}{:02x}",
        pixel[0], pixel[1], pixel[2], pixel[3]
    )
}

/// Unpacks a package into a directory and prints what came out.
fn extract_package(
    package: &std::path::Path,
    out_dir: Option<PathBuf>,
    key_hex: Option<String>,
    iv_hex: Option<String>,
) -> Result<()> {
    use pc4_core::loader::pkg::{EntryKey, Pkg};

    let data = std::fs::read(package)
        .map_err(|error| anyhow::anyhow!("cannot read {}: {error}", package.display()))?;
    let bundle = Pkg::parse(&data)?;

    let key = match (key_hex, iv_hex) {
        (Some(key), Some(iv)) => Some(EntryKey::from_hex(&key, &iv)?),
        (Some(_), None) => anyhow::bail!("--pkg-key needs --pkg-iv"),
        (None, Some(_)) => anyhow::bail!("--pkg-iv needs --pkg-key"),
        (None, None) => EntryKey::from_env(),
    };

    let target = out_dir.unwrap_or_else(|| pc4_core::loader::extraction_dir(package));
    let written = bundle.extract_to(&target, key.as_ref())?;

    println!("Pc4 package report");
    println!("  package   {}", package.display());
    println!("  entries   {}", bundle.entries.len());
    println!("  output    {}", target.display());
    for (entry, path) in bundle.entries.iter().zip(written.iter()) {
        println!(
            "  file      {:<32} {:>10} bytes{}",
            entry.name,
            entry.size,
            if entry.encrypted { "  (encrypted)" } else { "" }
        );
        println!("            {}", path.display());
    }

    Ok(())
}

/// Prints the hardware report and the rendering plan, then exits.
fn print_plan(config: &EmulatorConfig) {
    let plan = PerformancePlan::resolve(
        &HardwareProfile::detect(),
        config.output_size,
        &config.performance,
    );

    println!("Pc4 performance report");
    println!("  host       {}", HardwareProfile::detect().summary());
    println!("  tier       {}", plan.tier.label());
    println!("  render     {}", plan.describe());
    println!("  target     {}", if config.performance.target_fps == 0 {
        "unlimited".to_string()
    } else {
        format!("{} fps ({:.1} ms per frame)", plan.settings.target_fps, plan.frame_budget_ms())
    });
    println!("  sharpness  {:.0}%", plan.settings.sharpness * 100.0);
    println!(
        "  dynamic    {}",
        if plan.settings.dynamic_resolution { "on" } else { "off" }
    );
    println!(
        "  preload    {}",
        match config.preload.budget_mb {
            0 => "1/8 of RAM".to_string(),
            megabytes => format!("{megabytes} MB"),
        }
    );
    println!("  threads    {}", config.cpu_threads);
    println!(
        "  kernels    {}",
        pc4_core::perf::Backend::detect().label()
    );
    println!("  package     {}", pc4_core::crypto::backend_label());
    println!("  DLSS       {}", plan.dlss.short());

    for note in &plan.notes {
        println!("  note       {note}");
    }
}

fn default_cache_dir() -> PathBuf {
    if let Some(xdg) = std::env::var_os("XDG_CACHE_HOME") {
        return PathBuf::from(xdg).join("pc4");
    }
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        return PathBuf::from(local).join("Pc4").join("cache");
    }
    if let Some(home) = std::env::var_os("HOME") {
        return PathBuf::from(home).join(".cache").join("pc4");
    }
    PathBuf::from("cache")
}

/// Ensures no proprietary Sony firmware or system files are loaded.
pub fn validate_legal_requirements(config: &EmulatorConfig) -> Result<()> {
    let forbidden_patterns = [
        "PS4UPDATE.PUP",
        "bios.bin",
        "ps4_bios",
        "orbis_bios",
        "system.bin",
        "sce_module",
        "libSce",
    ];

    if let Some(ref game_path) = config.game_path {
        let path_str = game_path.to_string_lossy().to_lowercase();
        for forbidden in &forbidden_patterns {
            if path_str.contains(&forbidden.to_lowercase()) {
                error!(
                    "Protected Sony file rejected: {}. Pc4 does not support proprietary Sony files.",
                    forbidden
                );
                anyhow::bail!(
                    "Proprietary Sony file not supported: {}. Use personal dumps or homebrew only.",
                    forbidden
                );
            }
        }
    }

    info!("Legal compliance check passed");
    Ok(())
}
