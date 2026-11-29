//! The real Vulkan rendering path.
//!
//! Frames the emulator has already drawn in software are uploaded as a texture
//! and presented into an output image by a real graphics pipeline; guest PM4
//! draws go through a second pipeline into a scene image. Both images live on
//! the GPU, and the finished frame is copied back to host memory, so the UI and
//! the tests see exactly what the device rendered.

use anyhow::{anyhow, Context as _, Result};
use ash::vk;
use std::collections::HashMap;
use std::ffi::CStr;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::perf::Frame;

use super::context::Context;
use super::resources::{Buffer, Image};

/// Format of every attachment and of the frame read back to the CPU.
pub const SURFACE_FORMAT: vk::Format = vk::Format::R8G8B8A8_UNORM;

/// Vertex layout the guest pipeline consumes: position xy (z carried through)
/// and a straight colour. 32 bytes, no padding.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Vertex {
    pub position: [f32; 4],
    pub color: [f32; 4],
}

impl Vertex {
    pub const STRIDE: u32 = std::mem::size_of::<Self>() as u32;

    pub fn new(x: f32, y: f32, color: [f32; 4]) -> Self {
        Self {
            position: [x, y, 0.0, 1.0],
            color,
        }
    }

    fn as_bytes(vertices: &[Self]) -> &[u8] {
        unsafe {
            std::slice::from_raw_parts(
                vertices.as_ptr() as *const u8,
                std::mem::size_of_val(vertices),
            )
        }
    }
}

/// Dwords of constant buffer each draw owns in the uniform buffer.
pub const CONSTANT_DWORDS: usize = 8192;
/// Draws one frame can bind before the constants buffer runs out.
pub const MAX_BATCHES: usize = 64;

/// A translated guest shader pair.
#[derive(Debug, PartialEq, Eq)]
pub struct GuestProgram {
    pub vs: Vec<u32>,
    pub ps: Vec<u32>,
    /// Cache key: a hash of both modules.
    pub key: u64,
}

impl GuestProgram {
    pub fn new(vs: Vec<u32>, ps: Vec<u32>) -> Self {
        let key = hash_words(&vs) ^ hash_words(&ps).rotate_left(17);
        Self { vs, ps, key }
    }
}

fn hash_words(words: &[u32]) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    for word in words {
        hash ^= u64::from(*word);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

/// One indexed draw queued by the command processor.
#[derive(Clone, Debug, Default)]
pub struct DrawBatch {
    /// Raw vertex data in the layout the program expects.
    pub vertices: Vec<u8>,
    pub vertex_stride: u32,
    /// Number of `vec4` attributes, at locations `0..attribute_count`.
    pub attribute_count: u32,
    pub indices: Vec<u32>,
    pub instances: u32,
    /// Translated shaders; `None` selects the built-in pipeline.
    pub program: Option<Arc<GuestProgram>>,
    /// Constant buffer dwords for this draw.
    pub constants: Vec<u32>,
}

impl DrawBatch {
    /// A batch for the built-in pipeline: position and colour per vertex.
    pub fn from_vertices(vertices: &[Vertex], indices: Vec<u32>, instances: u32) -> Self {
        Self {
            vertices: Vertex::as_bytes(vertices).to_vec(),
            vertex_stride: Vertex::STRIDE,
            attribute_count: 2,
            indices,
            instances,
            program: None,
            constants: Vec::new(),
        }
    }
}

/// Where a batch's data landed inside the shared buffers.
#[derive(Debug, Clone, Copy)]
struct BatchInfo {
    vertex_offset: u64,
    first_index: u32,
    constants_offset: u64,
}

/// Which image the presentation pass samples.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Source {
    /// The frame the emulator drew on the CPU.
    Uploaded,
    /// The scene the guest draws wrote on the GPU.
    Scene,
}

/// The whole GPU-side frame pipeline.
pub struct Renderer {
    ctx: Arc<Context>,
    render_size: (u32, u32),
    output_size: (u32, u32),

    scene_pass: vk::RenderPass,
    present_pass: vk::RenderPass,
    descriptor_layout: vk::DescriptorSetLayout,
    pipeline_layout: vk::PipelineLayout,
    present_pipeline: vk::Pipeline,
    guest_pipeline: vk::Pipeline,
    sampler: vk::Sampler,
    descriptor_pool: vk::DescriptorPool,
    uploaded_set: vk::DescriptorSet,
    scene_set: vk::DescriptorSet,

    command_pool: vk::CommandPool,
    command_buffer: vk::CommandBuffer,
    fence: vk::Fence,
    pipeline_cache: vk::PipelineCache,
    pipeline_cache_path: Option<PathBuf>,
    linear: bool,

    scene: Image,
    scene_framebuffer: vk::Framebuffer,
    output: Image,
    output_framebuffer: vk::Framebuffer,
    frame_texture: Image,
    frame_layout: vk::ImageLayout,

    staging: Buffer,
    readback: Buffer,
    vertices: Buffer,
    indices: Buffer,

    /// Layout the translated shaders use: one dynamic uniform buffer.
    guest_set_layout: vk::DescriptorSetLayout,
    guest_layout: vk::PipelineLayout,
    guest_pool: vk::DescriptorPool,
    constants: Buffer,
    constants_set: vk::DescriptorSet,
    pipelines: HashMap<u64, vk::Pipeline>,
    batch_info: Vec<BatchInfo>,

    frames_presented: u64,
}

