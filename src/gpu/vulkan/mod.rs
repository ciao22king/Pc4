//! The Vulkan backend.
//!
//! A real instance, device and graphics pipeline are created at start-up; PM4
//! packets update the pipeline state and become real `vkCmdDraw*` calls, and
//! every presented frame is rendered and copied back by the GPU. When the
//! loader, a device or a queue is missing the constructor fails, and [`crate::gpu::Gpu`]
//! reports it and falls back instead of pretending to render.

mod context;
mod renderer;
mod resources;

pub use context::DeviceReport;
pub use renderer::{DrawBatch, Vertex, SURFACE_FORMAT};

use anyhow::{anyhow, Context as _, Result};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;
use tracing::{debug, info, warn};

use crate::gpu::pm4::{self, Draw, IndexType, Packet};
use crate::gpu::GpuBackend;
use crate::memory::MemorySystem;
use crate::perf::Frame;

use self::context::Context;
use self::renderer::Renderer;

/// Bytes the vertex fetcher reads per vertex: position xyzw and colour rgba.
const VERTEX_BYTES: usize = 32;

/// A vertex buffer bound for the guest draws that follow.
#[derive(Debug, Clone, Copy)]
struct VertexBinding {
    base: u64,
    stride: u32,
}

/// PM4 state the backend keeps between packets.
struct CommandState {
    index_type: IndexType,
    instances: u32,
    context_registers: BTreeMap<u32, u32>,
    shader_registers: BTreeMap<u32, u32>,
    unknown_opcodes: BTreeMap<u8, u64>,
}

impl CommandState {
    fn new() -> Self {
        Self {
            index_type: IndexType::U32,
            instances: 1,
            context_registers: BTreeMap::new(),
            shader_registers: BTreeMap::new(),
            unknown_opcodes: BTreeMap::new(),
        }
    }
}

/// Counters for the log line and for `--gpu-info`.
#[derive(Debug, Clone, Copy, Default)]
pub struct Counters {
    pub packets: u64,
    pub draws: u64,
    pub skipped_draws: u64,
    pub events: u64,
    pub frames: u64,
}

/// The GPU is alive and the rendering path produced the expected pixels.
#[derive(Debug, Clone)]
pub struct SelfTestReport {
    pub device: String,
    pub api_version: String,
    pub upload_pixels: [[u8; 4]; 2],
    pub draw_coverage: (u32, u32),
    pub frames: u64,
}

impl SelfTestReport {
    pub fn summary(&self) -> String {
        format!(
            "{} (Vulkan {}) | upload {} / {} | guest draw left {}px right {}px | {} frames",
            self.device,
            self.api_version,
            describe(self.upload_pixels[0]),
            describe(self.upload_pixels[1]),
            self.draw_coverage.0,
            self.draw_coverage.1,
            self.frames
        )
    }
}

fn describe(pixel: [u8; 4]) -> String {
    format!("{:02x}{:02x}{:02x}{:02x}", pixel[0], pixel[1], pixel[2], pixel[3])
}

/// Vulkan backend used by [`crate::gpu::Gpu`].
pub struct VulkanBackend {
    shader_cache_path: PathBuf,
    ctx: Arc<Context>,
    renderer: Option<Renderer>,
    render_size: (u32, u32),
    output_size: (u32, u32),
    linear_filter: bool,
    memory: Option<Arc<MemorySystem>>,
    pending: Vec<DrawBatch>,
    vertex_binding: Option<VertexBinding>,
    state: CommandState,
    counters: Counters,
    last_frame: Option<Frame>,
}

/// Opens a device and reports what it is, without creating the pipelines.
/// Used by `--gpu-info`.
pub fn probe() -> Result<DeviceReport> {
    let ctx = Context::new("Pc4")?;
    Ok(ctx.report.clone())
}

impl VulkanBackend {
    /// Opens Vulkan and prepares the presentation pipeline.
    pub fn new(
        shader_cache_path: PathBuf,
        render_size: (u32, u32),
        output_size: (u32, u32),
        linear_filter: bool,
        memory: Option<Arc<MemorySystem>>,
    ) -> Result<Self> {
        if !shader_cache_path.exists() {
            std::fs::create_dir_all(&shader_cache_path).with_context(|| {
                format!("cannot create the shader cache {}", shader_cache_path.display())
            })?;
        }

        let ctx = Context::new("Pc4")?;
        info!("Vulkan device: {}", ctx.report.device_name);
        debug!("{}", ctx.report);

        let renderer = Renderer::new(
            &ctx,
            render_size,
            output_size,
            linear_filter,
            Some(&shader_cache_path),
        )?;

        Ok(Self {
            shader_cache_path,
            ctx,
            renderer: Some(renderer),
            render_size,
            output_size,
            linear_filter,
            memory,
            pending: Vec::new(),
            vertex_binding: None,
            state: CommandState::new(),
            counters: Counters::default(),
            last_frame: None,
        })
    }

