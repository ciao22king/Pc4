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

use crate::gpu::gcn::fetch::FetchProgram;
use crate::gpu::gcn::spirv::Stage;
use crate::gpu::gcn::translate::{
    self, ConstantLoad, PsInput, PS_CONSTANTS, PS_USER_DATA, VS_CONSTANTS, VS_USER_DATA,
};
use crate::gpu::gcn::{resolve_constants, Translated};

use self::context::Context;
use self::renderer::{GuestProgram, Renderer, CONSTANT_DWORDS};

/// Bytes the vertex fetcher reads per vertex: position xyzw and colour rgba.
const VERTEX_BYTES: usize = 32;

// Shader register offsets inside the `SET_SH_REG` window (the PS4 maps them at
// 0x2C00). Each program block is four header dwords followed by its user data.
const SH_PS_PGM_LO: u32 = 0x08;
const SH_PS_PGM_HI: u32 = 0x09;
const SH_PS_USER_DATA: u32 = 0x0c;
const SH_VS_PGM_LO: u32 = 0x38;
const SH_VS_PGM_HI: u32 = 0x39;
const SH_VS_USER_DATA: u32 = 0x3c;
const SH_ES_PGM_LO: u32 = 0x68;
const SH_ES_PGM_HI: u32 = 0x69;
const SH_ES_USER_DATA: u32 = 0x6c;
/// `SPI_PS_INPUT_CNTL_0`, inside the context register window.
const CTX_PS_INPUT_CNTL_0: u32 = 0x191;
/// Longest shader accepted, in dwords.
const MAX_SHADER_DWORDS: usize = 8192;

/// A translated shader pair and everything a draw needs to use it.
struct CachedProgram {
    program: Arc<GuestProgram>,
    fetch: FetchProgram,
    inputs: Vec<u8>,
    attribute_count: u32,
    vs_constants: Vec<ConstantLoad>,
    ps_constants: Vec<ConstantLoad>,
    vs_user_data: Vec<u32>,
    ps_user_data: Vec<u32>,
}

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
    /// Draws that ran through translated guest shaders.
    pub translated_draws: u64,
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
    /// Lit pixels of a draw that went through translated GCN shaders.
    pub shader_coverage: (u32, u32),
    pub frames: u64,
}

impl SelfTestReport {
    pub fn summary(&self) -> String {
        format!(
            "{} (Vulkan {}) | upload {} / {} | guest draw left {}px right {}px | GCN draw left \
             {}px right {}px | {} frames",
            self.device,
            self.api_version,
            describe(self.upload_pixels[0]),
            describe(self.upload_pixels[1]),
            self.draw_coverage.0,
            self.draw_coverage.1,
            self.shader_coverage.0,
            self.shader_coverage.1,
            self.frames
        )
    }
}

