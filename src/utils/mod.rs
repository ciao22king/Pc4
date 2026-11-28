//! Shared utilities

pub mod log;
pub mod math;

use std::time::{Instant, Duration};

/// Timer used for performance profiling
pub struct Timer {
    start: Instant,
    name: String,
}

impl Timer {
    pub fn start(name: &str) -> Self {
        Self { start: Instant::now(), name: name.to_string() }
    }
    
    pub fn elapsed(&self) -> Duration {
        self.start.elapsed()
    }
    
    pub fn elapsed_ms(&self) -> f64 {
        self.elapsed().as_secs_f64() * 1000.0
    }
}

impl Drop for Timer {
    fn drop(&mut self) {
        tracing::debug!("[Timer] {}: {:.2}ms", self.name, self.elapsed_ms());
    }
}

/// Rounds a value up to the next power of two
pub fn align_up(val: u64, align: u64) -> u64 {
    (val + align - 1) & !(align - 1)
}

pub fn align_down(val: u64, align: u64) -> u64 {
    val & !(align - 1)
}

/// Reads u16/u32/u64 from a little-endian slice
pub fn read_u16_le(data: &[u8], offset: usize) -> u16 {
    u16::from_le_bytes(data[offset..offset+2].try_into().unwrap_or([0;2]))
}

pub fn read_u32_le(data: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes(data[offset..offset+4].try_into().unwrap_or([0;4]))
}

pub fn read_u64_le(data: &[u8], offset: usize) -> u64 {
    u64::from_le_bytes(data[offset..offset+8].try_into().unwrap_or([0;8]))
}
