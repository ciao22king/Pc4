//! Virtual File System (VFS)
//! 
//! Implementation of the PS4 virtual file system.
//! 
//! IMPORTANT: it never uses Sony system files.
//! PS4 paths (for example /app0/) map to directories owned by the user.
//!
//! PS4 path -> local directory
//! /app0/   -> <game_dir>/     (game content)
//! /data/   -> <data_dir>/     (save data)
//! /temp0/  -> <temp_dir>/     (temporary files)
//! /dev/    -> virtual         (emulated devices)

use anyhow::{Result, bail};
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use tracing::{debug, warn};

/// Virtual file descriptor
pub struct VirtualFd {
    pub fd: i32,
    pub path: String,
    pub kind: FdKind,
    pub position: u64,
}

pub enum FdKind {
    /// Real file on disk
    RealFile(fs::File),
    /// Emulated device
    VirtualDevice(VirtualDevice),
    /// Pipe
    Pipe,
}

pub enum VirtualDevice {
    Stdin,
    Stdout,
    Stderr,
    Null,
    Zero,
    Random,
}

/// File descriptor table
pub struct FdTable {
    fds: HashMap<i32, VirtualFd>,
    next_fd: i32,
    
    /// Mount points: PS4 path -> local path
    mounts: HashMap<String, PathBuf>,
}

impl FdTable {
    pub fn new() -> Self {
        let mut fds = HashMap::new();
        
        // fds 0, 1 and 2: stdin/stdout/stderr
        fds.insert(0, VirtualFd {
            fd: 0, path: "/dev/stdin".to_string(),
            kind: FdKind::VirtualDevice(VirtualDevice::Stdin),
            position: 0,
        });
        fds.insert(1, VirtualFd {
            fd: 1, path: "/dev/stdout".to_string(),
            kind: FdKind::VirtualDevice(VirtualDevice::Stdout),
            position: 0,
        });
        fds.insert(2, VirtualFd {
            fd: 2, path: "/dev/stderr".to_string(),
            kind: FdKind::VirtualDevice(VirtualDevice::Stderr),
            position: 0,
        });
        
        Self {
            fds,
            next_fd: 3,
            mounts: HashMap::new(),
        }
    }

    /// Mounts a PS4 path onto a local directory
    pub fn mount(&mut self, ps4_path: &str, local_path: PathBuf) {
        debug!("VFS mount: {} -> {:?}", ps4_path, local_path);
        self.mounts.insert(ps4_path.to_string(), local_path);
    }

    /// Translates a PS4 path into a local path
    fn translate_path(&self, ps4_path: &str) -> Option<PathBuf> {
        // Find the most specific mount point
        let mut best_mount = None;
        let mut best_len = 0;
        
        for (mount_point, local_path) in &self.mounts {
            if ps4_path.starts_with(mount_point.as_str()) && mount_point.len() > best_len {
                best_mount = Some((mount_point.as_str(), local_path));
                best_len = mount_point.len();
            }
        }
        
        best_mount.map(|(mount_point, local_path)| {
            let relative = &ps4_path[mount_point.len()..];
            local_path.join(relative.trim_start_matches('/'))
        })
    }

    /// Opens a file
    pub fn open(&mut self, path: &str, flags: i32) -> Result<i32> {
        debug!("VFS open: {} flags={:#x}", path, flags);
        
        // Handle special devices
        if path.starts_with("/dev/") {
            return self.open_device(path);
        }
        
        // Translate the PS4 path
        let local_path = self.translate_path(path)
            .ok_or_else(|| anyhow::anyhow!("Path not found: {}", path))?;
        
        // Open the real file
        let write_mode = (flags & 0x1) != 0 || (flags & 0x2) != 0;
        
        let file = fs::OpenOptions::new()
            .read(true)
            .write(write_mode)
            .open(&local_path)
            .map_err(|e| anyhow::anyhow!("Failed to open {:?}: {}", local_path, e))?;
        
        let fd = self.next_fd;
        self.next_fd += 1;
        
        self.fds.insert(fd, VirtualFd {
            fd,
            path: path.to_string(),
            kind: FdKind::RealFile(file),
            position: 0,
        });
        
        Ok(fd)
    }

    /// Opens an emulated device
    fn open_device(&mut self, path: &str) -> Result<i32> {
        let device = match path {
            "/dev/null"   => VirtualDevice::Null,
            "/dev/zero"   => VirtualDevice::Zero,
            "/dev/random" => VirtualDevice::Random,
            "/dev/urandom"=> VirtualDevice::Random,
            _ => {
                warn!("Unsupported device: {}", path);
                return Err(anyhow::anyhow!("Device sconosciuto: {}", path));
            }
        };
        
        let fd = self.next_fd;
        self.next_fd += 1;
        
        self.fds.insert(fd, VirtualFd {
            fd,
            path: path.to_string(),
            kind: FdKind::VirtualDevice(device),
            position: 0,
        });
        
        Ok(fd)
    }

    /// Reads from a file descriptor
    pub fn read(&self, fd: i32, len: usize) -> Result<Vec<u8>> {
        use std::io::Read;
        
        let vfd = self.fds.get(&fd)
            .ok_or_else(|| anyhow::anyhow!("Invalid file descriptor: {}", fd))?;
        
        match &vfd.kind {
            FdKind::RealFile(file) => {
                let mut buf = vec![0u8; len];
                // Note: requires mutable reference, simplified here
                let n = (&*file).read(&mut buf)?;
                buf.truncate(n);
                Ok(buf)
            }
            FdKind::VirtualDevice(VirtualDevice::Null) => Ok(vec![]),
            FdKind::VirtualDevice(VirtualDevice::Zero) => Ok(vec![0u8; len]),
            FdKind::VirtualDevice(VirtualDevice::Random) => {
                // Fill the buffer from getrandom
                let mut buf = vec![0u8; len];
                for b in &mut buf {
                    *b = rand_byte();
                }
                Ok(buf)
            }
            FdKind::VirtualDevice(VirtualDevice::Stdin) => {
                use std::io::Read;
                let mut buf = vec![0u8; len];
                let n = std::io::stdin().read(&mut buf)?;
                buf.truncate(n);
                Ok(buf)
            }
            _ => bail!("read is not supported on this descriptor"),
        }
    }

    /// Writes to a file descriptor
    pub fn write(&self, fd: i32, data: &[u8]) -> Result<usize> {
        use std::io::Write;
        
        let vfd = self.fds.get(&fd)
            .ok_or_else(|| anyhow::anyhow!("Invalid file descriptor: {}", fd))?;
        
        match &vfd.kind {
            FdKind::VirtualDevice(VirtualDevice::Stdout) => {
                std::io::stdout().write_all(data)?;
                Ok(data.len())
            }
            FdKind::VirtualDevice(VirtualDevice::Stderr) => {
                std::io::stderr().write_all(data)?;
                Ok(data.len())
            }
            FdKind::VirtualDevice(VirtualDevice::Null) => Ok(data.len()),
            _ => bail!("write is not supported on this descriptor"),
        }
    }

    /// Closes a file descriptor
    pub fn close(&mut self, fd: i32) -> Result<()> {
        if fd < 3 {
            return Ok(()); // Non chiudere stdin/stdout/stderr
        }
        self.fds.remove(&fd)
            .ok_or_else(|| anyhow::anyhow!("Invalid file descriptor: {}", fd))?;
        Ok(())
    }
}

/// Produces a pseudo-random byte without external dependencies
fn rand_byte() -> u8 {
    use std::time::{SystemTime, UNIX_EPOCH};
    let ns = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .subsec_nanos();
    (ns & 0xFF) as u8
}