    /// Report describing the device this backend runs on.
    pub fn report(&self) -> &DeviceReport {
        &self.ctx.report
    }

    /// The most recent frame the GPU rendered and the backend read back.
    pub fn last_frame(&self) -> Option<&Frame> {
        self.last_frame.as_ref()
    }

    pub fn counters(&self) -> Counters {
        self.counters
    }

    pub fn shader_cache_path(&self) -> &PathBuf {
        &self.shader_cache_path
    }

    /// Registers the vertex buffer the following guest draws read vertices
    /// from. Until the GCN vertex-descriptor decoding lands the command
    /// processor has to supply base and stride explicitly.
    pub fn bind_vertex_buffer(&mut self, base: u64, stride: u32) -> Result<()> {
        if stride < VERTEX_BYTES as u32 {
            return Err(anyhow!(
                "vertex stride {stride} is smaller than the {VERTEX_BYTES} byte vertex format"
            ));
        }
        self.vertex_binding = Some(VertexBinding { base, stride });
        Ok(())
    }

    /// Runs a draw and a presentation entirely on the GPU and checks the
    /// pixels that come back. Used by `--gpu-selftest` and by the CI check.
    pub fn selftest(&mut self) -> Result<SelfTestReport> {
        let (width, height) = self.output_size;
        let mut frame = Frame::new(width, height);
        for y in 0..height {
            let color = if y < height / 2 {
                [255, 0, 0, 255]
            } else {
                [0, 0, 255, 255]
            };
            for x in 0..width {
                let offset = (y as usize * width as usize + x as usize) * 4;
                frame.data[offset..offset + 4].copy_from_slice(&color);
            }
        }

        let presented = self
            .renderer
            .as_mut()
            .ok_or_else(|| anyhow!("the renderer is gone"))?
            .present_uploaded(&frame)?;

        let top = presented.pixel(0, 0);
        let bottom = presented.pixel(0, height - 1);
        if top != [255, 0, 0, 255] {
            return Err(anyhow!(
                "the presentation pipeline returned {top:?} for the red row, expected \
                 [255, 0, 0, 255]"
            ));
        }
        if bottom != [0, 0, 255, 255] {
            return Err(anyhow!(
                "the presentation pipeline returned {bottom:?} for the blue row, expected \
                 [0, 0, 255, 255], so the frame is flipped"
            ));
        }

        // Guest path: one triangle over the left half, drawn from a vertex
        // buffer in guest memory through a real vkCmdDrawIndexed.
        let memory = self
            .memory
            .clone()
            .ok_or_else(|| anyhow!("the GPU self-test needs guest memory"))?;
        let base = 0x0080_0000u64;
        memory.mmap(
            base,
            4096,
            crate::memory::MemoryProtection::READ_WRITE,
            "gpu-selftest-vertices",
        )?;
        let vertices = [
            Vertex::new(-1.0, -1.0, [1.0, 1.0, 1.0, 1.0]),
            Vertex::new(0.0, -1.0, [1.0, 1.0, 1.0, 1.0]),
            Vertex::new(-1.0, 1.0, [1.0, 1.0, 1.0, 1.0]),
        ];
        let bytes: Vec<u8> = vertices
            .iter()
            .flat_map(|vertex| {
                vertex
                    .position
                    .iter()
                    .chain(vertex.color.iter())
                    .flat_map(|value| value.to_le_bytes())
                    .collect::<Vec<u8>>()
            })
            .collect();
        memory.write_bytes(base, &bytes)?;
        self.bind_vertex_buffer(base, VERTEX_BYTES as u32)?;

        let draw = encode_draw_index_2(0, 2, 3, &[0, 1, 2]);
        self.submit_command(&draw)?;
        self.present()?;

        let rendered = self
            .last_frame
            .clone()
            .ok_or_else(|| anyhow!("the guest draw produced no frame"))?;
        let size = (rendered.width, rendered.height);
        let mut left = 0;
        let mut right = 0;
        for y in 0..size.1 {
            for x in 0..size.0 {
                let pixel = rendered.pixel(x, y);
                if pixel[0] > 200 && pixel[1] > 200 && pixel[2] > 200 {
                    if x < size.0 / 2 {
                        left += 1;
                    } else {
                        right += 1;
                    }
                }
            }
        }
        if left == 0 {
            return Err(anyhow!(
                "the guest draw produced no lit pixels on the left half"
            ));
        }
        if right != 0 {
            return Err(anyhow!(
                "the guest draw lit {right} pixels on the right half, outside the triangle"
            ));
        }

        Ok(SelfTestReport {
            device: self.ctx.report.device_name.clone(),
            api_version: self.ctx.report.api_version_string(),
            upload_pixels: [top, bottom],
            draw_coverage: (left, right),
            frames: self.counters.frames,
        })
    }

