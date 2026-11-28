//! Game Loader - loads ELF and PKG files
//! 
//! Supported:
//! - Homebrew ELF (unencrypted)
//! - Decrypted PKG files (personal dumps)
//! - SELF/EBOOT.BIN (signed PS4 ELF - personal dumps only)
//! 
//! Not supported:
//! - PKG files with active Sony DRM
//! - Files signed with Sony keys; the private key is not available

use anyhow::{Result, bail};
use tracing::{info, debug, warn};
use std::path::Path;
use std::fs;
use std::sync::Arc;

use crate::memory::{MemorySystem, MemoryProtection};
use crate::kernel::Kernel;

/// Executable file type
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ExecutableType {
    /// Standard ELF (homebrew)
    Elf,
    /// SELF - Signed ELF PS4 (dump personale)
    Self_,
    /// PKG package (decriptato)
    Pkg,
    /// Unknown
    Unknown,
}

pub struct GameLoader {
    memory: Arc<MemorySystem>,
    kernel: Arc<Kernel>,
}

impl GameLoader {
    pub fn new(memory: Arc<MemorySystem>, kernel: Arc<Kernel>) -> Self {
        Self { memory, kernel }
    }

    /// Loads a PS4 game or application
    pub fn load(&self, path: &Path) -> Result<u64> {
        info!("Loading: {:?}", path);
        
        let data = fs::read(path)?;
        
        let exe_type = self.detect_type(&data);
        info!("File type: {:?}", exe_type);
        
        match exe_type {
            ExecutableType::Elf => self.load_elf(&data),
            ExecutableType::Self_ => self.load_self(&data),
            ExecutableType::Pkg => self.load_pkg(path, &data),
            ExecutableType::Unknown => {
                bail!("Unrecognised file format: {:?}", path)
            }
        }
    }

    /// Detects the file type from its header
    fn detect_type(&self, data: &[u8]) -> ExecutableType {
        if data.len() < 4 { return ExecutableType::Unknown; }
        
        match &data[0..4] {
            b"\x7fELF"             => ExecutableType::Elf,
            b"\x4f\x15\x3d\x1d"   => ExecutableType::Self_,  // SELF magic
            b"\x7f\x43\x4e\x54"   => ExecutableType::Pkg,    // PKG magic
            _ => ExecutableType::Unknown,
        }
    }

    /// Loads a standard ELF (PS4 homebrew)
    fn load_elf(&self, data: &[u8]) -> Result<u64> {
        info!("Parsing ELF...");
        
        // Check the ELF magic
        if &data[0..4] != b"\x7fELF" {
            bail!("Invalid ELF magic");
        }
        
        // ELF header (64-bit, little-endian)
        if data[4] != 2 { bail!("ELF file must be 64-bit"); }
        if data[5] != 1 { bail!("ELF file must be little-endian"); }
        
        // e_entry: entry point (offset 24 in ELF64)
        let entry = u64::from_le_bytes(data[24..32].try_into()?);
        
        // e_phoff: program header table offset (offset 32)
        let phoff = u64::from_le_bytes(data[32..40].try_into()?) as usize;
        
        // e_phentsize: program header entry size (offset 54)
        let phentsize = u16::from_le_bytes(data[54..56].try_into()?) as usize;
        
        // e_phnum: number of program headers (offset 56)
        let phnum = u16::from_le_bytes(data[56..58].try_into()?) as usize;
        
        info!("ELF: entry={:#x}, {} program headers", entry, phnum);
        
        // Load the PT_LOAD segments
        for i in 0..phnum {
            let ph_offset = phoff + i * phentsize;
            if ph_offset + phentsize > data.len() { break; }
            
            let ph = &data[ph_offset..ph_offset + phentsize];
            
            let p_type = u32::from_le_bytes(ph[0..4].try_into()?);
            let p_flags = u32::from_le_bytes(ph[4..8].try_into()?);
            let p_offset = u64::from_le_bytes(ph[8..16].try_into()?) as usize;
            let p_vaddr = u64::from_le_bytes(ph[16..24].try_into()?);
            let p_filesz = u64::from_le_bytes(ph[32..40].try_into()?) as usize;
            let p_memsz = u64::from_le_bytes(ph[40..48].try_into()?);
            
            if p_type != 1 { continue; } // PT_LOAD = 1
            
            let prot = MemoryProtection {
                read: (p_flags & 0x4) != 0,
                write: (p_flags & 0x2) != 0,
                execute: (p_flags & 0x1) != 0,
            };
            
            debug!(
                "PT_LOAD: vaddr={:#x} size={:#x} flags=rwx:{}{}{}", 
                p_vaddr, p_memsz,
                if prot.read { "r" } else { "-" },
                if prot.write { "w" } else { "-" },
                if prot.execute { "x" } else { "-" },
            );
            
            // Map the segment into virtual memory
            self.memory.mmap(p_vaddr, p_memsz, prot, "elf_segment")?;
            
            // Copy the file data into memory
            if p_filesz > 0 {
                let seg_data = &data[p_offset..p_offset + p_filesz.min(data.len() - p_offset)];
                self.memory.write_bytes(p_vaddr, seg_data)?;
            }
        }
        
        info!("✅ ELF caricato. Entry point: {:#x}", entry);
        Ok(entry)
    }