impl Renderer {
    pub fn new(
        ctx: &Arc<Context>,
        render_size: (u32, u32),
        output_size: (u32, u32),
        linear_filter: bool,
        cache_path: Option<&Path>,
    ) -> Result<Self> {
        let device = &ctx.device;

        // The driver's pipeline cache is persisted next to the shader cache,
        // so the second start of a device skips shader compilation.
        let pipeline_cache_path = cache_path.map(|dir| dir.join("pipeline.cache"));
        let initial: Vec<u8> = pipeline_cache_path
            .as_ref()
            .and_then(|path| std::fs::read(path).ok())
            .unwrap_or_default();
        let pipeline_cache = create_pipeline_cache(device, &initial)?;

        let scene_pass = create_render_pass(device, vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)?;
        let present_pass = create_render_pass(device, vk::ImageLayout::TRANSFER_SRC_OPTIMAL)?;

        let binding = [vk::DescriptorSetLayoutBinding::default()
            .binding(0)
            .descriptor_type(vk::DescriptorType::COMBINED_IMAGE_SAMPLER)
            .descriptor_count(1)
            .stage_flags(vk::ShaderStageFlags::FRAGMENT)];
        let descriptor_layout = unsafe {
            device.create_descriptor_set_layout(
                &vk::DescriptorSetLayoutCreateInfo::default().bindings(&binding),
                None,
            )
        }
        .context("vkCreateDescriptorSetLayout failed")?;

        let set_layouts = [descriptor_layout];
        let pipeline_layout = match unsafe {
            device.create_pipeline_layout(
                &vk::PipelineLayoutCreateInfo::default().set_layouts(&set_layouts),
                None,
            )
        } {
            Ok(layout) => layout,
            Err(error) => {
                unsafe { device.destroy_descriptor_set_layout(descriptor_layout, None) };
                return Err(anyhow!("vkCreatePipelineLayout failed: {error}"));
            }
        };

        let present_pipeline =
            create_present_pipeline(device, pipeline_layout, present_pass, pipeline_cache)?;

        // Translated shaders read their user data and constants from one
        // dynamic uniform buffer, bound at set 0.
        let guest_binding = [vk::DescriptorSetLayoutBinding::default()
            .binding(0)
            .descriptor_type(vk::DescriptorType::UNIFORM_BUFFER_DYNAMIC)
            .descriptor_count(1)
            .stage_flags(vk::ShaderStageFlags::VERTEX | vk::ShaderStageFlags::FRAGMENT)];
        let guest_set_layout = unsafe {
            device.create_descriptor_set_layout(
                &vk::DescriptorSetLayoutCreateInfo::default().bindings(&guest_binding),
                None,
            )
        }
        .context("vkCreateDescriptorSetLayout failed for the guest shaders")?;
        let guest_layouts = [guest_set_layout];
        let guest_layout = unsafe {
            device.create_pipeline_layout(
                &vk::PipelineLayoutCreateInfo::default().set_layouts(&guest_layouts),
                None,
            )
        }
        .context("vkCreatePipelineLayout failed for the guest shaders")?;

        let guest_pipeline =
            match create_guest_pipeline(device, guest_layout, scene_pass, pipeline_cache) {
                Ok(pipeline) => pipeline,
                Err(error) => {
                    unsafe {
                        device.destroy_pipeline(present_pipeline, None);
                        device.destroy_pipeline_layout(guest_layout, None);
                        device.destroy_descriptor_set_layout(guest_set_layout, None);
                        device.destroy_pipeline_layout(pipeline_layout, None);
                        device.destroy_descriptor_set_layout(descriptor_layout, None);
                        device.destroy_render_pass(scene_pass, None);
                        device.destroy_render_pass(present_pass, None);
                        device.destroy_pipeline_cache(pipeline_cache, None);
                    }
                    return Err(error);
                }
            };

        let sampler = create_sampler(device, linear_filter)?;

        let pool_sizes = [vk::DescriptorPoolSize::default()
            .ty(vk::DescriptorType::COMBINED_IMAGE_SAMPLER)
            .descriptor_count(2)];
        let descriptor_pool = unsafe {
            device.create_descriptor_pool(
                &vk::DescriptorPoolCreateInfo::default()
                    .max_sets(2)
                    .pool_sizes(&pool_sizes),
                None,
            )
        }
        .context("vkCreateDescriptorPool failed")?;

        let layouts = [descriptor_layout, descriptor_layout];
        let sets = match unsafe {
            device.allocate_descriptor_sets(
                &vk::DescriptorSetAllocateInfo::default()
                    .descriptor_pool(descriptor_pool)
                    .set_layouts(&layouts),
            )
        } {
            Ok(sets) => sets,
            Err(error) => {
                unsafe {
                    device.destroy_descriptor_pool(descriptor_pool, None);
                    device.destroy_pipeline_cache(pipeline_cache, None);
                }
                return Err(anyhow!("vkAllocateDescriptorSets failed: {error}"));
            }
        };

        // One dynamic uniform buffer holds every draw's constants.
        let guest_pool_sizes = [vk::DescriptorPoolSize::default()
            .ty(vk::DescriptorType::UNIFORM_BUFFER_DYNAMIC)
            .descriptor_count(1)];
        let guest_pool = unsafe {
            device.create_descriptor_pool(
                &vk::DescriptorPoolCreateInfo::default()
                    .max_sets(1)
                    .pool_sizes(&guest_pool_sizes),
                None,
            )
        }
        .context("vkCreateDescriptorPool failed for the guest shaders")?;
        let guest_set_layouts = [guest_set_layout];
        let constants_set = unsafe {
            device.allocate_descriptor_sets(
                &vk::DescriptorSetAllocateInfo::default()
                    .descriptor_pool(guest_pool)
                    .set_layouts(&guest_set_layouts),
            )
        }
        .context("vkAllocateDescriptorSets failed for the guest shaders")?[0];
        let constants = Buffer::new(
            ctx,
            (CONSTANT_DWORDS * MAX_BATCHES * 4) as u64,
            vk::BufferUsageFlags::UNIFORM_BUFFER,
            vk::MemoryPropertyFlags::HOST_VISIBLE,
        )?;

        let scene = Image::new(
            ctx,
            render_size.0,
            render_size.1,
            SURFACE_FORMAT,
            vk::ImageUsageFlags::COLOR_ATTACHMENT
                | vk::ImageUsageFlags::SAMPLED
                | vk::ImageUsageFlags::TRANSFER_SRC,
            c"scene",
        )?;
        let output = Image::new(
            ctx,
            output_size.0,
            output_size.1,
            SURFACE_FORMAT,
            vk::ImageUsageFlags::COLOR_ATTACHMENT | vk::ImageUsageFlags::TRANSFER_SRC,
            c"output",
        )?;
        let frame_texture = Image::new(
            ctx,
            output_size.0,
            output_size.1,
            SURFACE_FORMAT,
            vk::ImageUsageFlags::SAMPLED | vk::ImageUsageFlags::TRANSFER_DST,
            c"frame",
        )?;

        let scene_framebuffer =
            create_framebuffer(device, scene_pass, scene.view(), scene.width, scene.height)?;
        let output_framebuffer = create_framebuffer(
            device,
            present_pass,
            output.view(),
            output.width,
            output.height,
        )?;

        let scene_bytes = pixels(scene.width, scene.height) as u64;
        let output_bytes = pixels(output.width, output.height) as u64;
        let staging = Buffer::new_staging(ctx, scene_bytes.max(output_bytes))?;
        let readback = Buffer::new_staging(ctx, output_bytes)?;
        let vertices = Buffer::new(
            ctx,
            1024 * 1024,
            vk::BufferUsageFlags::VERTEX_BUFFER,
            vk::MemoryPropertyFlags::HOST_VISIBLE,
        )?;
        let indices = Buffer::new(
            ctx,
            1024 * 1024,
            vk::BufferUsageFlags::INDEX_BUFFER,
            vk::MemoryPropertyFlags::HOST_VISIBLE,
        )?;

        let command_pool = unsafe {
            device.create_command_pool(
                &vk::CommandPoolCreateInfo::default()
                    .queue_family_index(ctx.queue_family)
                    .flags(vk::CommandPoolCreateFlags::RESET_COMMAND_BUFFER),
                None,
            )
        }
        .context("vkCreateCommandPool failed")?;
        let command_buffers = unsafe {
            device.allocate_command_buffers(
                &vk::CommandBufferAllocateInfo::default()
                    .command_pool(command_pool)
                    .level(vk::CommandBufferLevel::PRIMARY)
                    .command_buffer_count(1),
            )
        }
        .context("vkAllocateCommandBuffers failed")?;
        let fence = unsafe { device.create_fence(&vk::FenceCreateInfo::default(), None) }
            .context("vkCreateFence failed")?;

        let renderer = Self {
            ctx: Arc::clone(ctx),
            render_size,
            output_size,
            scene_pass,
            present_pass,
            descriptor_layout,
            pipeline_layout,
            present_pipeline,
            guest_pipeline,
            sampler,
            descriptor_pool,
            uploaded_set: sets[0],
            scene_set: sets[1],
            command_pool,
            command_buffer: command_buffers[0],
            fence,
            pipeline_cache,
            pipeline_cache_path,
            linear: linear_filter,
            scene,
            scene_framebuffer,
            output,
            output_framebuffer,
            frame_texture,
            frame_layout: vk::ImageLayout::UNDEFINED,
            staging,
            readback,
            vertices,
            indices,
            guest_set_layout,
            guest_layout,
            guest_pool,
            constants,
            constants_set,
            pipelines: HashMap::new(),
            batch_info: Vec::new(),
            frames_presented: 0,
        };
        renderer.write_descriptors()?;
        renderer.write_guest_descriptors()?;
        Ok(renderer)
    }

