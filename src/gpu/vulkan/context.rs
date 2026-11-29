//! Vulkan instance, physical device and queue.
//!
//! The loader is opened at run time, so a build needs no Vulkan SDK and a
//! machine without a driver still starts (the caller decides what to do when
//! [`Context::new`] fails). On macOS the packaged bundle ships MoltenVK and it
//! is loaded directly: MoltenVK exports the Vulkan entry points itself.

use anyhow::{anyhow, Context as _, Result};
use ash::vk;
use std::ffi::{CStr, CString};
use std::path::PathBuf;
use std::sync::Arc;

/// What the tuned device can do, printed by `--gpu-info`.
#[derive(Debug, Clone)]
pub struct DeviceReport {
    pub loader: String,
    pub device_name: String,
    pub device_type: String,
    pub api_version: u32,
    pub driver_name: String,
    pub driver_info: String,
    pub driver_version: u32,
    pub queue_family: u32,
    pub vendor_id: u32,
    pub device_id: u32,
    pub max_image_dimension: u32,
    pub max_framebuffer: (u32, u32),
    pub sampler_anisotropy: bool,
    pub memory_heaps: Vec<String>,
}

impl DeviceReport {
    pub fn api_version_string(&self) -> String {
        version_string(self.api_version)
    }

    pub fn driver_version_string(&self) -> String {
        version_string(self.driver_version)
    }
}

impl std::fmt::Display for DeviceReport {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        writeln!(f, "  Vulkan      {}", self.api_version_string())?;
        writeln!(f, "  device      {}", self.device_name)?;
        writeln!(f, "  type        {}", self.device_type)?;
        writeln!(f, "  driver      {} {}", self.driver_name, self.driver_info)?;
        writeln!(f, "  driver ver  {}", self.driver_version_string())?;
        writeln!(f, "  vendor      {:#06x}", self.vendor_id)?;
        writeln!(f, "  device id   {:#06x}", self.device_id)?;
        writeln!(f, "  queue       family {}", self.queue_family)?;
        writeln!(f, "  image       up to {} px", self.max_image_dimension)?;
        writeln!(
            f,
            "  framebuffer up to {}x{}",
            self.max_framebuffer.0, self.max_framebuffer.1
        )?;
        write!(f, "  loader      {}", self.loader)?;
        for heap in &self.memory_heaps {
            write!(f, "\n              {heap}")?;
        }
        Ok(())
    }
}

fn version_string(version: u32) -> String {
    format!(
        "{}.{}.{}",
        vk::api_version_major(version),
        vk::api_version_minor(version),
        vk::api_version_patch(version)
    )
}

fn device_type_name(device_type: vk::PhysicalDeviceType) -> &'static str {
    match device_type {
        vk::PhysicalDeviceType::DISCRETE_GPU => "discrete GPU",
        vk::PhysicalDeviceType::INTEGRATED_GPU => "integrated GPU",
        vk::PhysicalDeviceType::VIRTUAL_GPU => "virtual GPU",
        vk::PhysicalDeviceType::CPU => "software rasteriser",
        _ => "other",
    }
}

/// Preferred position of a device type: a discrete card first, the software
/// rasteriser last, so a CI runner with lavapipe still gets a real device.
fn device_type_rank(device_type: vk::PhysicalDeviceType) -> u32 {
    match device_type {
        vk::PhysicalDeviceType::DISCRETE_GPU => 0,
        vk::PhysicalDeviceType::INTEGRATED_GPU => 1,
        vk::PhysicalDeviceType::VIRTUAL_GPU => 2,
        vk::PhysicalDeviceType::CPU => 4,
        _ => 3,
    }
}

/// Device-local memory, used to break ties between devices of the same type.
fn device_local_memory(memory: &vk::PhysicalDeviceMemoryProperties) -> u64 {
    (0..memory.memory_heap_count)
        .filter(|&heap| {
            memory.memory_types_as_slice()[..memory.memory_type_count as usize]
                .iter()
                .any(|t| {
                    t.heap_index == heap
                        && t.property_flags.contains(vk::MemoryPropertyFlags::DEVICE_LOCAL)
                })
        })
        .map(|heap| memory.memory_heaps[heap as usize].size)
        .max()
        .unwrap_or(0)
}

/// Opens the Vulkan loader. `PC4_VULKAN_LIBRARY` pins one explicitly; the macOS
/// bundle next to the executable is tried before the system loader.
fn load_entry() -> Result<(ash::Entry, String)> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Some(path) = std::env::var_os("PC4_VULKAN_LIBRARY") {
        candidates.push(PathBuf::from(path));
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join("../Frameworks/libMoltenVK.dylib"));
            candidates.push(dir.join("libMoltenVK.dylib"));
        }
    }
    candidates.push(PathBuf::from("libMoltenVK.dylib"));

    let mut errors = Vec::new();
    for candidate in candidates.iter().filter(|path| path.exists()) {
        match unsafe { ash::Entry::load_from(candidate.as_os_str()) } {
            Ok(entry) => return Ok((entry, candidate.display().to_string())),
            Err(error) => errors.push(format!("{}: {error}", candidate.display())),
        }
    }

    match unsafe { ash::Entry::load() } {
        Ok(entry) => Ok((entry, "system loader".to_string())),
        Err(error) => {
            let detail = if errors.is_empty() {
                String::new()
            } else {
                format!(" ({})", errors.join("; "))
            };
            Err(anyhow!(
                "no Vulkan loader: install the GPU driver, or point PC4_VULKAN_LIBRARY at \
                 libvulkan.so.1 / vulkan-1.dll / libMoltenVK.dylib: {error}{detail}"
            ))
        }
    }
}

