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

/// FreeBSD/Orbis open flags.
const O_WRONLY: i32 = 0x1;
const O_RDWR: i32 = 0x2;
const O_APPEND: i32 = 0x8;
const O_CREAT: i32 = 0x200;
const O_TRUNC: i32 = 0x400;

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

impl Default for FdTable {
    fn default() -> Self {
        Self::new()
    }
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
        
        // Orbis borrows the FreeBSD flag values.
        let access = flags & 0x3;
        let create = flags & O_CREAT != 0;

        let file = fs::OpenOptions::new()
            .read(access != O_WRONLY)
            .write(access == O_WRONLY || access == O_RDWR)
            .create(create)
            .truncate(flags & O_TRUNC != 0)
            .append(flags & O_APPEND != 0)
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
                return Err(anyhow::anyhow!("Unknown device: {}", path));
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

    /// True when `fd` is a descriptor this table handed out.
    pub fn is_open(&self, fd: i32) -> bool {
        self.fds.contains_key(&fd)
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
                let mut buf = vec![0u8; len];
                fill_random(&mut buf);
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
            // `Write` is implemented for `&File` as well, which lets the guest
            // write through a shared reference to the descriptor table.
            FdKind::RealFile(file) => {
                let mut handle = file;
                handle.write_all(data)?;
                Ok(data.len())
            }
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

/// Fills `buf` with pseudo-random bytes.
///
/// One xorshift stream instead of a clock read per byte: `/dev/random` is read
/// on hot paths by audio and network libraries, and the previous version cost a
/// syscall per byte.
pub fn fill_random(buf: &mut [u8]) {
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::{SystemTime, UNIX_EPOCH};

    static STATE: AtomicU64 = AtomicU64::new(0);

    let mut state = STATE.load(Ordering::Relaxed);
    if state == 0 {
        let seed = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0x9E37_79B9_7F4A_7C15);
        state = seed | 1;
    }

    for slot in buf.iter_mut() {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        *slot = (state & 0xFF) as u8;
    }

    STATE.store(state, Ordering::Relaxed);
}
