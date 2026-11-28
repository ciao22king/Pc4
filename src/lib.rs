//! Pc4 Core Library
//! 
//! Core library of the PS4 emulator.
//! Contains no Sony code; HLE is implemented from scratch.

// The emulation core is built subsystem by subsystem, so state is frequently
// stored before the code that consumes it exists. Revisit once the CPU, GPU and
// kernel loops are complete.
#![allow(dead_code)]

pub mod cpu;
pub mod gpu;
pub mod memory;
pub mod kernel;
pub mod audio;
pub mod input;
pub mod crypto;
pub mod loader;
pub mod hle;
pub mod perf;
pub mod preload;
pub mod utils;
pub mod ui;

use anyhow::Result;
use std::path::{Path, PathBuf};
use tracing::{info, warn};
use parking_lot::RwLock;
use std::sync::Arc;

use perf::{PerformanceManager, PerformanceSettings};
use cpu::Cpu;
use gpu::Gpu;
use memory::MemorySystem;
use kernel::Kernel;
use audio::AudioSystem;
use input::InputSystem;
use loader::GameLoader;

/// Supported video backends
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum VideoBackend {
    #[default]
    Vulkan,   // Preferito - migliori performance
    OpenGL,   // Fallback
    Null,     // Testing/headless
}



/// Main emulator configuration
#[derive(Debug, Clone)]
pub struct EmulatorConfig {
    pub game_path: Option<PathBuf>,
    pub video_backend: VideoBackend,
    pub fullscreen: bool,
    pub enable_jit: bool,
    pub cpu_threads: usize,
    pub shader_cache_path: PathBuf,
    /// Render scale, upscaling filter and frame target.
    pub performance: PerformanceSettings,
    /// Size of the window the frames are presented into.
    pub output_size: (u32, u32),
    /// Loading-screen preload: read assets before the guest starts.
    pub preload: preload::Settings,
}

impl Default for EmulatorConfig {
    fn default() -> Self {
        Self {
            game_path: None,
            video_backend: VideoBackend::Vulkan,
            fullscreen: false,
            enable_jit: true,
            cpu_threads: 4,
            shader_cache_path: PathBuf::from("cache/shaders"),
            performance: PerformanceSettings::default(),
            output_size: (1920, 1080),
            preload: preload::Settings::default(),
        }
    }
}

/// Directory holding a game's content.
///
/// A package is read next to itself, an executable next to its siblings, and a
/// directory is used as is. This is the root the VFS mounts on `/app0` and the
/// preloader walks.
pub fn content_root(path: &Path) -> PathBuf {
    if path.is_dir() {
        return path.to_path_buf();
    }
    let is_package = path
        .extension()
        .map(|extension| extension.eq_ignore_ascii_case("pkg"))
        .unwrap_or(false);
    if is_package {
        return loader::extraction_dir(path);
    }
    path.parent()
        .unwrap_or(Path::new("."))
        .to_path_buf()
}

/// Emulator state
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum EmulatorState {
    Idle,
    Running,
    Paused,
    Stopped,
    Error,
}

/// Main PS4 emulator
pub struct Emulator {
    config: EmulatorConfig,
    state: Arc<RwLock<EmulatorState>>,
    
    // Subsystems
    cpu: Arc<RwLock<Cpu>>,
    gpu: Arc<RwLock<Gpu>>,
    memory: Arc<MemorySystem>,
    kernel: Arc<Kernel>,
    audio: Arc<AudioSystem>,
    input: Arc<InputSystem>,

    /// Hardware profile plus the resolved rendering plan.
    performance: PerformanceManager,

    /// Assets read during the loading screen, served by the VFS on open.
    preload_cache: Arc<preload::AssetCache>,
    /// Live progress of the preload pass, polled by the loading overlay.
    preload_progress: Arc<preload::Progress>,
    /// What the last preload pass did.
    preload_report: Option<preload::Report>,

    /// HLE function registry (libc, libkernel, libScePad).
    hle: crate::hle::HleRegistry,

    /// Guest memory access for HLE calls.
    hle_context: crate::hle::HleContext,
}

