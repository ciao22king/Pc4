//! Vulkan buffers and images.
//!
//! The backend moves little data per frame, so every buffer here is allocated
//! from host-visible memory and mapped on demand. Tables of Vulkan offsets and
//! sizes live with the resource that owns them.

use anyhow::{anyhow, Context as _, Result};
use ash::vk;
use std::ffi::CStr;
use std::sync::Arc;

use super::context::Context;

/// Buffer in host-visible memory, with the cheap map/copy/unmap helpers.
pub struct Buffer {
    ctx: Arc<Context>,
    buffer: vk::Buffer,
    memory: vk::DeviceMemory,
    size: u64,
    coherent: bool,
}

impl Buffer {
    pub fn new(
        ctx: &Arc<Context>,
        size: u64,
        usage: vk::BufferUsageFlags,
        wanted: vk::MemoryPropertyFlags,
    ) -> Result<Self> {
        let size = size.max(1);
        let create_info = vk::BufferCreateInfo::default()
            .size(size)
            .usage(usage)
            .sharing_mode(vk::SharingMode::EXCLUSIVE);
        let buffer = unsafe { ctx.device.create_buffer(&create_info, None) }
            .context("vkCreateBuffer failed")?;
        let requirements = unsafe { ctx.device.get_buffer_memory_requirements(buffer) };

        let host_visible = wanted.contains(vk::MemoryPropertyFlags::HOST_VISIBLE);
        // Prefer coherent host memory; fall back to cached memory and flush.
        let (properties, coherent) = if host_visible
            && ctx
                .memory_type(
                    requirements,
                    wanted | vk::MemoryPropertyFlags::HOST_COHERENT,
                )
                .is_ok()
        {
            (
                wanted | vk::MemoryPropertyFlags::HOST_COHERENT,
                true,
            )
        } else {
            (wanted, false)
        };
        let type_index = ctx.memory_type(requirements, properties)?;

        let memory = match unsafe {
            ctx.device.allocate_memory(
                &vk::MemoryAllocateInfo::default()
                    .allocation_size(requirements.size)
                    .memory_type_index(type_index),
                None,
            )
        } {
            Ok(memory) => memory,
            Err(error) => {
                unsafe { ctx.device.destroy_buffer(buffer, None) };
                return Err(anyhow!("vkAllocateMemory failed: {error}"));
            }
        };
        unsafe { ctx.device.bind_buffer_memory(buffer, memory, 0) }
            .context("vkBindBufferMemory failed")?;

        Ok(Self {
            ctx: Arc::clone(ctx),
            buffer,
            memory,
            size,
            coherent,
        })
    }

    pub fn new_staging(ctx: &Arc<Context>, size: u64) -> Result<Self> {
        Self::new(
            ctx,
            size,
            vk::BufferUsageFlags::TRANSFER_SRC | vk::BufferUsageFlags::TRANSFER_DST,
            vk::MemoryPropertyFlags::HOST_VISIBLE,
        )
    }

    pub fn handle(&self) -> vk::Buffer {
        self.buffer
    }

    pub fn size(&self) -> u64 {
        self.size
    }

    pub fn upload(&self, data: &[u8]) -> Result<()> {
        if data.len() as u64 > self.size {
            return Err(anyhow!(
                "{} bytes do not fit in the {} byte buffer",
                data.len(),
                self.size
            ));
        }
        unsafe {
            let mapped = self
                .ctx
                .device
                .map_memory(self.memory, 0, self.size, vk::MemoryMapFlags::empty())
                .context("vkMapMemory failed")? as *mut u8;
            std::ptr::copy_nonoverlapping(data.as_ptr(), mapped, data.len());
            if !self.coherent {
                self.ctx
                    .device
                    .flush_mapped_memory_ranges(&[vk::MappedMemoryRange::default()
                        .memory(self.memory)
                        .offset(0)
                        .size(vk::WHOLE_SIZE)])
                    .context("flushing the staging buffer failed")?;
            }
            self.ctx.device.unmap_memory(self.memory);
        }
        Ok(())
    }