fn describe(pixel: [u8; 4]) -> String {
    format!(
        "{:02x}{:02x}{:02x}{:02x}",
        pixel[0], pixel[1], pixel[2], pixel[3]
    )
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
    programs: std::collections::HashMap<u64, Arc<CachedProgram>>,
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
                format!(
                    "cannot create the shader cache {}",
                    shader_cache_path.display()
                )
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
            programs: std::collections::HashMap::new(),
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

        // Second guest path: GCN bytecode translated to SPIR-V on the fly.
        let shader_coverage = self.shader_selftest()?;
        if shader_coverage.0 == 0 {
            return Err(anyhow!("the translated GCN shader produced no lit pixels"));
        }
        if shader_coverage.1 != 0 {
            return Err(anyhow!(
                "the translated GCN shader lit {} pixels outside the triangle",
                shader_coverage.1
            ));
        }

        Ok(SelfTestReport {
            device: self.ctx.report.device_name.clone(),
            api_version: self.ctx.report.api_version_string(),
            upload_pixels: [top, bottom],
            draw_coverage: (left, right),
            shader_coverage,
            frames: self.counters.frames,
        })
    }

    /// Draws a triangle from GCN bytecode: a fetch shader, a vertex shader and
    /// a pixel shader that are decoded, translated to SPIR-V and drawn by the
    /// device. Returns the lit pixels left and right of the middle.
    fn shader_selftest(&mut self) -> Result<(u32, u32)> {
        const BASE: u64 = 0x0081_0000;
        const VS: u64 = BASE + 0x1000;
        const PS: u64 = BASE + 0x1800;
        const ES: u64 = BASE + 0x2000;
        const DESCRIPTORS: u64 = BASE + 0x3000;
        const VERTICES: u64 = BASE + 0x4000;

        let memory = self
            .memory
            .clone()
            .ok_or_else(|| anyhow!("the GPU self-test needs guest memory"))?;
        memory.mmap(
            BASE,
            0x5000,
            crate::memory::MemoryProtection::READ_WRITE,
            "gpu-selftest-shaders",
        )?;

        // Vertex shader: export the fetched attribute as the position.
        let vs = vec![(0x3eu32 << 26) | 0xf | (1 << 11), 0x0302_0100, S_END_PGM];
        // Pixel shader: a flat white.
        let mut ps = Vec::new();
        for dst in 0..4u32 {
            ps.push(
                (0x3fu32 << 25)
                    | (u32::from(crate::gpu::gcn::decode::vop1::MOV_B32) << 9)
                    | (dst << 17)
                    | 242,
            );
        }
        ps.extend_from_slice(&[(0x3eu32 << 26) | 0xf | (1 << 11), 0x0302_0100, S_END_PGM]);
        // Fetch shader: load the descriptor, fetch the vertex, jump to the VS.
        let es = vec![
            (0b11000u32 << 27) | (2 << 22) | (8 << 15) | (2 << 9) | (1 << 8),
            0,
            (0b111000u32 << 26) | (0x03 << 18) | (1 << 13),
            (2 << 16) | (0x80 << 24),
            S_SETPC_B64_S0,
        ];
        for (address, words) in [(VS, &vs), (PS, &ps), (ES, &es)] {
            let bytes: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).collect();
            memory.write_bytes(address, &bytes)?;
        }

        let descriptor = crate::gpu::gcn::fetch::float_descriptor(VERTICES, 16, 4);
        let bytes: Vec<u8> = descriptor
            .iter()
            .flat_map(|word| word.to_le_bytes())
            .collect();
        memory.write_bytes(DESCRIPTORS, &bytes)?;

        let positions: [[f32; 4]; 3] = [
            [-1.0, -1.0, 0.0, 1.0],
            [0.0, -1.0, 0.0, 1.0],
            [-1.0, 1.0, 0.0, 1.0],
        ];
        let bytes: Vec<u8> = positions
            .iter()
            .flat_map(|vertex| vertex.iter().flat_map(|value| value.to_le_bytes()))
            .collect();
        memory.write_bytes(VERTICES, &bytes)?;

        let mut command = Vec::new();
        command.extend(encode_set_sh_reg(SH_PS_PGM_LO, &[(PS >> 8) as u32, 0]));
        command.extend(encode_set_sh_reg(SH_VS_PGM_LO, &[(VS >> 8) as u32, 0]));
        // PGM_RSRC2 of the vertex shader: four user SGPRs.
        command.extend(encode_set_sh_reg(SH_VS_USER_DATA - 1, &[4 << 1]));
        command.extend(encode_set_sh_reg(
            SH_VS_USER_DATA,
            &[0, 0, DESCRIPTORS as u32, 0],
        ));
        command.extend(encode_set_sh_reg(SH_ES_PGM_LO, &[(ES >> 8) as u32, 0]));
        command.extend(encode_set_context_reg(CTX_PS_INPUT_CNTL_0, &[0]));
        command.extend(encode_draw_index_2(0, 2, 3, &[0, 1, 2]));
        self.submit_command(&command)?;
        self.present()?;

        let rendered = self
            .last_frame
            .clone()
            .ok_or_else(|| anyhow!("the shader draw produced no frame"))?;
        let mut left = 0;
        let mut right = 0;
        for y in 0..rendered.height {
            for x in 0..rendered.width {
                let pixel = rendered.pixel(x, y);
                if pixel[0] > 200 && pixel[1] > 200 && pixel[2] > 200 {
                    if x < rendered.width / 2 {
                        left += 1;
                    } else {
                        right += 1;
                    }
                }
            }
        }
        Ok((left, right))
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
        let instances = match draw {
            Draw::Auto { instances, .. } | Draw::Indexed { instances, .. } => instances,
        };

        // Shaders first: they carry their own vertex layout.
        if let Some(batch) = self.translated_draw(&indices, vertices_needed, instances, &memory) {
            self.pending.push(batch);
            self.counters.draws += 1;
            self.counters.translated_draws += 1;
            return Ok(());
        }

        let binding = match self.vertex_binding {
            Some(binding) => binding,
            None => {
                self.counters.skipped_draws += 1;
                debug!("draw skipped: no shader program and no vertex buffer bound");
                return Ok(());
            }
        };
        let vertex_bytes = fetch_vertices(&memory, binding, vertices_needed)?;
        self.pending
            .push(DrawBatch::from_vertices(&vertex_bytes, indices, instances));
        self.counters.draws += 1;
        Ok(())
    }
}