    pub fn device_name(&self) -> &str {
        &self.ctx.report.device_name
    }

    pub fn frames_presented(&self) -> u64 {
        self.frames_presented
    }

    /// Applies a new rendering plan: resizes the targets and swaps the sampler
    /// when the filter changed. Pipelines and descriptor layouts are reused.
    pub fn configure(
        &mut self,
        render_size: (u32, u32),
        output_size: (u32, u32),
        linear_filter: bool,
    ) -> Result<()> {
        self.resize(render_size, output_size)?;
        if self.linear != linear_filter {
            unsafe {
                self.ctx.device.device_wait_idle()?;
                self.ctx.device.destroy_sampler(self.sampler, None);
            }
            self.sampler = create_sampler(&self.ctx.device, linear_filter)?;
            self.linear = linear_filter;
            self.write_descriptors()?;
        }
        Ok(())
    }

    /// Presents a frame drawn on the CPU: upload it, draw it through the
    /// presentation pipeline at the output size, and read the result back.
    pub fn present_uploaded(&mut self, frame: &Frame) -> Result<Frame> {
        self.render(Source::Uploaded, Some(frame), &[])
    }

    /// Renders queued guest draws on the GPU and presents the scene.
    pub fn present_scene(&mut self, draws: &[DrawBatch]) -> Result<Frame> {
        self.render(Source::Scene, None, draws)
    }

    fn render(
        &mut self,
        source: Source,
        frame: Option<&Frame>,
        draws: &[DrawBatch],
    ) -> Result<Frame> {
        if let Source::Uploaded = source {
            let frame = frame.ok_or_else(|| anyhow!("no frame to present"))?;
            if (frame.width, frame.height) != self.output_size {
                self.resize(self.render_size, (frame.width, frame.height))?;
            }
            // The texture is sampled with the output extent, so a frame whose
            // extent differs from the texture would be cropped.
            if (self.frame_texture.width, self.frame_texture.height) != (frame.width, frame.height)
            {
                self.recreate_frame_texture(frame.width, frame.height)?;
            }
            self.upload_frame(frame)?;
        } else if !draws.is_empty() {
            self.upload_geometry(draws)?;
        }

        self.record(source, draws)?;
        self.ctx.submit_and_wait(self.command_buffer, self.fence)?;
        self.frames_presented += 1;

        let bytes = pixels(self.output_size.0, self.output_size.1);
        let downloaded = self.readback.download()?;
        if downloaded.len() < bytes {
            return Err(anyhow!(
                "readback returned {} bytes, expected {bytes}",
                downloaded.len()
            ));
        }
        let mut data = downloaded;
        data.truncate(bytes);
        Ok(Frame {
            width: self.output_size.0,
            height: self.output_size.1,
            data,
        })
    }