    pub fn download(&self) -> Result<Vec<u8>> {
        unsafe {
            let mapped = self
                .ctx
                .device
                .map_memory(self.memory, 0, self.size, vk::MemoryMapFlags::empty())
                .context("vkMapMemory failed")? as *const u8;
            if !self.coherent {
                self.ctx
                    .device
                    .invalidate_mapped_memory_ranges(&[vk::MappedMemoryRange::default()
                        .memory(self.memory)
                        .offset(0)
                        .size(vk::WHOLE_SIZE)])
                    .context("invalidating the readback buffer failed")?;
            }
            let mut bytes = vec![0u8; self.size as usize];
            std::ptr::copy_nonoverlapping(mapped, bytes.as_mut_ptr(), bytes.len());
            self.ctx.device.unmap_memory(self.memory);
            Ok(bytes)
        }
    }
}

impl Drop for Buffer {
    fn drop(&mut self) {
        unsafe {
            self.ctx.device.destroy_buffer(self.buffer, None);
            self.ctx.device.free_memory(self.memory, None);
        }
    }
}

/// Colour image plus its view; the render targets and the frame texture.
pub struct Image {
    ctx: Arc<Context>,
    image: vk::Image,
    memory: vk::DeviceMemory,
    view: vk::ImageView,
    pub width: u32,
    pub height: u32,
    pub format: vk::Format,
}

impl Image {
    pub fn new(
        ctx: &Arc<Context>,
        width: u32,
        height: u32,
        format: vk::Format,
        usage: vk::ImageUsageFlags,
        name: &CStr,
    ) -> Result<Self> {
        let width = width.max(1);
        let height = height.max(1);
        let create_info = vk::ImageCreateInfo::default()
            .image_type(vk::ImageType::TYPE_2D)
            .format(format)
            .extent(vk::Extent3D {
                width,
                height,
                depth: 1,
            })
            .mip_levels(1)
            .array_layers(1)
            .samples(vk::SampleCountFlags::TYPE_1)
            .tiling(vk::ImageTiling::OPTIMAL)
            .usage(usage)
            .sharing_mode(vk::SharingMode::EXCLUSIVE)
            .initial_layout(vk::ImageLayout::UNDEFINED);
        let image = unsafe { ctx.device.create_image(&create_info, None) }
            .with_context(|| format!("vkCreateImage failed ({name:?})"))?;

        let requirements = unsafe { ctx.device.get_image_memory_requirements(image) };
        let type_index = match ctx.memory_type(
            requirements,
            vk::MemoryPropertyFlags::DEVICE_LOCAL,
        ) {
            Ok(index) => index,
            Err(error) => {
                unsafe { ctx.device.destroy_image(image, None) };
                return Err(error);
            }
        };
        let memory = match unsafe {
            ctx.device.allocate_memory(
                &vk::MemoryAllocateInfo::default()
                    .allocation_size(requirements.size)
                    .memory_type_index(type_index),
                None,
            )
        } {
            Ok(memory) => memory,
            Err(error) => {
                unsafe { ctx.device.destroy_image(image, None) };
                return Err(anyhow!("vkAllocateMemory failed for {name:?}: {error}"));
            }
        };
        if let Err(error) = unsafe { ctx.device.bind_image_memory(image, memory, 0) } {
            unsafe {
                ctx.device.free_memory(memory, None);
                ctx.device.destroy_image(image, None);
            }
            return Err(anyhow!("vkBindImageMemory failed: {error}"));
        }

        let view_info = vk::ImageViewCreateInfo::default()
            .image(image)
            .view_type(vk::ImageViewType::TYPE_2D)
            .format(format)
            .subresource_range(
                vk::ImageSubresourceRange::default()
                    .aspect_mask(vk::ImageAspectFlags::COLOR)
                    .base_mip_level(0)
                    .level_count(1)
                    .base_array_layer(0)
                    .layer_count(1),
            );
        let view = match unsafe { ctx.device.create_image_view(&view_info, None) } {
            Ok(view) => view,
            Err(error) => {
                unsafe {
                    ctx.device.free_memory(memory, None);
                    ctx.device.destroy_image(image, None);
                }
                return Err(anyhow!("vkCreateImageView failed: {error}"));
            }
        };

        Ok(Self {
            ctx: Arc::clone(ctx),
            image,
            memory,
            view,
            width,
            height,
            format,
        })
    }

    pub fn handle(&self) -> vk::Image {
        self.image
    }

    pub fn view(&self) -> vk::ImageView {
        self.view
    }
}

impl Drop for Image {
    fn drop(&mut self) {
        unsafe {
            self.ctx.device.destroy_image_view(self.view, None);
            self.ctx.device.destroy_image(self.image, None);
            self.ctx.device.free_memory(self.memory, None);
        }
    }
}
