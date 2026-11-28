//! GPU Command Processor - PM4 packet parsing

use anyhow::Result;
use tracing::debug;

pub struct CommandProcessor {
    ring_buffer: Vec<u32>,
    read_ptr: usize,
}

impl CommandProcessor {
    pub fn new(size: usize) -> Self {
        Self {
            ring_buffer: vec![0u32; size],
            read_ptr: 0,
        }
    }

    pub fn submit(&mut self, data: &[u32]) {
        // TODO: ring buffer DMA
        debug!("CP submit: {} dwords", data.len());
    }
}
