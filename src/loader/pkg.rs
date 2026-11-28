//! Pkg container parsing.
//!
//! A PS4 package is a header, a table of entries and the files the entries
//! point at. This module reads that structure and writes the entries out, which
//! is what the loader needs before it can find `eboot.bin`.
//!
//! Only unencrypted packages, and packages whose own key the user supplies, are
//! supported. Entries flagged as encrypted are decrypted with the key and IV the
//! caller provides through [`EntryKey`]; no Sony key derivation is implemented,
//! and none is needed for homebrew dumps.

use std::fs;
use std::path::{Component, Path, PathBuf};

use anyhow::{bail, Context, Result};

use crate::crypto;

/// Magic of every Pkg, big-endian at offset 0.
pub const PKG_MAGIC: u32 = 0x7F43_4E54;
/// Size of one entry in the entry table.
pub const ENTRY_SIZE: usize = 0x20;
/// Smallest header we can read.
const HEADER_SIZE: usize = 0x40;
/// Flag bit that marks an entry whose payload is encrypted.
const FLAG_ENCRYPTED: u32 = 0x800;

/// One file inside the package.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PkgEntry {
    pub id: u32,
    pub name: String,
    pub offset: usize,
    pub size: usize,
    pub encrypted: bool,
}

impl PkgEntry {
    /// Payload of this entry inside the package image.
    pub fn payload<'a>(&self, data: &'a [u8]) -> &'a [u8] {
        &data[self.offset..self.offset + self.size]
    }
}

/// Key and IV for encrypted entries, supplied by the user for their own dumps.
#[derive(Debug, Clone)]
pub struct EntryKey {
    pub key: Vec<u8>,
    pub iv: [u8; 16],
}

impl EntryKey {
    /// Parses `key` as hex, 16, 24 or 32 bytes, with a 16-byte hex `iv`.
    pub fn from_hex(key: &str, iv: &str) -> Result<Self> {
        let key = decode_hex(key).context("package key")?;
        let iv_bytes = decode_hex(iv).context("package IV")?;
        if crypto::KeyBits::from_bytes(key.len()).is_none() {
            bail!(
                "package key must be 32, 48 or 64 hex characters, got {}",
                key.len() * 2
            );
        }
        let iv: [u8; 16] = iv_bytes
            .try_into()
            .map_err(|_| anyhow::anyhow!("package IV must be 32 hex characters"))?;
        Ok(Self { key, iv })
    }

    /// Reads `PC4_PKG_KEY` and `PC4_PKG_IV` when both are set.
    pub fn from_env() -> Option<Self> {
        let key = std::env::var("PC4_PKG_KEY").ok()?;
        let iv = std::env::var("PC4_PKG_IV").ok()?;
        Self::from_hex(&key, &iv).ok()
    }
}

fn decode_hex(text: &str) -> Result<Vec<u8>> {
    let cleaned: String = text
        .trim()
        .strip_prefix("0x")
        .unwrap_or(text.trim())
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect();
    if !cleaned.len().is_multiple_of(2) {
        bail!("hex string has an odd number of characters");
    }
    (0..cleaned.len())
        .step_by(2)
        .map(|index| {
            u8::from_str_radix(&cleaned[index..index + 2], 16)
                .map_err(|_| anyhow::anyhow!("'{cleaned}' is not valid hex"))
        })
        .collect()
}

/// A parsed package, borrowing the image it was read from.
pub struct Pkg<'a> {
    data: &'a [u8],
    pub file_count: u32,
    pub entries: Vec<PkgEntry>,
}

fn read_u32(data: &[u8], offset: usize) -> Result<u32> {
    let bytes = data
        .get(offset..offset + 4)
        .with_context(|| format!("header ends before offset {offset:#x}"))?;
    Ok(u32::from_be_bytes(bytes.try_into().expect("four bytes")))
}

