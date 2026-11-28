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

pub mod pkg;
pub mod self_;

use anyhow::{Result, bail};
use tracing::{debug, info, warn};
use std::path::{Path, PathBuf};
use std::fs;
use std::sync::Arc;

use crate::memory::{MemorySystem, MemoryProtection};
use crate::kernel::Kernel;

/// Executable file type
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ExecutableType {
    /// Standard ELF (homebrew)
    Elf,
    /// SELF - signed PS4 ELF
    Self_,
    /// PKG package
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
        
        // A folder is how a game is normally handed over, so find the boot
        // file in it rather than failing with "Is a directory".
        let resolved = if path.is_dir() {
            let boot = find_boot_file(path)?;
            info!("Game folder: booting {}", boot.display());
            path.join(boot)
        } else {
            path.to_path_buf()
        };
        let path = resolved.as_path();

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
            
            // Map the segment writable so the file contents can be copied in,
            // then drop write access unless the segment asked for it: text is
            // R+X in every real binary and still has to be filled.
            let initial = MemoryProtection {
                read: true,
                write: true,
                execute: prot.execute,
            };
            self.memory.mmap(p_vaddr, p_memsz, initial, "elf_segment")?;

            if p_filesz > 0 {
                let available = data.len().saturating_sub(p_offset);
                let seg_data = &data[p_offset..p_offset + p_filesz.min(available)];
                self.memory.write_bytes(p_vaddr, seg_data)?;
            }

            if !prot.write {
                self.memory.protect(p_vaddr, p_memsz, prot)?;
            }
        }
        
        info!("ELF loaded. Entry point: {:#x}", entry);
        Ok(entry)
    }

    /// Loads a SELF (signed ELF) file
    fn load_self(&self, data: &[u8]) -> Result<u64> {
        info!("Parsing SELF...");

        // The signature carries Sony's keys, which we do not have and do not
        // use; all we need is the ELF inside, and `self_` knows how to find it.
        let elf = self_::find_inner_elf(data).ok_or_else(|| {
            anyhow::anyhow!(
                "no readable ELF inside this SELF: it is either encrypted with \
                 proprietary keys or truncated. Only homebrew and decrypted \
                 personal dumps are supported."
            )
        })?;

        info!("SELF contains an ELF at offset {:#x}", elf.as_ptr() as usize - data.as_ptr() as usize);
        self.load_elf(elf)
    }

    /// Loads a PKG (PS4 package)
    fn load_pkg(&self, path: &Path, data: &[u8]) -> Result<u64> {
        info!("Parsing PKG...");

        let package = pkg::Pkg::parse(data)?;
        info!(
            "PKG holds {} entries ({} declared)",
            package.entries.len(),
            package.file_count
        );

        let key = pkg::EntryKey::from_env();
        if package.entries.iter().any(|entry| entry.encrypted) {
            match &key {
                Some(_) => info!("Encrypted entries will be decrypted with the provided key"),
                None => warn!(
                    "The package has encrypted entries; set PC4_PKG_KEY and PC4_PKG_IV \
                     to decrypt them"
                ),
            }
        }

        let game_dir = path.parent().unwrap_or(Path::new("."));
        let extracted = extraction_dir(path);

        // The package is the source of truth: extract next to it, then load the
        // eboot it contains. A sidecar eboot.bin is only a fallback for archives
        // that cannot be read.
        let eboot = match package.entry("eboot.bin") {
            Some(entry) => {
                let payload = package.read(entry, key.as_ref())?;
                fs::create_dir_all(&extracted)?;
                let target = extracted.join("eboot.bin");
                fs::write(&target, &payload)?;
                info!("Extracted eboot.bin to {}", target.display());
                Some(payload)
            }
            None => {
                package.extract_to(&extracted, key.as_ref())?;
                info!("Extracted the package to {}", extracted.display());
                None
            }
        };

        if let Some(payload) = eboot {
            return self.load_self(&payload);
        }

        let sidecar = game_dir.join("eboot.bin");
        if sidecar.exists() {
            warn!("The package has no eboot.bin; loading the one next to it");
            let data = fs::read(&sidecar)?;
            return self.load_self(&data);
        }

        bail!(
            "The package has no eboot.bin ({} entries extracted to {}); \
             pass a decrypted package or a Sidecar eboot.bin",
            package.entries.len(),
            extracted.display()
        )
    }
}