    /// Renders whatever the command processor queued.
    fn render_pending(&mut self) -> Result<()> {
        let draws = std::mem::take(&mut self.pending);
        let renderer = self
            .renderer
            .as_mut()
            .ok_or_else(|| anyhow!("the renderer is gone"))?;
        let frame = renderer.present_scene(&draws)?;
        self.counters.frames += 1;
        self.last_frame = Some(frame);
        Ok(())
    }
}

impl GpuBackend for VulkanBackend {
    fn submit_command(&mut self, command: &[u32]) -> Result<()> {
        if command.is_empty() {
            return Ok(());
        }
        let packets = pm4::decode(command);
        self.counters.packets += packets.len() as u64;

        for packet in packets {
            let Packet::Type3 { opcode, payload } = packet else {
                continue;
            };
            match opcode {
                pm4::OP_NOP => {}
                pm4::OP_SET_CONTEXT_REG | pm4::OP_SET_SH_REG | pm4::OP_SET_UCONFIG_REG => {
                    if let Some((base, values)) = pm4::register_writes(payload) {
                        let shadow = if opcode == pm4::OP_SET_SH_REG {
                            &mut self.state.shader_registers
                        } else {
                            &mut self.state.context_registers
                        };
                        for (offset, value) in values.iter().enumerate() {
                            shadow.insert(base.wrapping_add(offset as u32), *value);
                        }
                    }
                }
                pm4::OP_INDEX_TYPE => {
                    if let Some(value) = payload.first() {
                        self.state.index_type = pm4::index_type(*value);
                    }
                }
                pm4::OP_NUM_INSTANCES => {
                    self.state.instances = payload.first().copied().unwrap_or(1).max(1);
                }
                pm4::OP_EVENT_WRITE => {
                    self.counters.events += 1;
                }
                pm4::OP_DRAW_INDEX_AUTO | pm4::OP_DRAW_INDEX_2 => {
                    self.execute(&packet)?;
                    // The instance count applies to the next draw only.
                    self.state.instances = 1;
                }
                other => {
                    *self.state.unknown_opcodes.entry(other).or_insert(0) += 1;
                }
            }
        }
        Ok(())
    }

    fn present(&mut self) -> Result<()> {
        if self.pending.is_empty() {
            return Ok(());
        }
        self.render_pending()
    }

    fn configure(&mut self, render: (u32, u32), output: (u32, u32), linear: bool) -> Result<()> {
        self.render_size = render;
        self.output_size = output;
        self.linear_filter = linear;
        if let Some(renderer) = self.renderer.as_mut() {
            renderer.configure(render, output, linear)?;
        }
        Ok(())
    }

    fn last_frame(&self) -> Option<&Frame> {
        self.last_frame.as_ref()
    }

    fn device_report(&self) -> Option<&DeviceReport> {
        Some(&self.ctx.report)
    }

    fn present_frame(&mut self, frame: &Frame) -> Result<()> {
        let renderer = self
            .renderer
            .as_mut()
            .ok_or_else(|| anyhow!("the renderer is gone"))?;
        let presented = renderer.present_uploaded(frame)?;
        self.counters.frames += 1;
        self.last_frame = Some(presented);
        Ok(())
    }

    fn get_name(&self) -> &str {
        "Vulkan"
    }
}