impl<'a> Pkg<'a> {
    /// Parses the header and the entry table.
    pub fn parse(data: &'a [u8]) -> Result<Self> {
        if data.len() < HEADER_SIZE {
            bail!("package is too small to hold a header");
        }
        if read_u32(data, 0)? != PKG_MAGIC {
            bail!("not a Pkg: wrong magic");
        }

        let file_count = read_u32(data, 0x0C)?;
        let entry_count = read_u32(data, 0x10)? as usize;
        let table_offset = read_u32(data, 0x18)? as usize;
        let table_size = read_u32(data, 0x1C)? as usize;

        if entry_count == 0 {
            bail!("package declares no entries");
        }
        if entry_count > 0x10_0000 {
            bail!("package declares an implausible {entry_count} entries");
        }
        let table_end = table_offset
            .checked_add(table_size)
            .context("entry table wraps around")?;
        if table_end > data.len() {
            bail!(
                "entry table runs past the end of the file ({table_end:#x} > {:#x})",
                data.len()
            );
        }
        if entry_count * ENTRY_SIZE > table_size {
            bail!(
                "entry table is {table_size} bytes, too small for {entry_count} entries"
            );
        }

        let mut entries = Vec::with_capacity(entry_count);
        for index in 0..entry_count {
            let base = table_offset + index * ENTRY_SIZE;
            let id = read_u32(data, base)?;
            let name_offset = read_u32(data, base + 4)? as usize;
            let flags = read_u32(data, base + 8)?;
            let offset = read_u32(data, base + 0x10)? as usize;
            let size = read_u32(data, base + 0x14)? as usize;

            let name_start = table_offset
                .checked_add(name_offset)
                .filter(|start| *start < table_end)
                .with_context(|| format!("entry {index} points outside the entry table"))?;
            let name_end = data[name_start..table_end]
                .iter()
                .position(|byte| *byte == 0)
                .map(|length| name_start + length)
                .ok_or_else(|| {
                    anyhow::anyhow!("entry {index} name is not NUL terminated in the table")
                })?;
            let name = String::from_utf8_lossy(&data[name_start..name_end]).into_owned();

            if offset.saturating_add(size) > data.len() {
                bail!(
                    "entry '{name}' runs past the end of the file ({offset:#x}+{size:#x})"
                );
            }

            entries.push(PkgEntry {
                id,
                name,
                offset,
                size,
                encrypted: flags & FLAG_ENCRYPTED != 0,
            });
        }

        Ok(Self {
            data,
            file_count,
            entries,
        })
    }

    /// Entry with exactly this name, if present.
    pub fn entry(&self, name: &str) -> Option<&PkgEntry> {
        self.entries.iter().find(|entry| entry.name == name)
    }

    /// Payload of one entry, decrypted when needed and a key is available.
    pub fn read(&self, entry: &PkgEntry, key: Option<&EntryKey>) -> Result<Vec<u8>> {
        let payload = entry.payload(self.data);
        if !entry.encrypted {
            return Ok(payload.to_vec());
        }

        let key = key.with_context(|| {
            format!(
                "entry '{}' is encrypted; pass PC4_PKG_KEY and PC4_PKG_IV (or --pkg-key/--pkg-iv)",
                entry.name
            )
        })?;
        crypto::decrypt_cbc(&key.key, &key.iv, payload).with_context(|| {
            format!(
                "entry '{}' is {} bytes, not a whole number of AES blocks",
                entry.name,
                payload.len()
            )
        })
    }

    /// Writes every entry under `dir`, creating the directories it needs.
    ///
    /// Returns the paths written, in table order.
    pub fn extract_to(&self, dir: &Path, key: Option<&EntryKey>) -> Result<Vec<PathBuf>> {
        let mut written = Vec::with_capacity(self.entries.len());

        for entry in &self.entries {
            let relative = safe_relative_path(&entry.name)?;
            let target = dir.join(&relative);
            let payload = self.read(entry, key)?;

            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent)
                    .with_context(|| format!("creating {}", parent.display()))?;
            }
            fs::write(&target, &payload)
                .with_context(|| format!("writing {}", target.display()))?;
            written.push(target);
        }

        Ok(written)
    }
}