impl Emulator {
    /// Creates a new emulator
    pub fn new(config: EmulatorConfig) -> Result<Self> {
        info!("Initialising Pc4");
        
        // Allocate the PS4 user address space (8 GB)
        // The PS4 shares 8 GB of GDDR5 between CPU and GPU
        let memory = Arc::new(MemorySystem::new(
            8 * 1024 * 1024 * 1024u64  // 8 GB
        )?);

        // CPU: AMD Jaguar x86-64 (8 core, 1.6 GHz)
        // Emulated by the interpreter or by the LLVM JIT
        let cpu = Arc::new(RwLock::new(Cpu::new(
            config.cpu_threads,
            config.enable_jit,
            Arc::clone(&memory),
        )?));

        // Resolution planning happens before the GPU starts so the renderer is
        // configured for the size the plan chose.
        let performance = PerformanceManager::new(config.output_size, config.performance.clone());
        log_plan(&performance);

        // GPU: AMD GCN (Radeon HD 7850 based)
        // Shaders are translated from GCN bytecode to SPIR-V/Vulkan
        let gpu = Arc::new(RwLock::new(Gpu::new(
            config.video_backend,
            config.shader_cache_path.clone(),
            Arc::clone(&memory),
            performance.plan().clone(),
        )?));

        // Kernel: Orbis OS syscall HLE
        // IMPORTANT: independent implementation, not a copy of Orbis OS
        let kernel = Arc::new(Kernel::new(
            Arc::clone(&memory),
            Arc::clone(&cpu),
        )?);

        // Preload: the budget comes from the settings, or from installed RAM
        // when the settings say "auto".
        let budget = match config.preload.budget_mb {
            0 => preload::Budget::from_ram(crate::perf::HardwareProfile::detect().ram_mb.max(1) * 1024 * 1024),
            megabytes => preload::Budget::from_megabytes(megabytes),
        };
        let preload_cache = Arc::new(preload::AssetCache::new(budget));
        let preload_progress = Arc::new(preload::Progress::new());

        // Audio
        let audio = Arc::new(AudioSystem::new()?);
        
        // Input (controller, keyboard)
        let input = Arc::new(InputSystem::new()?);

        // HLE functions need guest memory to be useful: malloc, memset and
        // scePadReadState all touch it.
        let hle = crate::hle::HleRegistry::new();
        let hle_context = crate::hle::HleContext::new(Arc::clone(&memory))?;

        info!("Emulator initialised ({} HLE functions)", hle.len());

        Ok(Self {
            config,
            state: Arc::new(RwLock::new(EmulatorState::Idle)),
            cpu,
            gpu,
            memory,
            kernel,
            audio,
            input,
            performance,
            preload_cache,
            preload_progress,
            preload_report: None,
            hle,
            hle_context,
        })
    }

    /// Hardware profile and rendering plan in use.
    pub fn performance(&self) -> &PerformanceManager {
        &self.performance
    }

    /// HLE registry and the guest-memory context its functions need.
    pub fn hle(&self) -> (&crate::hle::HleRegistry, &crate::hle::HleContext) {
        (&self.hle, &self.hle_context)
    }

    /// Calls an HLE function by name, as the imported-function stub would.
    pub fn call_hle(&self, name: &str, args: &[u64]) -> Result<u64> {
        self.hle.call(&self.hle_context, name, args)
    }

    /// Publishes controller state for `scePadReadState` to pick up.
    pub fn set_pad(&self, state: crate::hle::PadState) {
        self.hle_context.set_pad(state);
    }

    /// Applies new performance settings, resizing the render target to match.
    pub fn set_performance(&mut self, settings: PerformanceSettings) -> Result<()> {
        self.performance.set_settings(settings);
        self.gpu
            .write()
            .configure_performance(self.performance.plan().clone())?;
        log_plan(&self.performance);
        Ok(())
    }

    /// Starts the emulator
    pub fn run(&mut self) -> Result<()> {
        if let Some(ref path) = self.config.game_path.clone() {
            self.load_game(path.clone())?;
        }
        
        *self.state.write() = EmulatorState::Running;
        self.main_loop()
    }

    /// Loads a game (homebrew ELF or decrypted PKG)
    /// Progress of the preload pass, for the loading screen.
    pub fn preload_progress(&self) -> Arc<preload::Progress> {
        Arc::clone(&self.preload_progress)
    }

    /// What the last preload pass read, if one ran.
    pub fn preload_report(&self) -> Option<&preload::Report> {
        self.preload_report.as_ref()
    }

    /// The asset cache the VFS reads from.
    pub fn preload_cache(&self) -> &Arc<preload::AssetCache> {
        &self.preload_cache
    }

    /// Loads a game (homebrew ELF or decrypted PKG)
    pub fn load_game(&mut self, path: PathBuf) -> Result<()> {
        info!("Loading: {:?}", path);

        let loader = GameLoader::new(
            Arc::clone(&self.memory),
            Arc::clone(&self.kernel),
        );

        let entry_point = loader.load(&path)?;
        self.cpu.write().set_entry_point(entry_point);
        info!("Game loaded. Entry point: {:#x}", entry_point);

        self.mount_and_preload(&path)
    }

