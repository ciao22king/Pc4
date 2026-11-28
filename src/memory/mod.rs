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

        debug!("Memory initialised: {} GB", total_size / 1024 / 1024 / 1024);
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

    /// Updates the protection of every mapped region overlapping the range.
    ///
    /// The PS4 (like FreeBSD) allows mprotect on a range that is only partially
    /// mapped, so only the overlap is checked and updated.
    pub fn protect(&self, addr: u64, len: u64, protection: MemoryProtection) -> Result<()> {
        if len == 0 {
            bail!("mprotect: empty range at {:#x}", addr);
        }

        let page_size = 4096u64;
        let start = addr & !(page_size - 1);
        let end = (addr + len + page_size - 1) & !(page_size - 1);
        let mut regions = self.regions.write();
        let mut touched = 0u64;

        for region in regions.values_mut() {
            let region_start = region.base;
            let region_end = region.base + region.size;
            if region_start < end && start < region_end {
                region.protection = protection;
                touched += region_end.min(end) - region_start.max(start);
            }
        }

        if touched == 0 {
            bail!("mprotect: {:#x}..{:#x} is not mapped", start, end);
        }

        debug!(
            "mprotect: {:#x} len {:#x} -> r={} w={} x={}",
            start, len, protection.read, protection.write, protection.execute
        );
        Ok(())
    }

    /// Unmaps `len` bytes starting at `addr`, splitting regions if needed.
    ///
    /// Guest code is free to unmap part of a mapping, so removing only whole
    /// regions would leak or, worse, free memory the guest still uses.
    pub fn munmap_range(&self, addr: u64, len: u64) -> Result<()> {
        if len == 0 {
            bail!("munmap: empty range at {:#x}", addr);
        }

        let page_size = 4096u64;
        let start = addr & !(page_size - 1);
        let end = (addr + len + page_size - 1) & !(page_size - 1);
        let mut regions = self.regions.write();

        let overlapping: Vec<u64> = regions
            .values()
            .filter(|region| region.base < end && start < region.base + region.size)
            .map(|region| region.base)
            .collect();

        if overlapping.is_empty() {
            bail!("munmap: {:#x}..{:#x} is not mapped", start, end);
        }

        for base in overlapping {
            let region = regions.remove(&base).expect("region listed above");
            let region_end = region.base + region.size;
            let cut_start = start.max(region.base);
            let cut_end = end.min(region_end);

            if region.base < cut_start {
                let size = cut_start - region.base;
                let mut head = MemoryRegion::new(region.base, size, region.protection, &region.name);
                head.data.copy_from_slice(&region.data[..size as usize]);
                regions.insert(head.base, head);
            }

            if cut_end < region_end {
                let offset = (cut_end - region.base) as usize;
                let size = region_end - cut_end;
                let mut tail = MemoryRegion::new(
                    cut_end,
                    size,
                    region.protection,
                    &format!("{}+", region.name),
                );
                tail.data.copy_from_slice(&region.data[offset..]);
                regions.insert(tail.base, tail);
            }
        }

        debug!("munmap: {:#x} len {:#x}", start, len);
        Ok(())
    }

    /// Protection of the region containing `addr`, if it is mapped.
    pub fn protection_at(&self, addr: u64) -> Option<MemoryProtection> {
        self.regions
            .read()
            .values()
            .find(|region| region.contains(addr))
            .map(|region| region.protection)
    }

    /// Reads bytes from virtual memory.
    ///
    /// A read may span several regions (the stack guard page check, for
    /// instance), so the bytes are gathered region by region instead of being
    /// silently truncated at the first boundary.
    pub fn read_bytes(&self, addr: u64, len: usize) -> Result<Vec<u8>> {
        let mut out = vec![0u8; len];
        self.read_bytes_into(addr, &mut out)?;
        Ok(out)
    }

    /// Reads guest memory into an existing buffer.
    pub fn read_bytes_into(&self, addr: u64, out: &mut [u8]) -> Result<()> {
        let regions = self.regions.read();
        let mut cursor = addr;
        let mut done = 0usize;

        while done < out.len() {
            let region = regions
                .values()
                .find(|region| region.contains(cursor))
                .ok_or_else(|| anyhow::anyhow!("Read from unmapped address {:#x}", cursor))?;

            if !region.protection.read {
                bail!("Read access denied at {:#x} (region {})", cursor, region.name);
            }

            let offset = region.offset_of(cursor);
            let take = (region.size as usize - offset).min(out.len() - done);
            out[done..done + take].copy_from_slice(&region.data[offset..offset + take]);
            done += take;
            cursor += take as u64;
        }

        Ok(())
    }

    /// Writes bytes to virtual memory, across region boundaries if needed.
    pub fn write_bytes(&self, addr: u64, data: &[u8]) -> Result<()> {
        let mut regions = self.regions.write();
        let mut cursor = addr;
        let mut done = 0usize;

        while done < data.len() {
            let region = regions
                .values_mut()
                .find(|region| region.contains(cursor))
                .ok_or_else(|| anyhow::anyhow!("Write to unmapped address {:#x}", cursor))?;

            if !region.protection.write {
                bail!("Write access denied at {:#x} (region {})", cursor, region.name);
            }

            let offset = region.offset_of(cursor);
            let take = (region.size as usize - offset).min(data.len() - done);
            region.data[offset..offset + take].copy_from_slice(&data[done..done + take]);
            done += take;
            cursor += take as u64;
        }

        Ok(())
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