/// Rejects names that would escape the output directory.
fn safe_relative_path(name: &str) -> Result<PathBuf> {
    if name.is_empty() {
        bail!("package contains an entry with an empty name");
    }
    let path = Path::new(name);
    if path.is_absolute() {
        bail!("package entry '{name}' uses an absolute path");
    }
    let mut relative = PathBuf::new();
    for component in path.components() {
        match component {
            Component::Normal(part) => relative.push(part),
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                bail!("package entry '{name}' tries to leave the output directory")
            }
        }
    }
    if relative.as_os_str().is_empty() {
        bail!("package entry '{name}' has no usable path");
    }
    Ok(relative)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};

    struct Builder {
        entries: Vec<(String, Vec<u8>, bool)>,
    }

    impl Builder {
        fn new() -> Self {
            Self { entries: Vec::new() }
        }

        fn add(mut self, name: &str, payload: &[u8], encrypted: bool) -> Self {
            self.entries.push((name.to_string(), payload.to_vec(), encrypted));
            self
        }

        fn build(&self, key: Option<&EntryKey>) -> Vec<u8> {
            let table_offset = 0x100usize;
            let entry_area = self.entries.len() * ENTRY_SIZE;

            let mut names = Vec::new();
            let mut name_offsets = Vec::new();
            for (name, _, _) in &self.entries {
                name_offsets.push(entry_area + names.len());
                names.extend_from_slice(name.as_bytes());
                names.push(0);
            }
            let table_size = entry_area + names.len();
            let body_offset = table_offset + table_size + 0x10;

            let mut payloads = Vec::new();
            let mut offsets = Vec::new();
            let mut cursor = body_offset;
            for (_, payload, encrypted) in &self.entries {
                let stored = match (encrypted, key) {
                    (true, Some(key)) => {
                        let padded = payload.len().div_ceil(16) * 16;
                        let mut data = payload.clone();
                        data.resize(padded, 0);
                        crypto::encrypt_cbc(&key.key, &key.iv, &data).unwrap()
                    }
                    _ => payload.clone(),
                };
                // Keep every payload aligned the way a real package is.
                if !cursor.is_multiple_of(16) {
                    cursor += 16 - (cursor % 16);
                }
                offsets.push(cursor);
                cursor += stored.len();
                payloads.push(stored);
            }

            let mut image = vec![0u8; cursor.max(body_offset)];
            image[0..4].copy_from_slice(&PKG_MAGIC.to_be_bytes());
            image[0x0C..0x10].copy_from_slice(&(self.entries.len() as u32).to_be_bytes());
            image[0x10..0x14].copy_from_slice(&(self.entries.len() as u32).to_be_bytes());
            image[0x18..0x1C].copy_from_slice(&(table_offset as u32).to_be_bytes());
            image[0x1C..0x20].copy_from_slice(&(table_size as u32).to_be_bytes());

            for (index, ((_, _, encrypted), offset)) in
                self.entries.iter().zip(offsets.iter()).enumerate()
            {
                let base = table_offset + index * ENTRY_SIZE;
                let stored_len = payloads[index].len();
                image[base..base + 4].copy_from_slice(&(index as u32 + 1).to_be_bytes());
                image[base + 4..base + 8]
                    .copy_from_slice(&(name_offsets[index] as u32).to_be_bytes());
                let flags = if *encrypted { FLAG_ENCRYPTED } else { 0 };
                image[base + 8..base + 0xC].copy_from_slice(&flags.to_be_bytes());
                image[base + 0x10..base + 0x14].copy_from_slice(&(*offset as u32).to_be_bytes());
                image[base + 0x14..base + 0x18]
                    .copy_from_slice(&(stored_len as u32).to_be_bytes());
                image[*offset..*offset + stored_len].copy_from_slice(&payloads[index]);
            }

            image[table_offset + entry_area..table_offset + table_size]
                .copy_from_slice(&names);
            image
        }
    }

    fn scratch_dir() -> PathBuf {
        static COUNTER: AtomicU32 = AtomicU32::new(0);
        let dir = std::env::temp_dir().join(format!(
            "pc4-pkg-test-{}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn parses_names_offsets_and_payloads() {
        let image = Builder::new()
            .add("eboot.bin", b"ELF payload", false)
            .add("sce_sys/param.sfo", b"\0\0\0\0", false)
            .build(None);

        let pkg = Pkg::parse(&image).unwrap();
        assert_eq!(pkg.file_count, 2);
        assert_eq!(pkg.entries.len(), 2);
        assert_eq!(pkg.entries[0].name, "eboot.bin");
        assert_eq!(pkg.entries[1].name, "sce_sys/param.sfo");
        assert!(!pkg.entries[0].encrypted);
        assert_eq!(
            pkg.read(&pkg.entries[0], None).unwrap(),
            b"ELF payload".to_vec()
        );
        assert_eq!(pkg.entry("sce_sys/param.sfo").unwrap().name, "sce_sys/param.sfo");
        assert!(pkg.entry("missing").is_none());
    }

    #[test]
    fn extracts_to_a_directory() {
        let image = Builder::new()
            .add("eboot.bin", b"a self image", false)
            .add("sce_sys/param.sfo", b"params", false)
            .build(None);
        let pkg = Pkg::parse(&image).unwrap();

        let dir = scratch_dir();
        let written = pkg.extract_to(&dir, None).unwrap();
        assert_eq!(written.len(), 2);
        assert_eq!(fs::read(dir.join("eboot.bin")).unwrap(), b"a self image");
        assert_eq!(fs::read(dir.join("sce_sys/param.sfo")).unwrap(), b"params");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn decrypts_an_encrypted_entry_with_the_user_key() {
        let key = EntryKey::from_hex(
            "000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f",
            "0f0e0d0c0b0a09080706050403020100",
        )
        .unwrap();
        let plain = b"decrypted eboot payload, padded";
        let image = Builder::new()
            .add("eboot.bin", plain, true)
            .add("readme.txt", b"plain", false)
            .build(Some(&key));

        let pkg = Pkg::parse(&image).unwrap();
        assert!(pkg.entries[0].encrypted);

        let decrypted = pkg.read(&pkg.entries[0], Some(&key)).unwrap();
        assert_eq!(&decrypted[..plain.len()], plain);

        let dir = scratch_dir();
        let written = pkg.extract_to(&dir, Some(&key)).unwrap();
        assert_eq!(written.len(), 2);
        assert_eq!(
            &fs::read(dir.join("eboot.bin")).unwrap()[..plain.len()],
            plain
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_encrypted_entry_without_a_key_names_the_variable() {
        let key = EntryKey::from_hex(
            "000102030405060708090a0b0c0d0e0f",
            "00000000000000000000000000000000",
        )
        .unwrap();
        let image = Builder::new()
            .add("eboot.bin", b"secret payload!!", true)
            .build(Some(&key));

        let pkg = Pkg::parse(&image).unwrap();
        let error = pkg.read(&pkg.entries[0], None).unwrap_err().to_string();
        assert!(error.contains("PC4_PKG_KEY"), "{error}");
    }

    #[test]
    fn rejects_paths_that_escape_the_output_directory() {
        for name in ["../escape", "/etc/passwd", "sce_sys/../../escape", ".."] {
            let image = Builder::new().add(name, b"x", false).build(None);
            let pkg = Pkg::parse(&image).unwrap();
            let dir = scratch_dir();
            let error = pkg.extract_to(&dir, None).unwrap_err().to_string();
            assert!(
                error.contains("leave the output directory") || error.contains("absolute"),
                "{name}: {error}"
            );
            assert!(!dir.exists() || fs::read_dir(&dir).unwrap().next().is_none());
            let _ = fs::remove_dir_all(&dir);
        }
    }

    #[test]
    fn rejects_truncated_or_malformed_images() {
        let image = Builder::new().add("eboot.bin", b"payload", false).build(None);

        assert!(Pkg::parse(&[]).is_err());
        assert!(Pkg::parse(&[0u8; 32]).is_err());

        let mut wrong_magic = image.clone();
        wrong_magic[0..4].copy_from_slice(&0xDEAD_BEEFu32.to_be_bytes());
        assert!(Pkg::parse(&wrong_magic)
            .err()
            .unwrap()
            .to_string()
            .contains("magic"));

        let mut no_entries = image.clone();
        no_entries[0x10..0x14].copy_from_slice(&0u32.to_be_bytes());
        assert!(Pkg::parse(&no_entries).is_err());

        let mut table_past_end = image.clone();
        table_past_end[0x1C..0x20].copy_from_slice(&0xFFFF_FF00u32.to_be_bytes());
        assert!(Pkg::parse(&table_past_end).is_err());

        let mut entry_past_end = image.clone();
        let table_offset = u32::from_be_bytes(entry_past_end[0x18..0x1C].try_into().unwrap()) as usize;
        entry_past_end[table_offset + 0x10..table_offset + 0x14]
            .copy_from_slice(&0xFFFF_0000u32.to_be_bytes());
        assert!(Pkg::parse(&entry_past_end).is_err());

        let truncated = &image[..0x30];
        assert!(Pkg::parse(truncated).is_err());
    }

    #[test]
    fn hex_keys_are_validated() {
        assert!(EntryKey::from_hex("00", "00000000000000000000000000000000").is_err());
        assert!(EntryKey::from_hex(
            "000102030405060708090a0b0c0d0e0f",
            "0000"
        )
        .is_err());
        assert!(EntryKey::from_hex("zz", "00000000000000000000000000000000").is_err());
        assert!(EntryKey::from_hex(
            "0x000102030405060708090a0b0c0d0e0f",
            "00000000000000000000000000000000"
        )
        .is_ok());
    }
}