/// Instance extensions the loader offers and the emulator wants.
fn wanted_instance_extensions(available: &[vk::ExtensionProperties]) -> Vec<&'static CStr> {
    let has = |name: &CStr| {
        available
            .iter()
            .any(|ext| ext.extension_name_as_c_str() == Ok(name))
    };

    let mut wanted = Vec::new();
    if has(vk::KHR_PORTABILITY_ENUMERATION_NAME) {
        wanted.push(vk::KHR_PORTABILITY_ENUMERATION_NAME);
    }
    wanted
}

/// A live instance, tuned device and its graphics queue.
pub struct Context {
    /// The loader must outlive the instance it created.
    _entry: ash::Entry,
    pub instance: ash::Instance,
    pub physical_device: vk::PhysicalDevice,
    pub device: ash::Device,
    pub queue: vk::Queue,
    pub queue_family: u32,
    pub memory_properties: vk::PhysicalDeviceMemoryProperties,
    pub report: DeviceReport,
}

impl Context {
    pub fn new(application: &str) -> Result<Arc<Self>> {
        let (entry, loader) = load_entry()?;

        let available = unsafe { entry.enumerate_instance_extension_properties(None) }
            .context("cannot list the Vulkan instance extensions")?;
        let extensions = wanted_instance_extensions(&available);
        let extension_pointers: Vec<*const std::os::raw::c_char> =
            extensions.iter().map(|name| name.as_ptr()).collect();

        let application_name = CString::new(application)?;
        let app_info = vk::ApplicationInfo::default()
            .application_name(&application_name)
            .application_version(vk::make_api_version(0, 0, 1, 0))
            .engine_name(c"Pc4")
            .engine_version(vk::make_api_version(0, 0, 1, 0))
            .api_version(vk::API_VERSION_1_1);
        let mut create_info = vk::InstanceCreateInfo::default()
            .application_info(&app_info)
            .enabled_extension_names(&extension_pointers);
        if extensions.contains(&vk::KHR_PORTABILITY_ENUMERATION_NAME) {
            create_info = create_info.flags(vk::InstanceCreateFlags::ENUMERATE_PORTABILITY_KHR);
        }

        let instance = unsafe { entry.create_instance(&create_info, None) }
            .context("vkCreateInstance failed")?;

        let physical_devices = match unsafe { instance.enumerate_physical_devices() } {
            Ok(devices) => devices,
            Err(error) => {
                unsafe { instance.destroy_instance(None) };
                return Err(anyhow!(
                    "no Vulkan physical device: is the GPU driver installed? ({error})"
                ));
            }
        };
        if physical_devices.is_empty() {
            unsafe { instance.destroy_instance(None) };
            return Err(anyhow!(
                "no Vulkan physical device: is the GPU driver installed?"
            ));
        }

        let mut best: Option<(
            u32,
            u64,
            vk::PhysicalDevice,
            vk::PhysicalDeviceProperties,
            vk::PhysicalDeviceMemoryProperties,
        )> = None;
        for physical_device in physical_devices {
            let properties = unsafe { instance.get_physical_device_properties(physical_device) };
            let memory = unsafe { instance.get_physical_device_memory_properties(physical_device) };
            let rank = device_type_rank(properties.device_type);
            let vram = device_local_memory(&memory);
            let better = match &best {
                None => true,
                Some((best_rank, best_vram, ..)) => {
                    rank < *best_rank || (rank == *best_rank && vram > *best_vram)
                }
            };
            if better {
                best = Some((rank, vram, physical_device, properties, memory));
            }
        }
        let (_, _, physical_device, properties, memory_properties) =
            best.ok_or_else(|| anyhow!("no usable Vulkan physical device"))?;

        let queue_family = unsafe {
            instance.get_physical_device_queue_family_properties(physical_device)
        }
        .iter()
        .position(|family| {
            family.queue_flags.contains(vk::QueueFlags::GRAPHICS) && family.queue_count > 0
        })
        .ok_or_else(|| anyhow!("the Vulkan device has no graphics queue"))?
            as u32;

        let priorities = [1.0f32];
        let queue_create_info = [vk::DeviceQueueCreateInfo::default()
            .queue_family_index(queue_family)
            .queue_priorities(&priorities)];
        let device_create_info =
            vk::DeviceCreateInfo::default().queue_create_infos(&queue_create_info);
        let device = match unsafe { instance.create_device(physical_device, &device_create_info, None) }
        {
            Ok(device) => device,
            Err(error) => {
                unsafe { instance.destroy_instance(None) };
                return Err(anyhow!("vkCreateDevice failed: {error}"));
            }
        };
        let queue = unsafe { device.get_device_queue(queue_family, 0) };

        let features = unsafe { instance.get_physical_device_features(physical_device) };

        let mut driver_properties = vk::PhysicalDeviceDriverProperties::default();
        let mut properties2 =
            vk::PhysicalDeviceProperties2::default().push_next(&mut driver_properties);
        unsafe { instance.get_physical_device_properties2(physical_device, &mut properties2) };

        let memory_heaps = (0..memory_properties.memory_heap_count)
            .map(|heap| {
                let size = memory_properties.memory_heaps[heap as usize].size;
                let local = memory_properties.memory_heaps[heap as usize]
                    .flags
                    .contains(vk::MemoryHeapFlags::DEVICE_LOCAL);
                format!(
                    "heap {heap}: {:.0} MiB{}",
                    size as f64 / (1024.0 * 1024.0),
                    if local { " device-local" } else { "" }
                )
            })
            .collect();

        let report = DeviceReport {
            loader,
            device_name: c_string(&properties.device_name),
            device_type: device_type_name(properties.device_type).to_string(),
            api_version: properties.api_version,
            driver_name: c_string(&driver_properties.driver_name),
            driver_info: c_string(&driver_properties.driver_info),
            driver_version: properties.driver_version,
            queue_family,
            vendor_id: properties.vendor_id,
            device_id: properties.device_id,
            max_image_dimension: properties.limits.max_image_dimension2_d,
            max_framebuffer: (
                properties.limits.max_framebuffer_width,
                properties.limits.max_framebuffer_height,
            ),
            sampler_anisotropy: features.sampler_anisotropy == vk::TRUE,
            memory_heaps,
        };

        Ok(Arc::new(Self {
            _entry: entry,
            instance,
            physical_device,
            device,
            queue,
            queue_family,
            memory_properties,
            report,
        }))
    }