impl VulkanBackend {
    /// Runs the draw through the guest shaders. Returns `None` when the draw
    /// has no translated program, so the caller can fall back.
    fn translated_draw(
        &mut self,
        indices: &[u32],
        vertices_needed: usize,
        instances: u32,
        memory: &Arc<MemorySystem>,
    ) -> Option<DrawBatch> {
        let registers = &self.state.shader_registers;
        let vs_address = shader_address(registers, SH_VS_PGM_LO, SH_VS_PGM_HI)?;
        let ps_address = shader_address(registers, SH_PS_PGM_LO, SH_PS_PGM_HI)?;
        let es_address =
            shader_address(registers, SH_ES_PGM_LO, SH_ES_PGM_HI).unwrap_or(vs_address);

        let key =
            es_address.rotate_left(7) ^ vs_address.rotate_left(29) ^ ps_address.rotate_left(53);
        let cached = match self.programs.get(&key) {
            Some(program) => Arc::clone(program),
            None => {
                let program = match self.build_program(es_address, vs_address, ps_address, memory) {
                    Ok(Some(program)) => Arc::new(program),
                    Ok(None) => return None,
                    Err(error) => {
                        self.counters.skipped_draws += 1;
                        warn!("draw skipped: {error}");
                        return None;
                    }
                };
                self.programs.insert(key, Arc::clone(&program));
                program
            }
        };

        let stride = cached.attribute_count * 16;
        if stride == 0 {
            self.counters.skipped_draws += 1;
            warn!("draw skipped: the vertex shader reads no attributes");
            return None;
        }

        let mut vertices = Vec::with_capacity(vertices_needed * stride as usize);
        for vertex in 0..vertices_needed {
            let mut vgprs = [0u32; 256];
            let result = cached.fetch.run(
                &cached.vs_user_data,
                vertex as u32,
                &mut vgprs,
                |address, length| {
                    memory
                        .read_bytes(address, length)
                        .map_err(|error| error.to_string())
                },
            );
            if let Err(error) = result {
                self.counters.skipped_draws += 1;
                warn!("draw skipped: the vertex fetch program failed: {error}");
                return None;
            }
            for vgpr in &cached.inputs {
                for component in 0..4usize {
                    let value = vgprs[usize::from(*vgpr) + component];
                    vertices.extend_from_slice(&value.to_le_bytes());
                }
            }
        }

        let read = |address: u64, length: usize| {
            memory
                .read_bytes(address, length)
                .map_err(|error| error.to_string())
        };
        let mut constants = vec![0u32; CONSTANT_DWORDS];
        constants[VS_USER_DATA as usize..][..32].copy_from_slice(&cached.vs_user_data[..32]);
        constants[PS_USER_DATA as usize..][..32].copy_from_slice(&cached.ps_user_data[..32]);
        let (vs_words, vs_problems) =
            resolve_constants(&cached.vs_constants, &cached.vs_user_data, read);
        let (ps_words, ps_problems) =
            resolve_constants(&cached.ps_constants, &cached.ps_user_data, read);
        for (message, stage) in vs_problems
            .iter()
            .map(|message| (message, "vertex"))
            .chain(ps_problems.iter().map(|message| (message, "pixel")))
        {
            debug!("{stage} shader constants: {message}");
        }
        let mut copy = |base: u32, words: &[u32]| {
            for (index, value) in words.iter().enumerate() {
                let slot = base as usize + index;
                if slot < CONSTANT_DWORDS {
                    constants[slot] = *value;
                }
            }
        };
        copy(VS_CONSTANTS, &vs_words);
        copy(PS_CONSTANTS, &ps_words);

        Some(DrawBatch {
            vertices,
            vertex_stride: stride,
            attribute_count: cached.attribute_count,
            indices: indices.to_vec(),
            instances,
            program: Some(Arc::clone(&cached.program)),
            constants,
        })
    }