    /// Loads a SELF (signed ELF) file
    fn load_self(&self, data: &[u8]) -> Result<u64> {
        info!("Parsing SELF...");
        
        // SELF header
        // Offset 0: magic 0x4F153D1D
        // Offset 4: version
        // Offset 8: flags
        // Offset 16: offset of the ELF inside the SELF
        
        if data.len() < 32 {
            bail!("SELF file is too small");
        }
        
        // The SELF embeds an ELF image
        // Offset of the inner ELF (usually 0x100 or similar)
        // This varies for retail games, which need Sony keys and are unsupported
        // For homebrew signed with public keys the offset is 0x100
        
        let elf_offset = 0x100usize;
        
        if elf_offset >= data.len() {
            bail!("SELF file is invalid or encrypted with Sony keys, which are not supported");
        }
        
        let elf_data = &data[elf_offset..];
        
        if elf_data.len() >= 4 && &elf_data[0..4] == b"\x7fELF" {
            self.load_elf(elf_data)
        } else {
            bail!("Encrypted SELF: this file needs proprietary Sony keys. \
                   Only homebrew and decrypted personal dumps are supported.")
        }
    }

    /// Loads a PKG (PS4 package)
    fn load_pkg(&self, path: &Path, data: &[u8]) -> Result<u64> {
        info!("Parsing PKG...");
        
        // PKG format header
        // Offset 0:  magic 0x7f434e54
        // Offset 4:  flags
        // Offset 8:  unk
        // Offset 12: file count
        // Offset 16: entry count
        // ...
        
        if data.len() < 0x1000 {
            bail!("PKG file is too small or corrupted");
        }
        
        // Check whether the PKG is encrypted (retail) or decrypted (personal dump)
        // Retail PKGs encrypt the data section with AES-128-CBC
        // using Sony keys -> not supported
        
        // This implementation only accepts PKGs with decrypted content
        // (for example produced by open-source toolkits for homebrew)
        
        // Extract eboot.bin from the PKG
        let game_dir = path.parent().unwrap_or(Path::new("."));
        let eboot_path = game_dir.join("eboot.bin");
        
        if eboot_path.exists() {
            info!("Found eboot.bin, loading it");
            let eboot_data = fs::read(&eboot_path)?;
            return self.load_self(&eboot_data);
        }
        
        // Look for eboot.bin inside the PKG
        warn!("PKG extraction is not implemented yet; look for eboot.bin next to the archive");
        bail!("Extract eboot.bin from the PKG manually and try again")
    }
}
