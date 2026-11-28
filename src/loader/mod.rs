//! Game Loader - Carica ELF e PKG
//! 
//! Supporta:
//! - ELF homebrew (non criptati)
//! - PKG decriptati (dump personali)
//! - SELF/EBOOT.BIN (formato PS4 ELF firmato - solo dump personali)
//! 
//! NON supporta:
//! - File PKG con DRM Sony attivo
//! - File firmati con chiavi Sony (senza la chiave privata di Sony)

use anyhow::{Result, bail};
use tracing::{info, debug, warn};
use std::path::Path;
use std::fs;
use std::sync::Arc;
use parking_lot::RwLock;

use crate::memory::{MemorySystem, MemoryProtection};
use crate::kernel::Kernel;

/// Tipo di file eseguibile
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ExecutableType {
    /// ELF standard (homebrew)
    Elf,
    /// SELF - Signed ELF PS4 (dump personale)
    Self_,
    /// PKG package (decriptato)
    Pkg,
    /// Sconosciuto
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

    /// Carica un gioco/applicazione PS4
    pub fn load(&self, path: &Path) -> Result<u64> {
        info!("Caricamento: {:?}", path);
        
        let data = fs::read(path)?;
        
        let exe_type = self.detect_type(&data);
        info!("Tipo file: {:?}", exe_type);
        
        match exe_type {
            ExecutableType::Elf => self.load_elf(&data),
            ExecutableType::Self_ => self.load_self(&data),
            ExecutableType::Pkg => self.load_pkg(path, &data),
            ExecutableType::Unknown => {
                bail!("Formato file non riconosciuto: {:?}", path)
            }
        }
    }

    /// Detecta il tipo di file dall'header
    fn detect_type(&self, data: &[u8]) -> ExecutableType {
        if data.len() < 4 { return ExecutableType::Unknown; }
        
        match &data[0..4] {
            b"\x7fELF"             => ExecutableType::Elf,
            b"\x4f\x15\x3d\x1d"   => ExecutableType::Self_,  // SELF magic
            b"\x7f\x43\x4e\x54"   => ExecutableType::Pkg,    // PKG magic
            _ => ExecutableType::Unknown,
        }
    }

    /// Carica ELF standard (homebrew PS4)
    fn load_elf(&self, data: &[u8]) -> Result<u64> {
        info!("Parsing ELF...");
        
        // Verifica ELF magic
        if &data[0..4] != b"\x7fELF" {
            bail!("ELF magic non valido");
        }
        
        // ELF header (64-bit, little-endian)
        if data[4] != 2 { bail!("ELF deve essere 64-bit"); }
        if data[5] != 1 { bail!("ELF deve essere little-endian"); }
        
        // e_entry: entry point (offset 24 per ELF64)
        let entry = u64::from_le_bytes(data[24..32].try_into()?);
        
        // e_phoff: program header table offset (offset 32)
        let phoff = u64::from_le_bytes(data[32..40].try_into()?) as usize;
        
        // e_phentsize: dimensione program header entry (offset 54)
        let phentsize = u16::from_le_bytes(data[54..56].try_into()?) as usize;
        
        // e_phnum: numero program headers (offset 56)
        let phnum = u16::from_le_bytes(data[56..58].try_into()?) as usize;
        
        info!("ELF: entry={:#x}, {} program headers", entry, phnum);
        
        // Carica segment PT_LOAD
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
            
            // Mappa il segment in memoria virtuale
            self.memory.mmap(p_vaddr, p_memsz, prot, "elf_segment")?;
            
            // Copia dati file in memoria
            if p_filesz > 0 {
                let seg_data = &data[p_offset..p_offset + p_filesz.min(data.len() - p_offset)];
                self.memory.write_bytes(p_vaddr, seg_data)?;
            }
        }
        
        info!("✅ ELF caricato. Entry point: {:#x}", entry);
        Ok(entry)
    }

    /// Carica SELF (Signed ELF) - formato PS4
    fn load_self(&self, data: &[u8]) -> Result<u64> {
        info!("Parsing SELF...");
        
        // SELF header
        // Offset 0: magic 0x4F153D1D
        // Offset 4: version
        // Offset 8: flags
        // Offset 16: ELF offset dentro il SELF
        
        if data.len() < 32 {
            bail!("SELF troppo piccolo");
        }
        
        // Il SELF contiene un ELF embedded
        // Offset all'ELF interno (solitamente 0x100 o similare)
        // Questo varia per giochi commerciali (non supportato senza chiavi Sony)
        // Per homebrew firmati con chiavi pubbliche: offset è 0x100
        
        let elf_offset = 0x100usize;
        
        if elf_offset >= data.len() {
            bail!("SELF non valido o criptato con chiavi Sony (non supportato)");
        }
        
        let elf_data = &data[elf_offset..];
        
        if elf_data.len() >= 4 && &elf_data[0..4] == b"\x7fELF" {
            self.load_elf(elf_data)
        } else {
            bail!("SELF criptato: questo file richiede chiavi Sony proprietarie. \
                   Solo homebrew o dump personali decriptati sono supportati.")
        }
    }

    /// Carica PKG (PS4 Package)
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
            bail!("PKG troppo piccolo o corrotto");
        }
        
        // Controlla se il PKG è criptato (commerciale) o decriptato (dump personale)
        // I PKG commerciali hanno la sezione dati criptata con AES-128-CBC
        // con chiavi specifiche Sony -> NON supportato
        
        // Per questa implementazione: solo PKG con contenuto decriptato
        // (es: creati da toolkit open source o fake-pkg-generator per homebrew)
        
        // Estrai eboot.bin dal PKG
        let game_dir = path.parent().unwrap_or(Path::new("."));
        let eboot_path = game_dir.join("eboot.bin");
        
        if eboot_path.exists() {
            info!("Trovato eboot.bin, caricamento...");
            let eboot_data = fs::read(&eboot_path)?;
            return self.load_self(&eboot_data);
        }
        
        // Cerca eboot.bin nel PKG
        warn!("PKG: estrazione non ancora implementata, cercare eboot.bin nella stessa cartella");
        bail!("Estrai manualmente eboot.bin dal PKG e riprova")
    }
}