    fn build_program(
        &self,
        es_address: u64,
        vs_address: u64,
        ps_address: u64,
        memory: &MemorySystem,
    ) -> Result<Option<CachedProgram>> {
        let vs_code = shader_code(memory, vs_address)?;
        let ps_code = shader_code(memory, ps_address)?;
        let es_code = if es_address == vs_address {
            vs_code.clone()
        } else {
            shader_code(memory, es_address)?
        };

        let registers = &self.state.shader_registers;
        let vs_user_data = user_data(registers, SH_VS_USER_DATA);
        let ps_user_data = user_data(registers, SH_PS_USER_DATA);
        let ps_inputs = ps_input_map(&self.state.context_registers);

        let vertex: Translated = translate::translate(Stage::Vertex, &vs_code, &[]);
        let pixel = translate::translate(Stage::Fragment, &ps_code, &ps_inputs);
        for message in vertex.unsupported.iter().chain(pixel.unsupported.iter()) {
            warn!("shader at {vs_address:#x}/{ps_address:#x}: {message}");
        }

        let fetch = FetchProgram::parse(&es_code);
        if fetch.fetches.is_empty() && !vertex.inputs.is_empty() {
            return Err(anyhow!(
                "the vertex shader reads {} attribute(s) but no fetch program was found at                  {es_address:#x}",
                vertex.inputs.len()
            ));
        }

        let attribute_count = u32::try_from(vertex.inputs.len()).unwrap_or(0);
        if attribute_count > 16 {
            return Err(anyhow!(
                "the vertex shader reads {attribute_count} attributes, more than the 16 the                  pipeline supports"
            ));
        }

        Ok(Some(CachedProgram {
            program: Arc::new(GuestProgram::new(vertex.spirv, pixel.spirv)),
            fetch,
            inputs: vertex.inputs,
            attribute_count,
            vs_constants: vertex.constants,
            ps_constants: pixel.constants,
            vs_user_data,
            ps_user_data,
        }))
    }
}

/// Reads a shader program, stopping after its terminator.
fn shader_code(memory: &MemorySystem, address: u64) -> Result<Vec<u32>> {
    let mut words = Vec::new();
    let mut offset = 0u64;
    while words.len() < MAX_SHADER_DWORDS {
        let chunk = memory.read_bytes(address + offset, 256)?;
        let mut done = false;
        for bytes in chunk.as_chunks::<4>().0 {
            let word = u32::from_le_bytes(*bytes);
            words.push(word);
            if is_terminator(word) {
                done = true;
                break;
            }
        }
        if done {
            break;
        }
        offset += 256;
    }
    if words.is_empty() {
        return Err(anyhow!("no shader code at {address:#x}"));
    }
    Ok(words)
}

/// `s_endpgm` and the `s_setpc_b64` that ends a fetch shader.
fn is_terminator(word: u32) -> bool {
    if word >> 23 == 0x17f && (word >> 16) & 0x7f == 0x01 {
        return true;
    }
    word >> 23 == 0x17d && (word >> 8) & 0xff == 0x20
}

fn shader_address(
    registers: &std::collections::BTreeMap<u32, u32>,
    lo: u32,
    hi: u32,
) -> Option<u64> {
    let low = *registers.get(&lo)?;
    let high = registers.get(&hi).copied().unwrap_or(0);
    let address = (u64::from(low) << 8) | (u64::from(high & 0xff) << 40);
    (address != 0).then_some(address)
}

/// The 32 user data dwords of a program, sized by `PGM_RSRC2.USER_SGPR`.
fn user_data(registers: &std::collections::BTreeMap<u32, u32>, base: u32) -> Vec<u32> {
    let declared = registers
        .get(&(base - 1))
        .map(|rsrc2| ((rsrc2 >> 1) & 0x1f) as usize)
        .unwrap_or(32);
    // Titles that leave USER_SGPR clear still pass descriptors through s[2:3].
    let count = if declared == 0 {
        32
    } else {
        declared.clamp(4, 32)
    };
    (0..32)
        .map(|index| {
            if index < count {
                registers.get(&(base + index as u32)).copied().unwrap_or(0)
            } else {
                0
            }
        })
        .collect()
}