/// Names a PS4 title is booted from, in the order they are tried.
const BOOT_NAMES: [&str; 3] = ["eboot.bin", "eboot.self", "eboot.elf"];

/// Finds the file to boot inside a game folder.
///
/// The standard name wins; otherwise the only executable-looking file at the
/// top level is used. Subdirectories are not searched: a title's boot file is
/// always at the root, and guessing deeper would pick up libraries.
pub fn find_boot_file(dir: &Path) -> Result<PathBuf> {
    for name in BOOT_NAMES {
        let candidate = dir.join(name);
        if candidate.is_file() {
            return Ok(PathBuf::from(name));
        }
    }

    let mut candidates: Vec<PathBuf> = fs::read_dir(dir)?
        .flatten()
        .filter(|entry| entry.path().is_file())
        .map(|entry| entry.path())
        .filter(|path| {
            path.extension()
                .and_then(|extension| extension.to_str())
                .map(|extension| matches!(extension.to_ascii_lowercase().as_str(), "elf" | "self" | "bin" | "pkg"))
                .unwrap_or(false)
        })
        .filter_map(|path| path.file_name().map(PathBuf::from))
        .collect();
    candidates.sort();

    match candidates.len() {
        0 => bail!(
            "no boot file in {}: expected eboot.bin or an ELF/SELF/PKG at the top level",
            dir.display()
        ),
        1 => Ok(candidates.remove(0)),
        _ => bail!(
            "{} boot candidates in {} ({}); pick one explicitly",
            candidates.len(),
            dir.display(),
            candidates
                .iter()
                .map(|c| c.display().to_string())
                .collect::<Vec<_>>()
                .join(", ")
        ),
    }
}