    /// Memory type that satisfies both the resource requirements and the
    /// properties the caller needs.
    pub fn memory_type(
        &self,
        requirements: vk::MemoryRequirements,
        wanted: vk::MemoryPropertyFlags,
    ) -> Result<u32> {
        let types = self.memory_properties.memory_types_as_slice();
        (0..self.memory_properties.memory_type_count)
            .find(|&index| {
                requirements.memory_type_bits & (1 << index) != 0
                    && types[index as usize].property_flags.contains(wanted)
            })
            .ok_or_else(|| {
                anyhow!(
                    "no Vulkan memory type with flags {:#x} for a {} byte allocation",
                    wanted.as_raw(),
                    requirements.size
                )
            })
    }

    /// Runs `command_buffer` on the graphics queue and waits for the fence.
    pub fn submit_and_wait(&self, command_buffer: vk::CommandBuffer, fence: vk::Fence) -> Result<()> {
        let command_buffers = [command_buffer];
        let submit = vk::SubmitInfo::default().command_buffers(&command_buffers);
        unsafe {
            self.device.reset_fences(&[fence])?;
            self.device
                .queue_submit(self.queue, &[submit], fence)
                .context("vkQueueSubmit failed")?;
            self.device
                .wait_for_fences(&[fence], true, u64::MAX)
                .context("waiting for the GPU timed out")?;
        }
        Ok(())
    }
}

impl Drop for Context {
    fn drop(&mut self) {
        unsafe {
            let _ = self.device.device_wait_idle();
            self.device.destroy_device(None);
            self.instance.destroy_instance(None);
        }
    }
}

fn c_string(buffer: &[std::os::raw::c_char]) -> String {
    if buffer.is_empty() || buffer[0] == 0 {
        return String::new();
    }
    unsafe { CStr::from_ptr(buffer.as_ptr()) }
        .to_string_lossy()
        .into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn device_types_rank_gpus_before_software() {
        assert!(
            device_type_rank(vk::PhysicalDeviceType::DISCRETE_GPU)
                < device_type_rank(vk::PhysicalDeviceType::INTEGRATED_GPU)
        );
        assert!(
            device_type_rank(vk::PhysicalDeviceType::INTEGRATED_GPU)
                < device_type_rank(vk::PhysicalDeviceType::CPU)
        );
    }

    #[test]
    fn versions_print_as_three_numbers() {
        assert_eq!(version_string(vk::make_api_version(0, 1, 3, 290)), "1.3.290");
        assert_eq!(version_string(vk::API_VERSION_1_1), "1.1.0");
    }

    #[test]
    fn c_strings_stop_at_the_terminator() {
        let text: Vec<std::os::raw::c_char> =
            b"lavapipe\0ignored".iter().map(|byte| *byte as _).collect();
        assert_eq!(c_string(&text), "lavapipe");
        assert_eq!(c_string(&[]), "");
    }
}
