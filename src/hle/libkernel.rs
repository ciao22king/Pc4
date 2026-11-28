//! HLE libkernel - Funzioni kernel PS4 (HLE)
//! Reimplementazione indipendente

use tracing::debug;
use std::time::{SystemTime, UNIX_EPOCH};

pub fn hle_get_process_time(_args: &[u64]) -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_micros() as u64
}

pub fn hle_get_system_time(_args: &[u64]) -> u64 {
    hle_get_process_time(_args)
}

pub fn hle_usleep(args: &[u64]) -> u64 {
    let us = args.get(0).copied().unwrap_or(0);
    debug!("sceKernelUsleep({})", us);
    std::thread::sleep(std::time::Duration::from_micros(us));
    0
}

pub fn hle_sleep(args: &[u64]) -> u64 {
    let secs = args.get(0).copied().unwrap_or(0);
    debug!("sceKernelSleep({})", secs);
    std::thread::sleep(std::time::Duration::from_secs(secs));
    0
}

pub fn hle_create_thread(args: &[u64]) -> u64 {
    debug!("sceKernelCreateThread(handle={:#x})", args.get(0).copied().unwrap_or(0));
    // TODO: crea thread virtuale
    1 // thread handle
}

pub fn hle_start_thread(args: &[u64]) -> u64 {
    debug!("sceKernelStartThread({})", args.get(0).copied().unwrap_or(0));
    0
}

pub fn hle_delete_thread(args: &[u64]) -> u64 {
    debug!("sceKernelDeleteThread({})", args.get(0).copied().unwrap_or(0));
    0
}

pub fn hle_alloc_main_memory(args: &[u64]) -> u64 {
    let size = args.get(0).copied().unwrap_or(0);
    debug!("sceKernelAllocateMainDirectMemory({})", size);
    // PS4 ha 4.5 GB per le applicazioni
    0x0001_0000_0000 // base address placeholder
}

pub fn hle_map_direct_memory(args: &[u64]) -> u64 {
    debug!("sceKernelMapDirectMemory({:#x})", args.get(0).copied().unwrap_or(0));
    0
}