/// Directory where a package is unpacked: next to the archive, named after it.
pub fn extraction_dir(package: &Path) -> PathBuf {
    let stem = package
        .file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_else(|| "package".to_string());
    package
        .parent()
        .unwrap_or(Path::new("."))
        .join(format!("{stem}.extracted"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cpu::Cpu;
    use parking_lot::RwLock;
    use std::sync::atomic::{AtomicU32, Ordering};

    const SEGMENT_VADDR: u64 = 0x0000_0000_0040_0000;
    const ENTRY_POINT: u64 = 0x0000_0000_0040_0000;

    /// A minimal but valid ELF64: one PT_LOAD holding `payload`.
    fn minimal_elf(payload: &[u8]) -> Vec<u8> {
        let phoff = 64usize;
        let phentsize = 56usize;
        let body_offset = phoff + phentsize;
        let mut elf = vec![0u8; body_offset + payload.len()];

        elf[0..4].copy_from_slice(b"\x7fELF");
        elf[4] = 2; // ELFCLASS64
        elf[5] = 1; // little endian
        elf[6] = 1; // EV_CURRENT
        elf[24..32].copy_from_slice(&ENTRY_POINT.to_le_bytes());
        elf[32..40].copy_from_slice(&(phoff as u64).to_le_bytes());
        elf[40..42].copy_from_slice(&64u16.to_le_bytes()); // e_ehsize
        elf[54..56].copy_from_slice(&(phentsize as u16).to_le_bytes());
        elf[56..58].copy_from_slice(&1u16.to_le_bytes()); // e_phnum

        let ph = &mut elf[phoff..phoff + phentsize];
        ph[0..4].copy_from_slice(&1u32.to_le_bytes()); // PT_LOAD
        ph[4..8].copy_from_slice(&5u32.to_le_bytes()); // R+X
        ph[8..16].copy_from_slice(&(body_offset as u64).to_le_bytes());
        ph[16..24].copy_from_slice(&SEGMENT_VADDR.to_le_bytes());
        ph[32..40].copy_from_slice(&(payload.len() as u64).to_le_bytes());
        ph[40..48].copy_from_slice(&(payload.len() as u64).to_le_bytes());

        elf[body_offset..].copy_from_slice(payload);
        elf
    }

    /// Wraps `elf` in a Self header with a segment table that points at it.
    fn minimal_self(elf: &[u8]) -> Vec<u8> {
        let body_offset = 0x200usize;
        let mut image = vec![0u8; body_offset + elf.len()];
        image[0..4].copy_from_slice(&self_::SELF_MAGIC.to_be_bytes());
        image[0x18..0x1A].copy_from_slice(&1u16.to_be_bytes());
        image[0x20..0x28].copy_from_slice(&(body_offset as u64).to_be_bytes());
        image[0x28..0x30].copy_from_slice(&(elf.len() as u64).to_be_bytes());
        image[body_offset..].copy_from_slice(elf);
        image
    }

    /// Builds a package holding `entries` (name, payload) in table order.
    fn package(entries: &[(&str, Vec<u8>)]) -> Vec<u8> {
        const TABLE: usize = 0x100;
        let entry_area = entries.len() * pkg::ENTRY_SIZE;

        let mut names = Vec::new();
        let mut name_offsets = Vec::new();
        for (name, _) in entries {
            name_offsets.push(entry_area + names.len());
            names.extend_from_slice(name.as_bytes());
            names.push(0);
        }
        let table_size = entry_area + names.len();

        let mut body = TABLE + table_size + 0x10;
        let mut offsets = Vec::new();
        for (_, payload) in entries {
            if !body.is_multiple_of(16) {
                body += 16 - body % 16;
            }
            offsets.push(body);
            body += payload.len();
        }

        let mut image = vec![0u8; body];
        image[0..4].copy_from_slice(&pkg::PKG_MAGIC.to_be_bytes());
        image[0x0C..0x10].copy_from_slice(&(entries.len() as u32).to_be_bytes());
        image[0x10..0x14].copy_from_slice(&(entries.len() as u32).to_be_bytes());
        image[0x18..0x1C].copy_from_slice(&(TABLE as u32).to_be_bytes());
        image[0x1C..0x20].copy_from_slice(&(table_size as u32).to_be_bytes());

        for (index, ((_, payload), offset)) in entries.iter().zip(offsets.iter()).enumerate() {
            let base = TABLE + index * pkg::ENTRY_SIZE;
            image[base..base + 4].copy_from_slice(&(index as u32 + 1).to_be_bytes());
            image[base + 4..base + 8].copy_from_slice(&(name_offsets[index] as u32).to_be_bytes());
            image[base + 0x10..base + 0x14].copy_from_slice(&(*offset as u32).to_be_bytes());
            image[base + 0x14..base + 0x18]
                .copy_from_slice(&(payload.len() as u32).to_be_bytes());
            image[*offset..*offset + payload.len()].copy_from_slice(payload);
        }

        image[TABLE + entry_area..TABLE + table_size].copy_from_slice(&names);
        image
    }

    struct Harness {
        loader: GameLoader,
        memory: Arc<MemorySystem>,
        dir: PathBuf,
    }

    impl Harness {
        fn new() -> Self {
            let memory = Arc::new(MemorySystem::new(8 * 1024 * 1024 * 1024).unwrap());
            let cpu = Arc::new(RwLock::new(Cpu::new(4, false, Arc::clone(&memory)).unwrap()));
            let kernel = Arc::new(Kernel::new(Arc::clone(&memory), cpu).unwrap());

            static COUNTER: AtomicU32 = AtomicU32::new(0);
            let dir = std::env::temp_dir().join(format!(
                "pc4-loader-test-{}-{}",
                std::process::id(),
                COUNTER.fetch_add(1, Ordering::Relaxed)
            ));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).unwrap();

            Self {
                loader: GameLoader::new(Arc::clone(&memory), kernel),
                memory,
                dir,
            }
        }

        fn write(&self, name: &str, contents: &[u8]) -> PathBuf {
            let path = self.dir.join(name);
            fs::write(&path, contents).unwrap();
            path
        }
    }

    impl Drop for Harness {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.dir);
        }
    }

    #[test]
    fn a_homebrew_elf_is_mapped_and_its_entry_point_returned() {
        let harness = Harness::new();
        let elf = minimal_elf(b"int main() { return 0; }");
        let path = harness.write("game.elf", &elf);

        let entry = harness.loader.load(&path).unwrap();
        assert_eq!(entry, ENTRY_POINT);

        let mapped = harness.memory.read_bytes(SEGMENT_VADDR, 24).unwrap();
        assert_eq!(mapped, b"int main() { return 0; }");
    }

    #[test]
    fn a_self_is_unwrapped_and_loaded() {
        let harness = Harness::new();
        let elf = minimal_elf(b"self payload");
        let path = harness.write("eboot.bin", &minimal_self(&elf));

        assert_eq!(harness.loader.load(&path).unwrap(), ENTRY_POINT);
        assert_eq!(
            harness.memory.read_bytes(SEGMENT_VADDR, 12).unwrap(),
            b"self payload"
        );
    }

    #[test]
    fn a_package_is_extracted_and_its_eboot_loaded() {
        let harness = Harness::new();
        let elf = minimal_elf(b"packaged payload");
        let image = package(&[
            ("sce_sys/param.sfo", b"params".to_vec()),
            ("eboot.bin", minimal_self(&elf)),
        ]);
        let path = harness.write("game.pkg", &image);

        assert_eq!(harness.loader.load(&path).unwrap(), ENTRY_POINT);
        assert_eq!(
            harness.memory.read_bytes(SEGMENT_VADDR, 16).unwrap(),
            b"packaged payload"
        );

        let extracted = extraction_dir(&path);
        assert!(extracted.join("eboot.bin").exists());
        assert_eq!(fs::read(extracted.join("eboot.bin")).unwrap(), minimal_self(&elf));
        assert!(extracted.join("eboot.bin").exists());
    }

    #[test]
    fn a_package_without_eboot_and_without_a_sidecar_says_so() {
        let harness = Harness::new();
        let image = package(&[("sce_sys/param.sfo", b"params".to_vec())]);
        let path = harness.write("empty.pkg", &image);

        let error = harness.loader.load(&path).unwrap_err().to_string();
        assert!(error.contains("no eboot.bin"), "{error}");
        // Everything else was still unpacked.
        assert!(extraction_dir(&path).join("sce_sys/param.sfo").exists());
    }

    #[test]
    fn a_self_without_a_readable_elf_explains_why() {
        let harness = Harness::new();
        let mut image = vec![0xAAu8; 0x400];
        image[0..4].copy_from_slice(&self_::SELF_MAGIC.to_be_bytes());
        let path = harness.write("encrypted.bin", &image);

        let error = harness.loader.load(&path).unwrap_err().to_string();
        assert!(error.contains("proprietary keys"), "{error}");
    }

    #[test]
    fn an_unknown_format_is_rejected() {
        let harness = Harness::new();
        let path = harness.write("notes.txt", b"hello");

        let error = harness.loader.load(&path).unwrap_err().to_string();
        assert!(error.contains("Unrecognised"), "{error}");
    }

    #[test]
    fn a_game_folder_boots_from_its_standard_name() {
        let harness = Harness::new();
        let dir = harness.dir.join("title");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("eboot.bin"), minimal_elf(b"boot")).unwrap();
        fs::write(dir.join("other.elf"), minimal_elf(b"other")).unwrap();

        assert_eq!(find_boot_file(&dir).unwrap(), PathBuf::from("eboot.bin"));
    }

    #[test]
    fn a_game_folder_with_one_executable_boots_from_it() {
        let harness = Harness::new();
        let dir = harness.dir.join("title");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("game.elf"), minimal_elf(b"boot")).unwrap();
        fs::write(dir.join("readme.txt"), b"notes").unwrap();

        assert_eq!(find_boot_file(&dir).unwrap(), PathBuf::from("game.elf"));
    }

    #[test]
    fn ambiguous_and_empty_folders_are_reported() {
        let harness = Harness::new();
        let dir = harness.dir.join("title");
        fs::create_dir_all(&dir).unwrap();
        let error = find_boot_file(&dir).unwrap_err().to_string();
        assert!(error.contains("no boot file"), "{error}");

        fs::write(dir.join("a.elf"), minimal_elf(b"a")).unwrap();
        fs::write(dir.join("b.elf"), minimal_elf(b"b")).unwrap();
        let error = find_boot_file(&dir).unwrap_err().to_string();
        assert!(error.contains("boot candidates"), "{error}");
    }

    #[test]
    fn a_folder_is_loaded_by_finding_its_boot_file() {
        let harness = Harness::new();
        let dir = harness.dir.join("title");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("eboot.bin"), minimal_elf(b"folder payload")).unwrap();

        assert_eq!(harness.loader.load(&dir).unwrap(), ENTRY_POINT);
        assert_eq!(
            harness.memory.read_bytes(SEGMENT_VADDR, 14).unwrap(),
            b"folder payload"
        );
    }

    #[test]
    fn extraction_directories_sit_next_to_the_package() {
        let dir = extraction_dir(Path::new("/games/demo.pkg"));
        assert_eq!(dir, Path::new("/games/demo.extracted"));
        assert_eq!(
            extraction_dir(Path::new("/games/demo.PKG")),
            Path::new("/games/demo.extracted")
        );
    }
}
