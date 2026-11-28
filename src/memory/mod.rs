//! Memory System - PS4 virtual memory management
//! 
//! The PS4 shares 8 GB of GDDR5 between CPU and GPU.
//! Virtual memory layout (user space):
//!
//! 0x0000_0000_0000 - 0x0000_7FFF_FFFF : User Space (2GB legacy)
//! 0x0001_0000_0000 - 0x003F_FFFF_FFFF : User Space Extended (256GB)
//! 0xFF00_0000_0000 - 0xFFFF_FFFF_FFFF : Kernel space (mapped, not reachable from user mode)

use anyhow::{Result, bail};
use tracing::{debug, warn};
use std::collections::BTreeMap;
use parking_lot::RwLock;

/// Page permission flags
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MemoryProtection {
    pub read: bool,
    pub write: bool,
    pub execute: bool,
}

impl MemoryProtection {
    pub const READ: Self = Self { read: true, write: false, execute: false };
    pub const READ_WRITE: Self = Self { read: true, write: true, execute: false };
    pub const READ_EXEC: Self = Self { read: true, write: false, execute: true };
    pub const ALL: Self = Self { read: true, write: true, execute: true };
    pub const NONE: Self = Self { read: false, write: false, execute: false };
}

/// A mapped memory region
#[derive(Debug)]
pub struct MemoryRegion {
    pub base: u64,
    pub size: u64,
    pub data: Vec<u8>,
    pub protection: MemoryProtection,
    pub name: String,
}

impl MemoryRegion {
    pub fn new(base: u64, size: u64, protection: MemoryProtection, name: &str) -> Self {
        Self {
            base,
            size,
            data: vec![0u8; size as usize],
            protection,
            name: name.to_string(),
        }
    }

    pub fn contains(&self, addr: u64) -> bool {
        addr >= self.base && addr < self.base + self.size
    }

    pub fn offset_of(&self, addr: u64) -> usize {
        (addr - self.base) as usize
    }
}

/// Memory management system
pub struct MemorySystem {
    /// Mapped regions (sorted by base address)
    regions: RwLock<BTreeMap<u64, MemoryRegion>>,
    
    /// Total virtual memory size
    total_size: u64,
    
    /// Next free address for mmap
    next_alloc: RwLock<u64>,
}

/// Base address for dynamic allocations
const ALLOC_BASE: u64 = 0x0000_0100_0000_0000;

impl MemorySystem {
    /// Creates the memory system with the given size
    pub fn new(total_size: u64) -> Result<Self> {
        let system = Self {
            regions: RwLock::new(BTreeMap::new()),
            total_size,
            next_alloc: RwLock::new(ALLOC_BASE),
        };

        // Map the main stack (8 MB)
        system.mmap(
            0x0000_0007_FFF8_0000,
            8 * 1024 * 1024,
            MemoryProtection::READ_WRITE,
            "main_stack",
        )?;

        debug!("💾 Memoria inizializzata: {} GB", total_size / 1024 / 1024 / 1024);
        Ok(system)
    }

    /// Maps a memory region
    pub fn mmap(
        &self,
        addr: u64,
        size: u64,
        protection: MemoryProtection,
        name: &str,
    ) -> Result<u64> {
        let mut regions = self.regions.write();
        
        // Page alignment (the PS4 uses 4 KB pages)
        let page_size = 4096u64;
        let aligned_addr = if addr == 0 {
            let mut next = self.next_alloc.write();
            let a = (*next + page_size - 1) & !(page_size - 1);
            *next = a + size;
            a
        } else {
            addr & !(page_size - 1)
        };
        
        let region = MemoryRegion::new(aligned_addr, size, protection, name);
        regions.insert(aligned_addr, region);
        
        debug!("mmap: {:#x} size={:#x} name={}", aligned_addr, size, name);
        Ok(aligned_addr)
    }

    /// Unmaps a memory region
    pub fn munmap(&self, addr: u64) -> Result<()> {
        let mut regions = self.regions.write();
        if regions.remove(&addr).is_none() {
            warn!("munmap: address {:#x} is not mapped", addr);
        }
        Ok(())
    }

    /// Reads bytes from virtual memory
    pub fn read_bytes(&self, addr: u64, len: usize) -> Result<Vec<u8>> {
        let regions = self.regions.read();
        
        for region in regions.values() {
            if region.contains(addr) {
                if !region.protection.read {
                    bail!("Accesso in lettura negato a {:#x}", addr);
                }
                let offset = region.offset_of(addr);
                let end = (offset + len).min(region.data.len());
                return Ok(region.data[offset..end].to_vec());
            }
        }
        
        bail!("Address is not mapped: {:#x}", addr)
    }

    /// Writes bytes to virtual memory
    pub fn write_bytes(&self, addr: u64, data: &[u8]) -> Result<()> {
        let mut regions = self.regions.write();
        
        for region in regions.values_mut() {
            if region.contains(addr) {
                if !region.protection.write {
                    bail!("Accesso in scrittura negato a {:#x}", addr);
                }
                let offset = region.offset_of(addr);
                let end = (offset + data.len()).min(region.data.len());
                region.data[offset..end].copy_from_slice(&data[..end - offset]);
                return Ok(());
            }
        }
        
        bail!("Address is not mapped for writing: {:#x}", addr)
    }

    /// Reads a u32 from memory
    pub fn read_u32(&self, addr: u64) -> Result<u32> {
        let bytes = self.read_bytes(addr, 4)?;
        Ok(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
    }

    /// Reads a u64 from memory
    pub fn read_u64(&self, addr: u64) -> Result<u64> {
        let bytes = self.read_bytes(addr, 8)?;
        Ok(u64::from_le_bytes(bytes.try_into().unwrap()))
    }

    /// Writes a u32 to memory
    pub fn write_u32(&self, addr: u64, val: u32) -> Result<()> {
        self.write_bytes(addr, &val.to_le_bytes())
    }

    /// Writes a u64 to memory
    pub fn write_u64(&self, addr: u64, val: u64) -> Result<()> {
        self.write_bytes(addr, &val.to_le_bytes())
    }

    /// Allocates memory in the virtual heap
    pub fn alloc(&self, size: u64) -> Result<u64> {
        self.mmap(0, size, MemoryProtection::READ_WRITE, "heap_alloc")
    }

    pub fn total_size(&self) -> u64 { self.total_size }
}
