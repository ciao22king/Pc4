//! GPU Emulation - AMD GCN (Graphics Core Next)
//! 
//! La PS4 usa una GPU AMD equivalente a Radeon HD 7850 (GCN 1.1).
//! Strategie di emulazione:
//! 1. Shader: GCN bytecode -> SPIR-V -> Vulkan
//! 2. Command Buffer: PM4 packets -> chiamate Vulkan
//! 3. Display: GBM/DRM output

use anyhow::Result;
use tracing::{info, debug};
use std::sync::Arc;
use std::path::PathBuf;

use crate::memory::MemorySystem;
use crate::EmulatorConfig;

pub mod vulkan;
pub mod shader;
pub mod command_processor;

use crate::VideoBackend;

/// Formato pixel
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PixelFormat {
    Rgba8Unorm,
    Bgra8Unorm,
    R8G8B8A8Srgb,
    B8G8R8A8Srgb,
    Rgba16Float,
    Rgba32Float,
    D32Float,
    D24S8,
}

/// Render target
pub struct RenderTarget {
    pub width: u32,
    pub height: u32,
    pub format: PixelFormat,
    pub base_addr: u64,  // Indirizzo GPU memory
}

/// GPU principale
pub struct Gpu {
    backend: Box<dyn GpuBackend>,
    memory: Arc<MemorySystem>,
    
    /// Render target corrente
    current_rt: Option<RenderTarget>,
    
    /// Frame corrente
    frame_count: u64,
    
    /// Flag: ha un frame da presentare
    needs_present: bool,
}

impl Gpu {
    pub fn new(
        backend_type: VideoBackend,
        shader_cache: PathBuf,
        memory: Arc<MemorySystem>,
    ) -> Result<Self> {
        info!("🎨 GPU: inizializzazione backend {:?}", backend_type);
        
        let backend: Box<dyn GpuBackend> = match backend_type {
            VideoBackend::Vulkan => {
                Box::new(vulkan::VulkanBackend::new(shader_cache)?)
            }
            VideoBackend::OpenGL => {
                // TODO: OpenGL backend
                Box::new(NullBackend)
            }
            VideoBackend::Null => Box::new(NullBackend),
        };
        
        info!("✅ GPU backend pronto");
        
        Ok(Self {
            backend,
            memory,
            current_rt: None,
            frame_count: 0,
            needs_present: false,
        })
    }

    /// Processa comando GPU (PM4 packet)
    pub fn submit_command(&mut self, cmd_data: &[u32]) -> Result<()> {
        debug!("GPU cmd: {} dwords", cmd_data.len());
        self.backend.submit_command(cmd_data)?;
        self.needs_present = true;
        Ok(())
    }

    /// Presenta il frame corrente
    pub fn present(&mut self) -> Result<()> {
        self.backend.present()?;
        self.frame_count += 1;
        self.needs_present = false;
        debug!("GPU: frame {} presentato", self.frame_count);
        Ok(())
    }

    pub fn needs_present(&self) -> bool { self.needs_present }
    pub fn frame_count(&self) -> u64 { self.frame_count }
}

/// Trait per backend GPU
pub trait GpuBackend: Send {
    fn submit_command(&mut self, cmd: &[u32]) -> Result<()>;
    fn present(&mut self) -> Result<()>;
    fn get_name(&self) -> &str;
}

/// Backend nullo (per testing)
pub struct NullBackend;

impl GpuBackend for NullBackend {
    fn submit_command(&mut self, _cmd: &[u32]) -> Result<()> { Ok(()) }
    fn present(&mut self) -> Result<()> { Ok(()) }
    fn get_name(&self) -> &str { "Null" }
}
