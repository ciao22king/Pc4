//! GPU Emulation - AMD GCN (Graphics Core Next)
//! 
//! The PS4 uses an AMD GPU roughly equivalent to a Radeon HD 7850 (GCN 1.1).
//! Emulation strategy:
//! 1. Shaders: GCN bytecode -> SPIR-V -> Vulkan
//! 2. Command buffers: PM4 packets -> Vulkan calls
//! 3. Display: GBM/DRM output

use anyhow::Result;
use tracing::{info, debug};
use std::sync::Arc;
use std::path::PathBuf;

use crate::memory::MemorySystem;

pub mod vulkan;
pub mod shader;
pub mod command_processor;

use crate::VideoBackend;

/// Pixel format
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

/// Main GPU
pub struct Gpu {
    backend: Box<dyn GpuBackend>,
    memory: Arc<MemorySystem>,
    
    /// Current render target
    current_rt: Option<RenderTarget>,
    
    /// Current frame
    frame_count: u64,
    
    /// Set when the frame is ready to be presented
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

    /// Processes a GPU command (PM4 packet)
    pub fn submit_command(&mut self, cmd_data: &[u32]) -> Result<()> {
        debug!("GPU cmd: {} dwords", cmd_data.len());
        self.backend.submit_command(cmd_data)?;
        self.needs_present = true;
        Ok(())
    }

    /// Presents the current frame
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

/// Trait implemented by GPU backends
pub trait GpuBackend: Send + Sync {
    fn submit_command(&mut self, cmd: &[u32]) -> Result<()>;
    fn present(&mut self) -> Result<()>;
    fn get_name(&self) -> &str;
}

/// Null backend, used for testing
pub struct NullBackend;

impl GpuBackend for NullBackend {
    fn submit_command(&mut self, _cmd: &[u32]) -> Result<()> { Ok(()) }
    fn present(&mut self) -> Result<()> { Ok(()) }
    fn get_name(&self) -> &str { "Null" }
}
