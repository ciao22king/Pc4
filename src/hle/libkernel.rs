//! HLE libkernel - the kernel calls titles make.
//!
//! Threads are still bookkeeping only: a title can create and start them, but
//! the CPU interpreter runs one thread, so a started thread never executes.
//! What is implemented here is behaviour a title can observe: the clock, sleeps
//! and the direct memory window.

use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tracing::debug;

use super::HleContext;
use crate::memory::MemoryProtection;

/// The PS4 lets an application map up to 4.5 GB of direct memory.
const DIRECT_MEMORY_LIMIT: u64 = 0x0001_2000_0000;

pub fn hle_get_process_time(_ctx: &HleContext, _args: &[u64]) -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_micros() as u64
}

pub fn hle_get_system_time(ctx: &HleContext, args: &[u64]) -> u64 {
    hle_get_process_time(ctx, args)
}

pub fn hle_usleep(_ctx: &HleContext, args: &[u64]) -> u64 {
    let micros = args.first().copied().unwrap_or(0).min(1_000_000);
    debug!("sceKernelUsleep({})", micros);
    std::thread::sleep(Duration::from_micros(micros));
    0
}

pub fn hle_sleep(_ctx: &HleContext, args: &[u64]) -> u64 {
    let seconds = args.first().copied().unwrap_or(0).min(10);
    debug!("sceKernelSleep({})", seconds);
    std::thread::sleep(Duration::from_secs(seconds));
    0
}

pub fn hle_create_thread(_ctx: &HleContext, args: &[u64]) -> u64 {
    let name = args.first().copied().unwrap_or(0);
    debug!("sceKernelCreateThread(name={:#x})", name);
    // Handles are opaque to the guest; the emulator has no scheduler yet.
    1
}

pub fn hle_start_thread(_ctx: &HleContext, args: &[u64]) -> u64 {
    debug!("sceKernelStartThread({})", args.first().copied().unwrap_or(0));
    0
}

pub fn hle_delete_thread(_ctx: &HleContext, args: &[u64]) -> u64 {
    debug!("sceKernelDeleteThread({})", args.first().copied().unwrap_or(0));
    0
}

/// Reserves the direct memory window a title asks for at start-up.
///
/// Returning a fixed address made every title share the same pages, so two
/// allocations overlapped. This maps the requested size for real.
pub fn hle_alloc_main_memory(ctx: &HleContext, args: &[u64]) -> u64 {
    let size = args.first().copied().unwrap_or(0);
    debug!("sceKernelAllocateMainDirectMemory({})", size);

    if size == 0 || size > DIRECT_MEMORY_LIMIT {
        return 0;
    }

    let size = (size + 0xFFF) & !0xFFF;
    ctx.memory()
        .mmap(0, size, MemoryProtection::READ_WRITE, "direct_memory")
        .unwrap_or_default()
}

/// Maps direct memory the guest already allocated into its address space.
pub fn hle_map_direct_memory(ctx: &HleContext, args: &[u64]) -> u64 {
    let addr = args.first().copied().unwrap_or(0);
    let size = args.get(1).copied().unwrap_or(0);
    debug!("sceKernelMapDirectMemory({:#x}, {})", addr, size);

    if size == 0 {
        return u64::MAX; // SCE_KERNEL_ERROR_EINVAL
    }

    ctx.memory()
        .mmap(addr, size, MemoryProtection::READ_WRITE, "mapped_direct")
        .unwrap_or(u64::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::memory::MemorySystem;
    use std::sync::Arc;

    fn context() -> HleContext {
        let memory = Arc::new(MemorySystem::new(64 * 1024 * 1024).unwrap());
        HleContext::new(memory).unwrap()
    }

    #[test]
    fn direct_memory_allocations_do_not_overlap() {
        let ctx = context();

        let first = hle_alloc_main_memory(&ctx, &[0x10_0000]);
        let second = hle_alloc_main_memory(&ctx, &[0x10_0000]);

        assert_ne!(first, 0);
        assert_ne!(second, 0);
        assert_ne!(first, second, "two allocations must not share pages");
        assert!(second >= first + 0x10_0000);
    }

    #[test]
    fn direct_memory_is_page_aligned_and_writable() {
        let ctx = context();
        let base = hle_alloc_main_memory(&ctx, &[0x1234]);

        assert_eq!(base % 0x1000, 0);
        ctx.memory().write_bytes(base, b"ok").unwrap();
        assert_eq!(ctx.memory().read_bytes(base, 2).unwrap(), b"ok".to_vec());
    }

    #[test]
    fn an_impossible_allocation_fails() {
        let ctx = context();
        assert_eq!(hle_alloc_main_memory(&ctx, &[0]), 0);
        assert_eq!(hle_alloc_main_memory(&ctx, &[u64::MAX]), 0);
    }

    #[test]
    fn process_time_is_monotonic_and_non_zero() {
        let ctx = context();
        let first = hle_get_process_time(&ctx, &[]);
        let second = hle_get_process_time(&ctx, &[]);

        assert!(first > 0);
        assert!(second >= first);
    }
}