    fn record(&mut self, source: Source, draws: &[DrawBatch]) -> Result<()> {
        let pipelines = self.pipelines_for(draws)?;
        let device = &self.ctx.device;
        let command_buffer = self.command_buffer;
        unsafe {
            device.reset_command_buffer(command_buffer, vk::CommandBufferResetFlags::empty())?;
            device.begin_command_buffer(
                command_buffer,
                &vk::CommandBufferBeginInfo::default()
                    .flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT),
            )?;

            let viewport = vk::Viewport {
                x: 0.0,
                y: 0.0,
                width: self.render_size.0 as f32,
                height: self.render_size.1 as f32,
                min_depth: 0.0,
                max_depth: 1.0,
            };
            let scissor = vk::Rect2D {
                offset: vk::Offset2D { x: 0, y: 0 },
                extent: vk::Extent2D {
                    width: self.render_size.0,
                    height: self.render_size.1,
                },
            };

            let clear = [vk::ClearValue {
                color: vk::ClearColorValue {
                    float32: [0.0, 0.0, 0.0, 1.0],
                },
            }];
            let scene_begin = vk::RenderPassBeginInfo::default()
                .render_pass(self.scene_pass)
                .framebuffer(self.scene_framebuffer)
                .render_area(scissor)
                .clear_values(&clear);
            device.cmd_begin_render_pass(command_buffer, &scene_begin, vk::SubpassContents::INLINE);
            if !draws.is_empty() {
                device.cmd_set_viewport(command_buffer, 0, &[viewport]);
                device.cmd_set_scissor(command_buffer, 0, &[scissor]);
                for (index, batch) in draws.iter().take(self.batch_info.len()).enumerate() {
                    if batch.indices.is_empty() {
                        continue;
                    }
                    let info = self.batch_info[index];
                    let pipeline = pipelines[index];
                    device.cmd_bind_pipeline(
                        command_buffer,
                        vk::PipelineBindPoint::GRAPHICS,
                        pipeline,
                    );
                    device.cmd_bind_vertex_buffers(
                        command_buffer,
                        0,
                        &[self.vertices.handle()],
                        &[info.vertex_offset],
                    );
                    device.cmd_bind_index_buffer(
                        command_buffer,
                        self.indices.handle(),
                        u64::from(info.first_index) * 4,
                        vk::IndexType::UINT32,
                    );
                    device.cmd_bind_descriptor_sets(
                        command_buffer,
                        vk::PipelineBindPoint::GRAPHICS,
                        self.guest_layout,
                        0,
                        &[self.constants_set],
                        &[info.constants_offset as u32],
                    );
                    device.cmd_draw_indexed(
                        command_buffer,
                        batch.indices.len() as u32,
                        batch.instances.max(1),
                        0,
                        0,
                        0,
                    );
                }
            }
            device.cmd_end_render_pass(command_buffer);

            let output_area = vk::Rect2D {
                offset: vk::Offset2D { x: 0, y: 0 },
                extent: vk::Extent2D {
                    width: self.output_size.0,
                    height: self.output_size.1,
                },
            };
            let output_begin = vk::RenderPassBeginInfo::default()
                .render_pass(self.present_pass)
                .framebuffer(self.output_framebuffer)
                .render_area(output_area)
                .clear_values(&clear);
            device.cmd_begin_render_pass(
                command_buffer,
                &output_begin,
                vk::SubpassContents::INLINE,
            );
            device.cmd_bind_pipeline(
                command_buffer,
                vk::PipelineBindPoint::GRAPHICS,
                self.present_pipeline,
            );
            let descriptor = match source {
                Source::Uploaded => self.uploaded_set,
                Source::Scene => self.scene_set,
            };
            device.cmd_bind_descriptor_sets(
                command_buffer,
                vk::PipelineBindPoint::GRAPHICS,
                self.pipeline_layout,
                0,
                &[descriptor],
                &[],
            );
            let output_viewport = vk::Viewport {
                x: 0.0,
                y: 0.0,
                width: self.output_size.0 as f32,
                height: self.output_size.1 as f32,
                min_depth: 0.0,
                max_depth: 1.0,
            };
            device.cmd_set_viewport(command_buffer, 0, &[output_viewport]);
            device.cmd_set_scissor(command_buffer, 0, &[output_area]);
            device.cmd_draw(command_buffer, 3, 1, 0, 0);
            device.cmd_end_render_pass(command_buffer);

            // The presentation pass leaves the image in TRANSFER_SRC_OPTIMAL;
            // make the writes available to the copy that follows.
            let barrier = vk::ImageMemoryBarrier::default()
                .src_access_mask(vk::AccessFlags::COLOR_ATTACHMENT_WRITE)
                .dst_access_mask(vk::AccessFlags::TRANSFER_READ)
                .old_layout(vk::ImageLayout::TRANSFER_SRC_OPTIMAL)
                .new_layout(vk::ImageLayout::TRANSFER_SRC_OPTIMAL)
                .image(self.output.handle())
                .subresource_range(color_range());
            device.cmd_pipeline_barrier(
                command_buffer,
                vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT,
                vk::PipelineStageFlags::TRANSFER,
                vk::DependencyFlags::empty(),
                &[],
                &[],
                &[barrier],
            );

            let regions = [vk::BufferImageCopy::default()
                .buffer_offset(0)
                .buffer_row_length(0)
                .buffer_image_height(0)
                .image_subresource(
                    vk::ImageSubresourceLayers::default()
                        .aspect_mask(vk::ImageAspectFlags::COLOR)
                        .mip_level(0)
                        .base_array_layer(0)
                        .layer_count(1),
                )
                .image_extent(vk::Extent3D {
                    width: self.output_size.0,
                    height: self.output_size.1,
                    depth: 1,
                })];
            device.cmd_copy_image_to_buffer(
                command_buffer,
                self.output.handle(),
                vk::ImageLayout::TRANSFER_SRC_OPTIMAL,
                self.readback.handle(),
                &regions,
            );

            device.end_command_buffer(command_buffer)?;
        }
        Ok(())
    }

    fn upload_frame(&mut self, frame: &Frame) -> Result<()> {
        let bytes = frame.width as usize * frame.height as usize * 4;
        if frame.data.len() < bytes {
            return Err(anyhow!(
                "frame carries {} bytes, expected {bytes}",
                frame.data.len()
            ));
        }
        if self.staging.size() < bytes as u64 {
            self.staging = Buffer::new_staging(&self.ctx, bytes as u64)?;
        }
        self.staging.upload(&frame.data[..bytes])?;

        let device = &self.ctx.device;
        let command_buffer = self.command_buffer;
        unsafe {
            device.reset_command_buffer(command_buffer, vk::CommandBufferResetFlags::empty())?;
            device.begin_command_buffer(
                command_buffer,
                &vk::CommandBufferBeginInfo::default()
                    .flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT),
            )?;

            let to_transfer = vk::ImageMemoryBarrier::default()
                .src_access_mask(vk::AccessFlags::SHADER_READ)
                .dst_access_mask(vk::AccessFlags::TRANSFER_WRITE)
                .old_layout(self.frame_layout)
                .new_layout(vk::ImageLayout::TRANSFER_DST_OPTIMAL)
                .image(self.frame_texture.handle())
                .subresource_range(color_range());
            device.cmd_pipeline_barrier(
                command_buffer,
                vk::PipelineStageFlags::FRAGMENT_SHADER,
                vk::PipelineStageFlags::TRANSFER,
                vk::DependencyFlags::empty(),
                &[],
                &[],
                &[to_transfer],
            );

            let regions = [vk::BufferImageCopy::default()
                .buffer_offset(0)
                .buffer_row_length(0)
                .buffer_image_height(0)
                .image_subresource(
                    vk::ImageSubresourceLayers::default()
                        .aspect_mask(vk::ImageAspectFlags::COLOR)
                        .mip_level(0)
                        .base_array_layer(0)
                        .layer_count(1),
                )
                .image_extent(vk::Extent3D {
                    width: frame.width,
                    height: frame.height,
                    depth: 1,
                })];
            device.cmd_copy_buffer_to_image(
                command_buffer,
                self.staging.handle(),
                self.frame_texture.handle(),
                vk::ImageLayout::TRANSFER_DST_OPTIMAL,
                &regions,
            );

            let to_shader = vk::ImageMemoryBarrier::default()
                .src_access_mask(vk::AccessFlags::TRANSFER_WRITE)
                .dst_access_mask(vk::AccessFlags::SHADER_READ)
                .old_layout(vk::ImageLayout::TRANSFER_DST_OPTIMAL)
                .new_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)
                .image(self.frame_texture.handle())
                .subresource_range(color_range());
            device.cmd_pipeline_barrier(
                command_buffer,
                vk::PipelineStageFlags::TRANSFER,
                vk::PipelineStageFlags::FRAGMENT_SHADER,
                vk::DependencyFlags::empty(),
                &[],
                &[],
                &[to_shader],
            );

            device.end_command_buffer(command_buffer)?;
        }
        self.ctx.submit_and_wait(command_buffer, self.fence)?;
        self.frame_layout = vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL;
        Ok(())
    }

    /// Resolves the pipeline of every batch before the command buffer borrows
    /// the device.
    fn pipelines_for(&mut self, draws: &[DrawBatch]) -> Result<Vec<vk::Pipeline>> {
        let mut pipelines = Vec::with_capacity(draws.len());
        for batch in draws {
            pipelines.push(self.pipeline_for(batch)?);
        }
        Ok(pipelines)
    }

    /// Returns the pipeline for a batch, translating and caching it the first
    /// time its shader pair is seen.
    fn pipeline_for(&mut self, batch: &DrawBatch) -> Result<vk::Pipeline> {
        let Some(program) = &batch.program else {
            return Ok(self.guest_pipeline);
        };
        let key = program.key ^ (u64::from(batch.attribute_count) << 48);
        if let Some(pipeline) = self.pipelines.get(&key) {
            return Ok(*pipeline);
        }

        let device = &self.ctx.device;
        let vertex = shader_module_words(device, &program.vs, c"guest.vert")?;
        let fragment = shader_module_words(device, &program.ps, c"guest.frag")?;
        let bindings = [vk::VertexInputBindingDescription::default()
            .binding(0)
            .stride(batch.vertex_stride.max(16))
            .input_rate(vk::VertexInputRate::VERTEX)];
        let attributes: Vec<vk::VertexInputAttributeDescription> = (0..batch.attribute_count)
            .map(|location| {
                vk::VertexInputAttributeDescription::default()
                    .location(location)
                    .binding(0)
                    .format(vk::Format::R32G32B32A32_SFLOAT)
                    .offset(location * 16)
            })
            .collect();
        let result = build_pipeline(
            device,
            self.pipeline_cache,
            self.guest_layout,
            self.scene_pass,
            vertex,
            fragment,
            &[(&bindings, &attributes)],
        );
        unsafe {
            device.destroy_shader_module(vertex, None);
            device.destroy_shader_module(fragment, None);
        }
        let pipeline = result?;
        self.pipelines.insert(key, pipeline);
        Ok(pipeline)
    }

    fn upload_geometry(&mut self, draws: &[DrawBatch]) -> Result<()> {
        let count = draws.len().min(MAX_BATCHES);
        self.batch_info.clear();
        let mut vertices: Vec<u8> = Vec::new();
        let mut indices: Vec<u8> = Vec::new();
        let mut constants: Vec<u8> = Vec::new();

        for (index, batch) in draws.iter().take(count).enumerate() {
            let vertex_offset = vertices.len() as u64;
            vertices.extend_from_slice(&batch.vertices);
            let first_index = (indices.len() / 4) as u32;
            for value in &batch.indices {
                indices.extend_from_slice(&value.to_le_bytes());
            }
            let constants_offset = (index * CONSTANT_DWORDS * 4) as u64;
            let mut words = vec![0u32; CONSTANT_DWORDS];
            let used = batch.constants.len().min(CONSTANT_DWORDS);
            words[..used].copy_from_slice(&batch.constants[..used]);
            for word in words {
                constants.extend_from_slice(&word.to_le_bytes());
            }
            self.batch_info.push(BatchInfo {
                vertex_offset,
                first_index,
                constants_offset,
            });
        }

        if !vertices.is_empty() {
            if self.vertices.size() < vertices.len() as u64 {
                self.vertices = Buffer::new(
                    &self.ctx,
                    vertices.len() as u64,
                    vk::BufferUsageFlags::VERTEX_BUFFER,
                    vk::MemoryPropertyFlags::HOST_VISIBLE,
                )?;
            }
            self.vertices.upload(&vertices)?;
        }
        if !indices.is_empty() {
            if self.indices.size() < indices.len() as u64 {
                self.indices = Buffer::new(
                    &self.ctx,
                    indices.len() as u64,
                    vk::BufferUsageFlags::INDEX_BUFFER,
                    vk::MemoryPropertyFlags::HOST_VISIBLE,
                )?;
            }
            self.indices.upload(&indices)?;
        }
        if !constants.is_empty() {
            self.constants.upload(&constants)?;
        }
        Ok(())
    }

    fn resize(&mut self, render_size: (u32, u32), output_size: (u32, u32)) -> Result<()> {
        if render_size == self.render_size && output_size == self.output_size {
            return Ok(());
        }
        let device = &self.ctx.device;
        unsafe { device.device_wait_idle() }?;

        let scene = Image::new(
            &self.ctx,
            render_size.0,
            render_size.1,
            SURFACE_FORMAT,
            vk::ImageUsageFlags::COLOR_ATTACHMENT
                | vk::ImageUsageFlags::SAMPLED
                | vk::ImageUsageFlags::TRANSFER_SRC,
            c"scene",
        )?;
        let output = Image::new(
            &self.ctx,
            output_size.0,
            output_size.1,
            SURFACE_FORMAT,
            vk::ImageUsageFlags::COLOR_ATTACHMENT | vk::ImageUsageFlags::TRANSFER_SRC,
            c"output",
        )?;
        let scene_framebuffer = create_framebuffer(
            device,
            self.scene_pass,
            scene.view(),
            scene.width,
            scene.height,
        )?;
        let output_framebuffer = create_framebuffer(
            device,
            self.present_pass,
            output.view(),
            output.width,
            output.height,
        )?;
        let frame_texture = Image::new(
            &self.ctx,
            output_size.0,
            output_size.1,
            SURFACE_FORMAT,
            vk::ImageUsageFlags::SAMPLED | vk::ImageUsageFlags::TRANSFER_DST,
            c"frame",
        )?;

        unsafe {
            device.destroy_framebuffer(self.scene_framebuffer, None);
            device.destroy_framebuffer(self.output_framebuffer, None);
        }
        self.scene = scene;
        self.output = output;
        self.frame_texture = frame_texture;
        self.scene_framebuffer = scene_framebuffer;
        self.output_framebuffer = output_framebuffer;
        self.frame_layout = vk::ImageLayout::UNDEFINED;

        let output_bytes = pixels(output_size.0, output_size.1) as u64;
        let scene_bytes = pixels(render_size.0, render_size.1) as u64;
        self.staging = Buffer::new_staging(&self.ctx, output_bytes.max(scene_bytes))?;
        self.readback = Buffer::new_staging(&self.ctx, output_bytes)?;

        self.render_size = render_size;
        self.output_size = output_size;
        self.write_descriptors()?;
        Ok(())
    }

    fn recreate_frame_texture(&mut self, width: u32, height: u32) -> Result<()> {
        unsafe { self.ctx.device.device_wait_idle() }?;
        self.frame_texture = Image::new(
            &self.ctx,
            width,
            height,
            SURFACE_FORMAT,
            vk::ImageUsageFlags::SAMPLED | vk::ImageUsageFlags::TRANSFER_DST,
            c"frame",
        )?;
        self.frame_layout = vk::ImageLayout::UNDEFINED;
        self.write_descriptors()
    }

    fn write_guest_descriptors(&self) -> Result<()> {
        let info = [vk::DescriptorBufferInfo::default()
            .buffer(self.constants.handle())
            .offset(0)
            .range((CONSTANT_DWORDS * 4) as u64)];
        let writes = [vk::WriteDescriptorSet::default()
            .dst_set(self.constants_set)
            .dst_binding(0)
            .descriptor_count(1)
            .descriptor_type(vk::DescriptorType::UNIFORM_BUFFER_DYNAMIC)
            .buffer_info(&info)];
        unsafe { self.ctx.device.update_descriptor_sets(&writes, &[]) };
        Ok(())
    }

    fn write_descriptors(&self) -> Result<()> {
        let uploaded = vk::DescriptorImageInfo::default()
            .image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)
            .image_view(self.frame_texture.view())
            .sampler(self.sampler);
        let scene = vk::DescriptorImageInfo::default()
            .image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)
            .image_view(self.scene.view())
            .sampler(self.sampler);
        let writes = [
            vk::WriteDescriptorSet::default()
                .dst_set(self.uploaded_set)
                .dst_binding(0)
                .descriptor_count(1)
                .descriptor_type(vk::DescriptorType::COMBINED_IMAGE_SAMPLER)
                .image_info(std::slice::from_ref(&uploaded)),
            vk::WriteDescriptorSet::default()
                .dst_set(self.scene_set)
                .dst_binding(0)
                .descriptor_count(1)
                .descriptor_type(vk::DescriptorType::COMBINED_IMAGE_SAMPLER)
                .image_info(std::slice::from_ref(&scene)),
        ];
        unsafe { self.ctx.device.update_descriptor_sets(&writes, &[]) };
        Ok(())
    }
}