impl VulkanBackend {
    /// Turns one draw packet into a [`DrawBatch`] and its real Vulkan draw.
    fn execute(&mut self, packet: &Packet<'_>) -> Result<()> {
        let draw = match pm4::draw(packet, self.state.index_type, self.state.instances) {
            Ok(Some(draw)) => draw,
            Ok(None) => return Ok(()),
            Err(error) => {
                self.counters.skipped_draws += 1;
                warn!("skipping a malformed draw packet: {error}");
                return Ok(());
            }
        };

        let binding = match self.vertex_binding {
            Some(binding) => binding,
            None => {
                self.counters.skipped_draws += 1;
                warn!(
                    "draw skipped: no vertex buffer bound (the GCN vertex descriptor decoding \
                     is not implemented yet)"
                );
                return Ok(());
            }
        };
        let memory = match &self.memory {
            Some(memory) => Arc::clone(memory),
            None => {
                self.counters.skipped_draws += 1;
                warn!("draw skipped: the GPU has no guest memory");
                return Ok(());
            }
        };

        let (indices, vertices_needed) = match &draw {
            Draw::Auto { count, .. } => ((0..*count).collect::<Vec<u32>>(), *count as usize),
            Draw::Indexed {
                address,
                indices,
                max_index,
                ..
            } => {
                let mut indices = indices.clone();
                if indices.is_empty() {
                    let width = match self.state.index_type {
                        IndexType::U16 => 2,
                        IndexType::U32 => 4,
                    };
                    let bytes = memory.read_bytes(*address, (*max_index as usize + 1) * width)?;
                    indices = match self.state.index_type {
                        IndexType::U16 => bytes
                            .as_chunks::<2>()
                            .0
                            .iter()
                            .map(|chunk| u16::from_le_bytes(*chunk) as u32)
                            .collect(),
                        IndexType::U32 => bytes
                            .as_chunks::<4>()
                            .0
                            .iter()
                            .map(|chunk| u32::from_le_bytes(*chunk))
                            .collect(),
                    };
                }
                let highest = indices.iter().copied().max().unwrap_or(0);
                (indices, highest as usize + 1)
            }
        };

        let vertex_bytes = fetch_vertices(&memory, binding, vertices_needed)?;
        self.pending.push(DrawBatch {
            vertices: vertex_bytes,
            indices,
            instances: match draw {
                Draw::Auto { instances, .. } | Draw::Indexed { instances, .. } => instances,
            },
        });
        self.counters.draws += 1;
        Ok(())
    }
}

fn fetch_vertices(memory: &MemorySystem, binding: VertexBinding, count: usize) -> Result<Vec<Vertex>> {
    let mut vertices = Vec::with_capacity(count);
    for index in 0..count {
        let address = binding.base + index as u64 * binding.stride as u64;
        let bytes = memory.read_bytes(address, VERTEX_BYTES)?;
        let mut position = [0.0f32; 4];
        let mut color = [0.0f32; 4];
        for (slot, chunk) in bytes[0..16].as_chunks::<4>().0.iter().enumerate() {
            position[slot] = f32::from_le_bytes(*chunk);
        }
        for (slot, chunk) in bytes[16..32].as_chunks::<4>().0.iter().enumerate() {
            color[slot] = f32::from_le_bytes(*chunk);
        }
        vertices.push(Vertex { position, color });
    }
    Ok(vertices)
}

/// Encodes a `DRAW_INDEX_2` packet with its indices inline, the way the command
/// processor emits it. Used by the self-test and by the tests.
pub fn encode_draw_index_2(address: u64, max_index: u32, count: u32, indices: &[u32]) -> Vec<u32> {
    let payload = 4 + indices.len();
    let mut words = vec![
        (3u32 << 30) | (((payload - 1) as u32) << 16) | ((pm4::OP_DRAW_INDEX_2 as u32) << 8),
        address as u32,
        (address >> 32) as u32,
        max_index,
        count,
    ];
    words.extend_from_slice(indices);
    words
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_encoded_draw_round_trips_through_the_decoder() {
        let packet = encode_draw_index_2(0x2000, 5, 6, &[0, 1, 2, 3, 4, 5]);
        let decoded = pm4::decode(&packet);
        assert_eq!(decoded.len(), 1);
        let draw = pm4::draw(&decoded[0], IndexType::U16, 1).unwrap();
        assert!(matches!(
            draw,
            Some(Draw::Indexed {
                address: 0x2000,
                max_index: 5,
                instances: 1,
                ..
            })
        ));
    }

    // The self-test needs a real driver, so it is skipped where none exists.
    #[test]
    fn the_gpu_self_test_draws_and_reads_back() {
        let memory = Arc::new(MemorySystem::new(64 * 1024 * 1024).unwrap());
        let cache = std::env::temp_dir().join(format!("pc4-vk-test-{}", std::process::id()));
        let backend = VulkanBackend::new(cache.clone(), (64, 36), (64, 36), false, Some(memory));
        let mut backend = match backend {
            Ok(backend) => backend,
            Err(error) => {
                eprintln!("skipping the GPU test: {error}");
                return;
            }
        };
        let report = backend.selftest().expect("the GPU self-test failed");
        assert_eq!(report.upload_pixels[0], [255, 0, 0, 255]);
        assert!(report.draw_coverage.0 > 0);
        assert_eq!(report.draw_coverage.1, 0);
        let _ = std::fs::remove_dir_all(cache);
    }
}