    /// Mounts the game on `/app0` and reads its assets into memory before the
    /// guest starts.
    ///
    /// This runs between "the entry point is known" and "the CPU starts", which
    /// is exactly the window the loading screen exists for.
    fn mount_and_preload(&mut self, path: &Path) -> Result<()> {
        let content = content_root(path);
        self.kernel.mount("/app0", content.clone());
        self.kernel.attach_asset_cache(Arc::clone(&self.preload_cache));
        self.preload_cache.clear();

        if !self.config.preload.enabled {
            info!("Preload disabled: assets will be read on first use");
            return Ok(());
        }

        self.preload_progress.reset_cancel();
        let budget = self.preload_cache.budget();
        let report = preload::preload(&content, budget, &self.preload_cache, &self.preload_progress);

        if report.cancelled {
            info!("Preload cancelled after {} files", report.files);
        } else if report.files == 0 {
            info!("Preload: nothing to read in {}", content.display());
        } else {
            info!(
                "Preload: {} files, {:.1} MiB in {:.0} ms ({:.0} MiB/s), {} skipped, {} unreadable",
                report.files,
                report.bytes as f64 / (1024.0 * 1024.0),
                report.duration.as_secs_f64() * 1000.0,
                report.throughput_mib(),
                report.skipped,
                report.failures.len()
            );
        }
        for (failed, reason) in report.failures.iter().take(5) {
            warn!("Preload could not read {}: {reason}", failed.display());
        }

        self.preload_report = Some(report);
        Ok(())
    }

    /// Main emulator loop
    fn main_loop(&mut self) -> Result<()> {
        info!("Main loop started");
        
        loop {
            let state = *self.state.read();
            match state {
                EmulatorState::Running => {
                    let frame_start = std::time::Instant::now();

                    // Run CPU cycles
                    self.cpu.write().step(1000)?;

                    // Update the GPU (rendering)
                    if self.gpu.read().needs_present() {
                        self.gpu.write().present()?;
                    }

                    // Process input
                    if self.input.poll_quit() {
                        break;
                    }

                    // The guest called exit(): shut down in order.
                    if let Some(code) = self.kernel.exit_code() {
                        info!("Guest exited with code {}", code);
                        *self.state.write() = EmulatorState::Stopped;
                        break;
                    }

                    let frame_ms = frame_start.elapsed().as_secs_f32() * 1000.0;
                    if let Some(settings) = self.performance.observe_frame(frame_ms) {
                        info!(
                            "Dynamic resolution: render scale now {:.0}%",
                            settings.render_scale * 100.0
                        );
                        let plan = self.performance.plan().clone();
                        self.gpu.write().configure_performance(plan)?;
                    }

                    // Pace the loop to the frame budget instead of spinning.
                    let spent = frame_start.elapsed().as_secs_f32() * 1000.0;
                    let budget = self.performance.frame_budget_ms();
                    if budget > spent {
                        std::thread::sleep(std::time::Duration::from_secs_f32(
                            (budget - spent) / 1000.0,
                        ));
                    }
                }
                EmulatorState::Paused => {
                    std::thread::sleep(std::time::Duration::from_millis(16));
                }
                EmulatorState::Stopped | EmulatorState::Error => break,
                EmulatorState::Idle => {
                    std::thread::sleep(std::time::Duration::from_millis(100));
                }
            }
        }
        
        info!("Emulator stopped");
        Ok(())
    }

    pub fn pause(&mut self) {
        *self.state.write() = EmulatorState::Paused;
    }

    pub fn resume(&mut self) {
        *self.state.write() = EmulatorState::Running;
    }

    pub fn stop(&mut self) {
        *self.state.write() = EmulatorState::Stopped;
    }

    pub fn state(&self) -> EmulatorState {
        *self.state.read()
    }

    /// Handle the UI uses to pause and stop the emulator.
    ///
    /// The thread that runs the emulator owns it, so the UI must not lock the
    /// emulator itself: it would block until the session ends. Pausing and
    /// stopping only need the state, and this shares it.
    pub fn state_handle(&self) -> Arc<RwLock<EmulatorState>> {
        Arc::clone(&self.state)
    }
}

fn log_plan(performance: &PerformanceManager) {
    let plan = performance.plan();

    info!("Host: {}", performance.profile().summary());
    info!(
        "Rendering plan: {} ({}, target {})",
        plan.describe(),
        plan.tier.label(),
        if plan.settings.target_fps == 0 {
            "unlimited".to_string()
        } else {
            format!("{} fps", plan.settings.target_fps)
        }
    );

    for note in &plan.notes {
        info!("  {note}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::sync::atomic::{AtomicU32, Ordering};

    fn scratch_dir() -> PathBuf {
        static COUNTER: AtomicU32 = AtomicU32::new(0);
        let dir = std::env::temp_dir().join(format!(
            "pc4-core-test-{}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn a_directory_is_its_own_content_root() {
        let dir = scratch_dir();
        assert_eq!(content_root(&dir), dir);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_executable_roots_at_its_folder() {
        assert_eq!(
            content_root(Path::new("/games/demo/eboot.bin")),
            PathBuf::from("/games/demo")
        );
    }

    #[test]
    fn a_package_roots_at_its_extraction_folder() {
        assert_eq!(
            content_root(Path::new("/games/demo.pkg")),
            PathBuf::from("/games/demo.extracted")
        );
        assert_eq!(
            content_root(Path::new("/games/demo.PKG")),
            PathBuf::from("/games/demo.extracted")
        );
    }

    #[test]
    fn a_relative_path_without_a_parent_roots_at_the_current_directory() {
        assert_eq!(content_root(Path::new("game.elf")), PathBuf::from(""));
    }
}
