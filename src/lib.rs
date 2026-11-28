//! Pc4 Core Library
//! 
//! Libreria principale dell'emulatore PS4.
//! Nessun codice Sony, implementazione HLE indipendente.

pub mod cpu;
pub mod gpu;
pub mod memory;
pub mod kernel;
pub mod audio;
pub mod input;
pub mod loader;
pub mod hle;
pub mod utils;
pub mod ui;

use anyhow::Result;
use std::path::PathBuf;
use tracing::info;
use parking_lot::RwLock;
use std::sync::Arc;

use cpu::Cpu;
use gpu::Gpu;
use memory::MemorySystem;
use kernel::Kernel;
use audio::AudioSystem;
use input::InputSystem;
use loader::GameLoader;

/// Backend video supportati
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum VideoBackend {
    Vulkan,   // Preferito - migliori performance
    OpenGL,   // Fallback
    Null,     // Testing/headless
}

impl Default for VideoBackend {
    fn default() -> Self { VideoBackend::Vulkan }
}

/// Configurazione principale dell'emulatore
#[derive(Debug, Clone)]
pub struct EmulatorConfig {
    pub game_path: Option<PathBuf>,
    pub video_backend: VideoBackend,
    pub fullscreen: bool,
    pub enable_jit: bool,
    pub cpu_threads: usize,
    pub shader_cache_path: PathBuf,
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
        }
    }
}

/// Stato dell'emulatore
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum EmulatorState {
    Idle,
    Running,
    Paused,
    Stopped,
    Error,
}

/// Emulatore PS4 principale
pub struct Emulator {
    config: EmulatorConfig,
    state: Arc<RwLock<EmulatorState>>,
    
    // Sottosistemi
    cpu: Arc<RwLock<Cpu>>,
    gpu: Arc<RwLock<Gpu>>,
    memory: Arc<MemorySystem>,
    kernel: Arc<Kernel>,
    audio: Arc<AudioSystem>,
    input: Arc<InputSystem>,
}

impl Emulator {
    /// Crea un nuovo emulatore
    pub fn new(config: EmulatorConfig) -> Result<Self> {
        info!("🔧 Inizializzazione Pc4...");
        
        // Alloca memoria virtuale PS4 (8 GB user space)
        // PS4 ha 8GB GDDR5 condivisa CPU+GPU
        let memory = Arc::new(MemorySystem::new(
            8 * 1024 * 1024 * 1024u64  // 8 GB
        )?);

        // CPU: AMD Jaguar x86-64 (8 core, 1.6 GHz)
        // Emulata tramite interpreter o JIT LLVM
        let cpu = Arc::new(RwLock::new(Cpu::new(
            config.cpu_threads,
            config.enable_jit,
            Arc::clone(&memory),
        )?));

        // GPU: AMD GCN (Radeon HD 7850 based)
        // Shader tradotti da GCN bytecode a SPIR-V/Vulkan
        let gpu = Arc::new(RwLock::new(Gpu::new(
            config.video_backend,
            config.shader_cache_path.clone(),
            Arc::clone(&memory),
        )?));

        // Kernel: Orbis OS syscall HLE
        // IMPORTANTE: Implementazione indipendente, NON copia di Orbis OS
        let kernel = Arc::new(Kernel::new(
            Arc::clone(&memory),
            Arc::clone(&cpu),
        )?);

        // Audio
        let audio = Arc::new(AudioSystem::new()?);
        
        // Input (controller, keyboard)
        let input = Arc::new(InputSystem::new()?);

        info!("✅ Emulatore inizializzato con successo");

        Ok(Self {
            config,
            state: Arc::new(RwLock::new(EmulatorState::Idle)),
            cpu,
            gpu,
            memory,
            kernel,
            audio,
            input,
        })
    }

    /// Avvia l'emulatore
    pub fn run(&mut self) -> Result<()> {
        if let Some(ref path) = self.config.game_path.clone() {
            self.load_game(path.clone())?;
        }
        
        *self.state.write() = EmulatorState::Running;
        self.main_loop()
    }

    /// Carica un gioco (ELF homebrew o PKG decriptato)
    pub fn load_game(&mut self, path: PathBuf) -> Result<()> {
        info!("📀 Caricamento: {:?}", path);
        
        let loader = GameLoader::new(
            Arc::clone(&self.memory),
            Arc::clone(&self.kernel),
        );
        
        let entry_point = loader.load(&path)?;
        self.cpu.write().set_entry_point(entry_point);
        
        info!("✅ Gioco caricato. Entry point: {:#x}", entry_point);
        Ok(())
    }

    /// Loop principale dell'emulatore
    fn main_loop(&mut self) -> Result<()> {
        info!("▶️  Avvio loop principale...");
        
        loop {
            let state = *self.state.read();
            match state {
                EmulatorState::Running => {
                    // Esegui cicli CPU
                    self.cpu.write().step(1000)?;
                    
                    // Aggiorna GPU (rendering)
                    if self.gpu.read().needs_present() {
                        self.gpu.write().present()?;
                    }
                    
                    // Processa input
                    if self.input.poll_quit() {
                        break;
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
        
        info!("⏹️  Emulatore fermato");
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
}