impl Drop for Renderer {
    fn drop(&mut self) {
        let device = &self.ctx.device;
        unsafe {
            let _ = device.device_wait_idle();
            if let Some(path) = &self.pipeline_cache_path {
                if let Ok(data) = device.get_pipeline_cache_data(self.pipeline_cache) {
                    let _ = std::fs::write(path, data);
                }
            }
            device.destroy_pipeline_cache(self.pipeline_cache, None);
            device.destroy_fence(self.fence, None);
            device.destroy_command_pool(self.command_pool, None);
            device.destroy_framebuffer(self.scene_framebuffer, None);
            device.destroy_framebuffer(self.output_framebuffer, None);
            device.destroy_sampler(self.sampler, None);
            device.destroy_descriptor_pool(self.descriptor_pool, None);
            for pipeline in self.pipelines.values() {
                device.destroy_pipeline(*pipeline, None);
            }
            device.destroy_descriptor_pool(self.guest_pool, None);
            device.destroy_pipeline_layout(self.guest_layout, None);
            device.destroy_descriptor_set_layout(self.guest_set_layout, None);
            device.destroy_pipeline(self.present_pipeline, None);
            device.destroy_pipeline(self.guest_pipeline, None);
            device.destroy_pipeline_layout(self.pipeline_layout, None);
            device.destroy_descriptor_set_layout(self.descriptor_layout, None);
            device.destroy_render_pass(self.scene_pass, None);
            device.destroy_render_pass(self.present_pass, None);
        }
        // Images and buffers release themselves.
    }
}

