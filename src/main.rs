//! Pc4 - PS4 Emulator
//! 
//! Entry point principale dell'emulatore.
//! 
//! NOTA LEGALE: Questo progetto non include firmware Sony, BIOS, o
//! qualsiasi file protetto da copyright. L'emulazione è implementata
//! tramite reverse engineering indipendente (legale per interoperabilità).

use anyhow::Result;
use tracing::{info, warn, error};
use tracing_subscriber::EnvFilter;
use std::path::PathBuf;

mod cli;

use pc4_core::{
    Emulator,
    EmulatorConfig,
    loader::GameLoader,
};

fn main() -> Result<()> {
    // Setup logging
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| EnvFilter::new("pc4=info"))
        )
        .with_target(true)
        .init();

    info!("🎮 Pc4 PS4 Emulator v{}", env!("CARGO_PKG_VERSION"));
    info!("📋 Legale: nessun file Sony incluso. Reverse engineering indipendente.");

    // Parse CLI arguments
    let args = cli::parse_args();

    // Build emulator config
    let config = EmulatorConfig {
        game_path: args.game_path,
        video_backend: args.backend,
        fullscreen: args.fullscreen,
        enable_jit: args.jit,
        cpu_threads: args.threads.unwrap_or_else(|| num_cpus::get() / 2),
        shader_cache_path: dirs_next::cache_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("pc4/shaders"),
    };

    // Validate no Sony firmware is required
    validate_legal_requirements(&config)?;

    // Create and run emulator
    let mut emulator = Emulator::new(config)?;
    emulator.run()?;

    Ok(())
}

/// Verifica che nessun file Sony protetto venga caricato
fn validate_legal_requirements(config: &EmulatorConfig) -> Result<()> {
    // Lista di file Sony che NON devono mai essere presenti o richiesti
    let forbidden_patterns = [
        "PS4UPDATE.PUP",
        "bios.bin",
        "ps4_bios",
        "orbis_bios",
        "system.bin",
        "sce_module",  // Sony system modules
        "libSce",      // Sony SDK libraries (no redistribution)
    ];

    if let Some(ref game_path) = config.game_path {
        let path_str = game_path.to_string_lossy().to_lowercase();
        for forbidden in &forbidden_patterns {
            if path_str.contains(&forbidden.to_lowercase()) {
                error!(
                    "⚠️  File Sony protetto rilevato: {}. \
                     Pc4 non supporta file Sony proprietari.",
                    forbidden
                );
                anyhow::bail!(
                    "File Sony proprietario non supportato: {}. \
                     Usare solo game dump personali.",
                    forbidden
                );
            }
        }
    }

    info!("✅ Verifica legalità superata");
    Ok(())
}