/// Maps every `SPI_PS_INPUT_CNTL` parameter to the VGPR that carries it.
fn ps_input_map(registers: &std::collections::BTreeMap<u32, u32>) -> Vec<PsInput> {
    let mut map = Vec::new();
    for param in 0..32u8 {
        let Some(value) = registers.get(&(CTX_PS_INPUT_CNTL_0 + u32::from(param))) else {
            continue;
        };
        let offset = (value & 0x1f) as u8;
        for component in 0..4u8 {
            if offset + component >= 250 {
                continue;
            }
            map.push(PsInput {
                vgpr: offset + component,
                param,
                component,
            });
        }
    }
    map
}

fn fetch_vertices(
    memory: &MemorySystem,
    binding: VertexBinding,
    count: usize,
) -> Result<Vec<Vertex>> {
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

const S_END_PGM: u32 = 0xBF81_0000;
const S_SETPC_B64_S0: u32 = 0xBE80_2000;

fn encode_type3(opcode: u8, payload: &[u32]) -> Vec<u32> {
    let mut words =
        vec![(3u32 << 30) | ((payload.len() as u32 - 1) << 16) | (u32::from(opcode) << 8)];
    words.extend_from_slice(payload);
    words
}

fn encode_set_sh_reg(base: u32, values: &[u32]) -> Vec<u32> {
    let mut payload = vec![base];
    payload.extend_from_slice(values);
    encode_type3(pm4::OP_SET_SH_REG, &payload)
}

fn encode_set_context_reg(base: u32, values: &[u32]) -> Vec<u32> {
    let mut payload = vec![base];
    payload.extend_from_slice(values);
    encode_type3(pm4::OP_SET_CONTEXT_REG, &payload)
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

    fn type3(opcode: u8, payload: &[u32]) -> Vec<u32> {
        let mut words =
            vec![(3u32 << 30) | ((payload.len() as u32 - 1) << 16) | (u32::from(opcode) << 8)];
        words.extend_from_slice(payload);
        words
    }

    fn set_sh_reg(base: u32, values: &[u32]) -> Vec<u32> {
        let mut payload = vec![base];
        payload.extend_from_slice(values);
        type3(pm4::OP_SET_SH_REG, &payload)
    }

    fn set_context_reg(base: u32, values: &[u32]) -> Vec<u32> {
        let mut payload = vec![base];
        payload.extend_from_slice(values);
        type3(pm4::OP_SET_CONTEXT_REG, &payload)
    }

    fn exp_word(target: u8, enable: u8) -> [u32; 2] {
        [
            (0x3eu32 << 26) | (u32::from(target) << 4) | u32::from(enable) | (1 << 11),
            0x0302_0100,
        ]
    }

    /// `s_load_dwordx4 s[sdst:sdst+3], s[sbase:sbase+1], 0`
    fn smem_load_dwordx4(sdst: u8, sbase: u8) -> u32 {
        (0b11000u32 << 27)
            | (2 << 22)
            | (u32::from(sdst) << 15)
            | (u32::from(sbase) << 9)
            | (1 << 8)
    }

    /// `buffer_load_format_xyzw v[0:3], v0, s[srsrc:srsrc+3], 0 idxen`
    fn buffer_load_xyzw(srsrc: u8) -> [u32; 2] {
        [
            (0b111000u32 << 26) | (0x03 << 18) | (1 << 13),
            (u32::from(srsrc) << 16) | (0x80 << 24),
        ]
    }

    const S_END_PGM: u32 = 0xBF81_0000;
    const S_SETPC_B64_S0: u32 = 0xBE80_2000;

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
        // The GCN shaders went through the decoder, the translator and a real
        // pipeline: the triangle is on the left half.
        assert!(report.shader_coverage.0 > 0, "{report:?}");
        assert_eq!(report.shader_coverage.1, 0, "{report:?}");
        assert_eq!(backend.counters().translated_draws, 1);
        assert_eq!(backend.counters().skipped_draws, 0);
        let _ = std::fs::remove_dir_all(cache);
    }
}