fn pixels(width: u32, height: u32) -> usize {
    width as usize * height as usize * 4
}

fn color_range() -> vk::ImageSubresourceRange {
    vk::ImageSubresourceRange::default()
        .aspect_mask(vk::ImageAspectFlags::COLOR)
        .base_mip_level(0)
        .level_count(1)
        .base_array_layer(0)
        .layer_count(1)
}

fn create_render_pass(
    device: &ash::Device,
    final_layout: vk::ImageLayout,
) -> Result<vk::RenderPass> {
    let attachment = vk::AttachmentDescription::default()
        .format(SURFACE_FORMAT)
        .samples(vk::SampleCountFlags::TYPE_1)
        .load_op(vk::AttachmentLoadOp::CLEAR)
        .store_op(vk::AttachmentStoreOp::STORE)
        .stencil_load_op(vk::AttachmentLoadOp::DONT_CARE)
        .stencil_store_op(vk::AttachmentStoreOp::DONT_CARE)
        .initial_layout(vk::ImageLayout::UNDEFINED)
        .final_layout(final_layout);
    let reference = vk::AttachmentReference::default()
        .attachment(0)
        .layout(vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL);
    let references = [reference];
    let subpass = vk::SubpassDescription::default()
        .pipeline_bind_point(vk::PipelineBindPoint::GRAPHICS)
        .color_attachments(&references);
    let dependency = vk::SubpassDependency::default()
        .src_subpass(vk::SUBPASS_EXTERNAL)
        .dst_subpass(0)
        .src_stage_mask(vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT)
        .dst_stage_mask(vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT)
        .dst_access_mask(vk::AccessFlags::COLOR_ATTACHMENT_WRITE);
    let attachments = [attachment];
    let subpasses = [subpass];
    let dependencies = [dependency];
    let info = vk::RenderPassCreateInfo::default()
        .attachments(&attachments)
        .subpasses(&subpasses)
        .dependencies(&dependencies);
    unsafe { device.create_render_pass(&info, None) }.context("vkCreateRenderPass failed")
}

