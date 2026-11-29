//! GPU Emulation - AMD GCN (Graphics Core Next)
//! 
//! The PS4 uses an AMD GPU roughly equivalent to a Radeon HD 7850 (GCN 1.1).
//! Emulation strategy:
//! 1. Shaders: GCN bytecode -> SPIR-V -> Vulkan
//! 2. Command buffers: PM4 packets -> Vulkan calls
//! 3. Display: GBM/DRM output

use anyhow::Result;
use tracing::{info, debug, warn};
use std::sync::Arc;
use std::path::PathBuf;

use crate::memory::MemorySystem;
use crate::perf::{Frame, PerformancePlan, Upscaler};

pub mod vulkan;
pub mod gcn;
pub mod shader;
pub mod command_processor;
pub mod pm4;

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
    pub base_addr: u64,  // GPU memory address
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

    /// Resolution and upscaling decided by the performance planner
    plan: PerformancePlan,

    /// Set when the plan asks for a scaled presentation
    upscaler: Option<Upscaler>,

    /// Destination buffer for the scaled frame
    staging: Frame,

    /// How many frames went through the upscaler
    upscaled_frames: u64,
}

impl Gpu {
    pub fn new(
        backend_type: VideoBackend,
        shader_cache: PathBuf,
        memory: Arc<MemorySystem>,
        plan: PerformancePlan,
    ) -> Result<Self> {
        info!("GPU: initialising the {:?} backend", backend_type);
        
        let (render, output) = plan_targets(&plan);
        let backend: Box<dyn GpuBackend> = match backend_type {
            VideoBackend::Vulkan => {
                match vulkan::VulkanBackend::new(
                    shader_cache,
                    render,
                    output,
                    plan.settings.filter != crate::perf::Filter::Nearest,
                    Some(Arc::clone(&memory)),
                ) {
                    Ok(backend) => Box::new(backend),
                    // A machine without a Vulkan driver still gets a running
                    // emulator; the log says why nothing is drawn.
                    Err(error) => {
                        warn!("Vulkan is unavailable, falling back to the null GPU: {error:#}");
                        Box::new(NullBackend)
                    }
                }
            }
            VideoBackend::OpenGL => {
                warn!("the OpenGL backend is not implemented; using the null GPU");
                Box::new(NullBackend)
            }
            VideoBackend::Null => Box::new(NullBackend),
        };
        

        let mut gpu = Self {
            backend,
            memory,
            current_rt: None,
            frame_count: 0,
            needs_present: false,
            plan: PerformancePlan::resolve(
                &crate::perf::HardwareProfile::default(),
                (1920, 1080),
                &crate::perf::PerformanceSettings::default(),
            ),
            upscaler: None,
            staging: Frame::new(1, 1),
            upscaled_frames: 0,
        };
        gpu.configure_performance(plan)?;
        info!("GPU backend ready: {}", gpu.device_summary());

        Ok(gpu)
    }

    /// Applies a rendering plan: sizes the staging buffer and builds the
    /// upscaler, or drops it when the plan renders at native resolution.
    pub fn configure_performance(&mut self, plan: PerformancePlan) -> Result<()> {
        let (render, output) = plan_targets(&plan);
        self.backend.configure(
            render,
            output,
            plan.settings.filter != crate::perf::Filter::Nearest,
        )?;

        self.upscaler = if plan.is_scaling() {
            Some(Upscaler::new(
                plan.settings.filter,
                plan.settings.sharpness,
                plan.render,
                plan.output,
            )?)
        } else {
            None
        };

        self.staging = if plan.is_scaling() {
            Frame::new(plan.output.0, plan.output.1)
        } else {
            Frame::new(1, 1)
        };

        info!("GPU presentation: {}", plan.describe());
        self.plan = plan;
        Ok(())
    }

    /// Size the renderer should draw into for the current plan.
    pub fn render_size(&self) -> (u32, u32) {
        self.plan.render
    }

    pub fn upscaled_frames(&self) -> u64 {
        self.upscaled_frames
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
        debug!("GPU: presented frame {}", self.frame_count);
        Ok(())
    }

    /// Presents a finished frame, scaling it to the display size when the plan
    /// renders below native resolution.
    pub fn present_frame(&mut self, mut frame: Frame) -> Result<()> {
        let started = std::time::Instant::now();

        if let Some(upscaler) = self.upscaler.as_mut() {
            if frame.size() != self.plan.output {
                if !upscaler.matches(frame.size(), self.plan.output) {
                    // The renderer changed size behind our back; rebuild rather
                    // than present a frame the weights do not describe.
                    *upscaler = Upscaler::new(
                        self.plan.settings.filter,
                        self.plan.settings.sharpness,
                        frame.size(),
                        self.plan.output,
                    )?;
                }
                upscaler.run(&frame, &mut self.staging)?;
                std::mem::swap(&mut frame, &mut self.staging);
                self.upscaled_frames += 1;
            }
        }

        self.backend.present_frame(&frame)?;
        self.frame_count += 1;
        self.needs_present = false;

        debug!(
            "GPU: presented frame {} at {}x{} in {:.2} ms",
            self.frame_count,
            frame.width,
            frame.height,
            started.elapsed().as_secs_f64() * 1000.0
        );
        Ok(())
    }

    pub fn needs_present(&self) -> bool { self.needs_present }
    pub fn frame_count(&self) -> u64 { self.frame_count }

    /// The last frame the GPU rendered, when the backend keeps one.
    pub fn last_frame(&self) -> Option<&Frame> {
        self.backend.last_frame()
    }

    /// Human readable description of the device the backend runs on.
    pub fn device_summary(&self) -> String {
        match self.backend.device_report() {
            Some(report) => format!("{} ({})", report.device_name, report.api_version_string()),
            None => self.backend.get_name().to_string(),
        }
    }
}

fn plan_targets(plan: &PerformancePlan) -> ((u32, u32), (u32, u32)) {
    (plan.render, plan.output)
}

/// Trait implemented by GPU backends
pub trait GpuBackend: Send + Sync {
    fn submit_command(&mut self, cmd: &[u32]) -> Result<()>;
    fn present(&mut self) -> Result<()>;

    /// Applies a new rendering plan. Backends without targets ignore it.
    fn configure(&mut self, _render: (u32, u32), _output: (u32, u32), _linear: bool) -> Result<()> {
        Ok(())
    }

    /// The last frame the backend rendered, when it keeps one.
    fn last_frame(&self) -> Option<&Frame> {
        None
    }

    /// Device description, printed by `--gpu-info`.
    fn device_report(&self) -> Option<&vulkan::DeviceReport> {
        None
    }

    /// Presents a finished frame. Backends that cannot upload frames yet fall
    /// back to [`GpuBackend::present`].
    fn present_frame(&mut self, _frame: &Frame) -> Result<()> {
        self.present()
    }

    fn get_name(&self) -> &str;
}

/// Null backend, used for testing
pub struct NullBackend;

impl GpuBackend for NullBackend {
    fn submit_command(&mut self, _cmd: &[u32]) -> Result<()> { Ok(()) }
    fn present(&mut self) -> Result<()> { Ok(()) }
    fn get_name(&self) -> &str { "Null" }
}
