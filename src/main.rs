//! Pc4 - PS4 Emulator
//!
//! Main entry point. Launches the desktop GUI by default, or headless CLI
//! mode when `--nogui` is specified.
//!
//! LEGAL NOTICE: This project includes zero Sony firmware, BIOS, keys, or
//! copyrighted system files. Emulation is implemented via independent HLE.

use anyhow::Result;
use std::path::PathBuf;
use tracing::{error, info};
use tracing_subscriber::EnvFilter;

mod cli;

use pc4_core::{
    perf::{HardwareProfile, PerformancePlan, PerformanceSettings, Tier},
    ui::Pc4App,
    utils::log::{push_log, LogLevel},
    Emulator, EmulatorConfig,
};

fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| EnvFilter::new("pc4=info")),
        )
        .with_target(true)
        .init();

    let args = cli::parse_args();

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
            .with_min_inner_size([820.0, 540.0]),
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
    println!("  threads    {}", config.cpu_threads);
    println!(
        "  kernels    {}",
        pc4_core::perf::Backend::detect().label()
    );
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