fn create_framebuffer(
    device: &ash::Device,
    render_pass: vk::RenderPass,
    view: vk::ImageView,
    width: u32,
    height: u32,
) -> Result<vk::Framebuffer> {
    let attachments = [view];
    let info = vk::FramebufferCreateInfo::default()
        .render_pass(render_pass)
        .attachments(&attachments)
        .width(width.max(1))
        .height(height.max(1))
        .layers(1);
    unsafe { device.create_framebuffer(&info, None) }.context("vkCreateFramebuffer failed")
}

fn shader_module_words(
    device: &ash::Device,
    words: &[u32],
    name: &CStr,
) -> Result<vk::ShaderModule> {
    if words.len() < 5 {
        return Err(anyhow!("{name:?} is not a SPIR-V module"));
    }
    let info = vk::ShaderModuleCreateInfo::default().code(words);
    unsafe { device.create_shader_module(&info, None) }
        .with_context(|| format!("vkCreateShaderModule failed for {name:?}"))
}

fn shader_module(device: &ash::Device, bytes: &[u8], name: &CStr) -> Result<vk::ShaderModule> {
    if !bytes.len().is_multiple_of(4) || bytes.len() < 20 {
        return Err(anyhow!("{name:?} is not a SPIR-V module"));
    }
    let words: Vec<u32> = bytes
        .as_chunks::<4>()
        .0
        .iter()
        .map(|word| u32::from_le_bytes(*word))
        .collect();
    let info = vk::ShaderModuleCreateInfo::default().code(&words);
    unsafe { device.create_shader_module(&info, None) }
        .with_context(|| format!("vkCreateShaderModule failed for {name:?}"))
}

fn create_present_pipeline(
    device: &ash::Device,
    layout: vk::PipelineLayout,
    render_pass: vk::RenderPass,
    cache: vk::PipelineCache,
) -> Result<vk::Pipeline> {
    let vertex = shader_module(
        device,
        include_bytes!("../../../shaders/present.vert.spv"),
        c"present.vert",
    )?;
    let fragment = shader_module(
        device,
        include_bytes!("../../../shaders/present.frag.spv"),
        c"present.frag",
    )?;
    let result = build_pipeline(device, cache, layout, render_pass, vertex, fragment, &[]);
    unsafe {
        device.destroy_shader_module(vertex, None);
        device.destroy_shader_module(fragment, None);
    }
    result
}

fn create_guest_pipeline(
    device: &ash::Device,
    layout: vk::PipelineLayout,
    render_pass: vk::RenderPass,
    cache: vk::PipelineCache,
) -> Result<vk::Pipeline> {
    let vertex = shader_module(
        device,
        include_bytes!("../../../shaders/guest.vert.spv"),
        c"guest.vert",
    )?;
    let fragment = shader_module(
        device,
        include_bytes!("../../../shaders/guest.frag.spv"),
        c"guest.frag",
    )?;
    let bindings = [vk::VertexInputBindingDescription::default()
        .binding(0)
        .stride(Vertex::STRIDE)
        .input_rate(vk::VertexInputRate::VERTEX)];
    let attributes = [
        vk::VertexInputAttributeDescription::default()
            .location(0)
            .binding(0)
            .format(vk::Format::R32G32B32A32_SFLOAT)
            .offset(0),
        vk::VertexInputAttributeDescription::default()
            .location(1)
            .binding(0)
            .format(vk::Format::R32G32B32A32_SFLOAT)
            .offset(16),
    ];
    let result = build_pipeline(
        device,
        cache,
        layout,
        render_pass,
        vertex,
        fragment,
        &[(&bindings, &attributes)],
    );
    unsafe {
        device.destroy_shader_module(vertex, None);
        device.destroy_shader_module(fragment, None);
    }
    result
}

type VertexLayout<'a> = [(
    &'a [vk::VertexInputBindingDescription],
    &'a [vk::VertexInputAttributeDescription],
)];

fn build_pipeline(
    device: &ash::Device,
    cache: vk::PipelineCache,
    layout: vk::PipelineLayout,
    render_pass: vk::RenderPass,
    vertex: vk::ShaderModule,
    fragment: vk::ShaderModule,
    vertex_layout: &VertexLayout<'_>,
) -> Result<vk::Pipeline> {
    let stages = [
        vk::PipelineShaderStageCreateInfo::default()
            .stage(vk::ShaderStageFlags::VERTEX)
            .module(vertex)
            .name(c"main"),
        vk::PipelineShaderStageCreateInfo::default()
            .stage(vk::ShaderStageFlags::FRAGMENT)
            .module(fragment)
            .name(c"main"),
    ];

    let vertex_input = match vertex_layout.first() {
        Some((bindings, attributes)) => vk::PipelineVertexInputStateCreateInfo::default()
            .vertex_binding_descriptions(bindings)
            .vertex_attribute_descriptions(attributes),
        None => vk::PipelineVertexInputStateCreateInfo::default(),
    };
    let input_assembly = vk::PipelineInputAssemblyStateCreateInfo::default()
        .topology(vk::PrimitiveTopology::TRIANGLE_LIST);
    let viewport_state = vk::PipelineViewportStateCreateInfo::default()
        .viewport_count(1)
        .scissor_count(1);
    let rasterization = vk::PipelineRasterizationStateCreateInfo::default()
        .polygon_mode(vk::PolygonMode::FILL)
        .cull_mode(vk::CullModeFlags::NONE)
        .front_face(vk::FrontFace::COUNTER_CLOCKWISE)
        .line_width(1.0);
    let multisample = vk::PipelineMultisampleStateCreateInfo::default()
        .rasterization_samples(vk::SampleCountFlags::TYPE_1);
    let blend_attachment = vk::PipelineColorBlendAttachmentState::default()
        .color_write_mask(vk::ColorComponentFlags::RGBA)
        .blend_enable(false);
    let color_blend = vk::PipelineColorBlendStateCreateInfo::default()
        .attachments(std::slice::from_ref(&blend_attachment));
    let dynamic_states = [vk::DynamicState::VIEWPORT, vk::DynamicState::SCISSOR];
    let dynamic = vk::PipelineDynamicStateCreateInfo::default().dynamic_states(&dynamic_states);

    let info = vk::GraphicsPipelineCreateInfo::default()
        .stages(&stages)
        .vertex_input_state(&vertex_input)
        .input_assembly_state(&input_assembly)
        .viewport_state(&viewport_state)
        .rasterization_state(&rasterization)
        .multisample_state(&multisample)
        .color_blend_state(&color_blend)
        .dynamic_state(&dynamic)
        .layout(layout)
        .render_pass(render_pass)
        .subpass(0);

    let pipelines = unsafe { device.create_graphics_pipelines(cache, &[info], None) }
        .map_err(|(_, error)| anyhow!("vkCreateGraphicsPipelines failed: {error}"))?;
    Ok(pipelines[0])
}

fn create_pipeline_cache(device: &ash::Device, initial: &[u8]) -> Result<vk::PipelineCache> {
    let info = vk::PipelineCacheCreateInfo::default().initial_data(initial);
    match unsafe { device.create_pipeline_cache(&info, None) } {
        Ok(cache) => Ok(cache),
        Err(_) => {
            unsafe { device.create_pipeline_cache(&vk::PipelineCacheCreateInfo::default(), None) }
                .context("vkCreatePipelineCache failed")
        }
    }
}

fn create_sampler(device: &ash::Device, linear: bool) -> Result<vk::Sampler> {
    let filter = if linear {
        vk::Filter::LINEAR
    } else {
        vk::Filter::NEAREST
    };
    let info = vk::SamplerCreateInfo::default()
        .mag_filter(filter)
        .min_filter(filter)
        .mipmap_mode(vk::SamplerMipmapMode::NEAREST)
        .address_mode_u(vk::SamplerAddressMode::CLAMP_TO_EDGE)
        .address_mode_v(vk::SamplerAddressMode::CLAMP_TO_EDGE)
        .address_mode_w(vk::SamplerAddressMode::CLAMP_TO_EDGE)
        .max_lod(0.0);
    unsafe { device.create_sampler(&info, None) }.context("vkCreateSampler failed")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_vertex_layout_is_two_float_fours() {
        assert_eq!(Vertex::STRIDE, 32);
        let vertex = Vertex::new(0.5, -0.5, [1.0, 0.0, 0.0, 1.0]);
        let bytes = Vertex::as_bytes(std::slice::from_ref(&vertex));
        assert_eq!(bytes.len(), 32);
        assert_eq!(f32::from_le_bytes(bytes[0..4].try_into().unwrap()), 0.5);
        assert_eq!(f32::from_le_bytes(bytes[16..20].try_into().unwrap()), 1.0);
    }

    #[test]
    fn frame_pixel_count_matches_rgba8() {
        assert_eq!(pixels(16, 9), 16 * 9 * 4);
    }
}
