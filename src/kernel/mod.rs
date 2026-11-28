//! Kernel HLE (High Level Emulation) - Orbis OS Syscalls
//! 
//! IMPORTANT LEGAL NOTE:
//! This is an INDEPENDENT implementation of the PS4 syscalls.
//! It is not a copy of the Sony Orbis OS kernel.
//! It is based on reverse engineering and public documentation.
//! 
//! Legal precedent: Sony v. Connectix (2000) - emulation is lawful.

use anyhow::Result;
use tracing::{info, debug, warn, error};
use std::sync::Arc;
use std::collections::HashMap;
use std::path::PathBuf;
use parking_lot::RwLock;

use crate::memory::MemorySystem;
use crate::cpu::Cpu;

pub mod syscalls;
pub mod process;
pub mod thread;
pub mod file_system;
pub mod ipc;

use process::Process;
use thread::{Thread, ThreadState};

/// PS4 syscall numbers (Orbis OS, derived from FreeBSD)
/// Documented through reverse engineering
#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u64)]
pub enum SyscallNumber {
    // Process/Thread
    Exit         = 1,
    Fork         = 2,
    Read         = 3,
    Write        = 4,
    Open         = 5,
    Close        = 6,
    Mmap         = 477,
    Munmap       = 73,
    Mprotect     = 74,
    
    // Threading (PS4 uses pthread-like primitives)
    ThrNew       = 455,
    ThrExit      = 431,
    ThrSelf      = 432,

    // PS4-specific
    NpBind       = 532,   // Network Platform

    Unknown      = u64::MAX,
}

impl From<u64> for SyscallNumber {
    fn from(n: u64) -> Self {
        match n {
            1   => Self::Exit,
            2   => Self::Fork,
            3   => Self::Read,
            4   => Self::Write,
            5   => Self::Open,
            6   => Self::Close,
            73  => Self::Munmap,
            74  => Self::Mprotect,
            431 => Self::ThrExit,
            432 => Self::ThrSelf,
            455 => Self::ThrNew,
            477 => Self::Mmap,
            532 => Self::NpBind,
            _   => Self::Unknown,
        }
    }
}

/// Result of a syscall
#[derive(Debug, PartialEq, Eq)]
pub enum SyscallResult {
    Success(u64),
    Error(i64),    // errno
}

impl SyscallResult {
    pub fn ok(val: u64) -> Self { Self::Success(val) }
    pub fn err(errno: i64) -> Self { Self::Error(errno) }
}

/// Kernel HLE - dispatches every syscall
pub struct Kernel {
    memory: Arc<MemorySystem>,
    cpu: Arc<RwLock<Cpu>>,
    
    /// Active processes
    processes: RwLock<HashMap<u32, Process>>,
    
    /// Active threads
    threads: RwLock<HashMap<u32, Thread>>,
    
    /// File descriptor table (virtual file system)
    file_descriptors: RwLock<file_system::FdTable>,
    
    /// PID/TID counters
    next_pid: RwLock<u32>,
    next_tid: RwLock<u32>,

    /// TID of the thread the emulator is currently executing.
    current_tid: RwLock<u32>,

    /// Exit code requested by the guest, if it has asked to terminate.
    exit_code: RwLock<Option<i32>>,
}

impl Kernel {
    pub fn new(
        memory: Arc<MemorySystem>,
        cpu: Arc<RwLock<Cpu>>,
    ) -> Result<Self> {
        info!("Kernel HLE: Orbis OS emulation initialised");
        
        Ok(Self {
            memory,
            cpu,
            processes: RwLock::new(HashMap::new()),
            threads: RwLock::new(HashMap::new()),
            file_descriptors: RwLock::new(file_system::FdTable::new()),
            next_pid: RwLock::new(1),
            next_tid: RwLock::new(1),
            current_tid: RwLock::new(1),
            exit_code: RwLock::new(None),
        })
    }

    /// Mounts a local directory on a PS4 path, so guest opens resolve there.
    pub fn mount(&self, ps4_path: &str, local: PathBuf) {
        self.file_descriptors.write().mount(ps4_path, local);
    }

    /// Hands the VFS the preloaded assets: opening one of them skips the disk.
    pub fn attach_asset_cache(&self, cache: Arc<crate::preload::AssetCache>) {
        self.file_descriptors.write().set_asset_cache(cache);
    }

    /// Handles a syscall
    pub fn handle_syscall(&self, num: u64, args: &[u64; 6]) -> SyscallResult {
        let syscall = SyscallNumber::from(num);
        debug!("Syscall: {:?} ({}) args={:?}", syscall, num, args);
        
        match syscall {
            SyscallNumber::Exit => self.sys_exit(args[0] as i32),
            SyscallNumber::Read => self.sys_read(args[0] as i32, args[1], args[2] as usize),
            SyscallNumber::Write => self.sys_write(args[0] as i32, args[1], args[2] as usize),
            SyscallNumber::Open => self.sys_open(args[0], args[1] as i32, args[2] as u32),
            SyscallNumber::Close => self.sys_close(args[0] as i32),
            SyscallNumber::Mmap => self.sys_mmap(
                args[0], args[1], args[2] as i32, args[3] as i32, 
                args[4] as i32, args[5] as i64
            ),
            SyscallNumber::Munmap => self.sys_munmap(args[0], args[1]),
            SyscallNumber::Mprotect => self.sys_mprotect(args[0], args[1], args[2] as i32),
            SyscallNumber::ThrSelf => self.sys_thr_self(),
            SyscallNumber::ThrExit => self.sys_thr_exit(args[0] as i32),
            SyscallNumber::Unknown => {
                warn!("Syscall not implemented: {}", num);
                SyscallResult::err(-38) // ENOSYS
            }
            _ => {
                warn!("Syscall {:?} is not implemented yet", syscall);
                SyscallResult::err(-38)
            }
        }
    }

    // --- Syscall implementations ---

    fn sys_exit(&self, code: i32) -> SyscallResult {
        // The guest exiting must not take the emulator down with it: record the
        // code and let the main loop shut the process down in order.
        info!("Guest process exited with code {}", code);
        *self.exit_code.write() = Some(code);
        SyscallResult::ok(0)
    }

    fn sys_thr_exit(&self, code: i32) -> SyscallResult {
        let tid = *self.current_tid.read();
        if let Some(thread) = self.threads.write().get_mut(&tid) {
            thread.state = ThreadState::Dead;
        }
        debug!("Thread {} exited with code {}", tid, code);
        SyscallResult::ok(0)
    }

    fn sys_read(&self, fd: i32, buf_addr: u64, len: usize) -> SyscallResult {
        let fds = self.file_descriptors.read();
        match fds.read(fd, len) {
            Ok(data) => {
                if let Err(e) = self.memory.write_bytes(buf_addr, &data) {
                    error!("sys_read: failed to write to guest memory: {}", e);
                    return SyscallResult::err(-14); // EFAULT
                }
                SyscallResult::ok(data.len() as u64)
            }
            Err(e) => {
                warn!("sys_read fd={}: {}", fd, e);
                SyscallResult::err(-9) // EBADF
            }
        }
    }

    fn sys_write(&self, fd: i32, buf_addr: u64, len: usize) -> SyscallResult {
        // Descriptor first: a bad fd is EBADF even when the buffer is bogus,
        // which is the order guest runtimes expect.
        if !self.file_descriptors.read().is_open(fd) {
            return SyscallResult::err(-9);
        }

        match self.memory.read_bytes(buf_addr, len) {
            Ok(data) => {
                let fds = self.file_descriptors.read();
                match fds.write(fd, &data) {
                    Ok(written) => SyscallResult::ok(written as u64),
                    Err(_) => SyscallResult::err(-9),
                }
            }
            Err(_) => SyscallResult::err(-14), // EFAULT
        }
    }

    fn sys_open(&self, path_addr: u64, flags: i32, mode: u32) -> SyscallResult {
        // Read a path string from virtual memory
        let path = match self.read_cstring(path_addr) {
            Ok(p) => p,
            Err(_) => return SyscallResult::err(-14),
        };
        
        debug!("sys_open: path={} flags={:#x} mode={:#o}", path, flags, mode);
        
        // VFS: gestisce path PS4 (/app0, /system, etc.)
        let mut fds = self.file_descriptors.write();
        match fds.open(&path, flags) {
            Ok(fd) => SyscallResult::ok(fd as u64),
            Err(_) => SyscallResult::err(-2), // ENOENT
        }
    }

    fn sys_close(&self, fd: i32) -> SyscallResult {
        let mut fds = self.file_descriptors.write();
        match fds.close(fd) {
            Ok(_) => SyscallResult::ok(0),
            Err(_) => SyscallResult::err(-9),
        }
    }

    fn sys_mmap(
        &self, addr: u64, len: u64, prot: i32,
        _flags: i32, _fd: i32, _offset: i64
    ) -> SyscallResult {
        use crate::memory::MemoryProtection;
        
        let protection = MemoryProtection {
            read: (prot & 0x1) != 0,
            write: (prot & 0x2) != 0,
            execute: (prot & 0x4) != 0,
        };
        
        match self.memory.mmap(addr, len, protection, "mmap") {
            Ok(addr) => SyscallResult::ok(addr),
            Err(_) => SyscallResult::err(-12), // ENOMEM
        }
    }

    fn sys_munmap(&self, addr: u64, len: u64) -> SyscallResult {
        match self.memory.munmap_range(addr, len) {
            Ok(_) => SyscallResult::ok(0),
            Err(_) => SyscallResult::err(-22), // EINVAL
        }
    }

    fn sys_mprotect(&self, addr: u64, len: u64, prot: i32) -> SyscallResult {
        use crate::memory::MemoryProtection;

        let protection = MemoryProtection {
            read: (prot & 0x1) != 0,
            write: (prot & 0x2) != 0,
            execute: (prot & 0x4) != 0,
        };

        match self.memory.protect(addr, len, protection) {
            Ok(()) => SyscallResult::ok(0),
            Err(_) => SyscallResult::err(-22), // EINVAL
        }
    }

    fn sys_thr_self(&self) -> SyscallResult {
        SyscallResult::ok(*self.current_tid.read() as u64)
    }

    /// TID reported to the guest for the running thread.
    pub fn current_tid(&self) -> u32 {
        *self.current_tid.read()
    }

    /// Switches the TID reported by `thr_self`.
    pub fn set_current_tid(&self, tid: u32) {
        *self.current_tid.write() = tid;
    }

    /// Exit code the guest asked for, once it has called exit.
    pub fn exit_code(&self) -> Option<i32> {
        *self.exit_code.read()
    }

    /// Clears a pending exit, so the emulator can be started again.
    pub fn clear_exit(&self) {
        *self.exit_code.write() = None;
    }

    /// Reads a C string from virtual memory
    fn read_cstring(&self, addr: u64) -> Result<String> {
        let mut result = Vec::new();
        let mut current = addr;
        
        loop {
            let byte = self.memory.read_bytes(current, 1)?;
            if byte[0] == 0 { break; }
            result.push(byte[0]);
            current += 1;
            
            if result.len() > 4096 {
                anyhow::bail!("String is too long");
            }
        }
        
        Ok(String::from_utf8_lossy(&result).to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::memory::MemoryProtection;

    fn kernel() -> (Arc<MemorySystem>, Kernel) {
        let memory = Arc::new(MemorySystem::new(64 * 1024 * 1024).unwrap());
        let cpu = Arc::new(RwLock::new(Cpu::new(2, false, Arc::clone(&memory)).unwrap()));
        let kernel = Kernel::new(Arc::clone(&memory), cpu).unwrap();
        (memory, kernel)
    }

    #[test]
    fn guest_exit_is_recorded_and_the_host_survives() {
        let (_memory, kernel) = kernel();

        let result = kernel.handle_syscall(1, &[7, 0, 0, 0, 0, 0]);

        assert!(matches!(result, SyscallResult::Success(0)));
        assert_eq!(kernel.exit_code(), Some(7));

        kernel.clear_exit();
        assert_eq!(kernel.exit_code(), None);
    }

    #[test]
    fn mprotect_updates_the_mapped_region() {
        let (memory, kernel) = kernel();
        let addr = memory
            .mmap(0, 0x4000, MemoryProtection::READ_WRITE, "test")
            .unwrap();

        let result = kernel.handle_syscall(74, &[addr, 0x4000, 0x5, 0, 0, 0]);

        assert!(matches!(result, SyscallResult::Success(0)));
        let protection = memory.protection_at(addr).unwrap();
        assert!(protection.read && protection.execute && !protection.write);
    }

    #[test]
    fn mprotect_on_unmapped_memory_reports_einval() {
        let (_memory, kernel) = kernel();

        let result = kernel.handle_syscall(74, &[0xdead_0000, 0x1000, 3, 0, 0, 0]);

        assert!(matches!(result, SyscallResult::Error(-22)));
    }

    #[test]
    fn munmap_of_the_middle_page_keeps_the_rest() {
        let (memory, kernel) = kernel();
        let addr = memory
            .mmap(0, 0x3000, MemoryProtection::READ_WRITE, "three_pages")
            .unwrap();
        memory.write_bytes(addr, b"head").unwrap();
        memory.write_bytes(addr + 0x1000, b"middle").unwrap();
        memory.write_bytes(addr + 0x2000, b"tail").unwrap();

        let result = kernel.handle_syscall(73, &[addr + 0x1000, 0x1000, 0, 0, 0, 0]);

        assert!(matches!(result, SyscallResult::Success(0)));
        assert!(memory.read_bytes(addr, 4).is_ok(), "first page must survive");
        assert!(memory.read_bytes(addr + 0x2000, 4).is_ok(), "last page must survive");
        assert!(
            memory.read_bytes(addr + 0x1000, 1).is_err(),
            "the middle page must be gone"
        );
    }

    #[test]
    fn thr_self_reports_the_current_thread() {
        let (_memory, kernel) = kernel();

        assert_eq!(kernel.handle_syscall(432, &[0; 6]), SyscallResult::Success(1));

        kernel.set_current_tid(9);
        assert_eq!(kernel.current_tid(), 9);
        assert!(matches!(
            kernel.handle_syscall(432, &[0; 6]),
            SyscallResult::Success(9)
        ));
    }

    #[test]
    fn read_and_write_guest_buffers_round_trip() {
        let (memory, kernel) = kernel();
        let addr = memory
            .mmap(0, 0x2000, MemoryProtection::READ_WRITE, "buffers")
            .unwrap();
        memory.write_bytes(addr, b"/dev/null\0").unwrap();

        let fd = kernel.handle_syscall(5, &[addr, 0x200, 0o666, 0, 0, 0]);
        let SyscallResult::Success(fd) = fd else {
            panic!("open failed: {fd:?}");
        };

        memory.write_bytes(addr + 0x100, b"hello").unwrap();
        let written = kernel.handle_syscall(4, &[fd, addr + 0x100, 5, 0, 0, 0]);
        assert!(matches!(written, SyscallResult::Success(5)));

        let read = kernel.handle_syscall(3, &[fd, addr + 0x200, 8, 0, 0, 0]);
        assert!(matches!(read, SyscallResult::Success(0)));
    }

    #[test]
    fn syscall_errno_follows_freebsd_ordering() {
        // EBADF for a descriptor that was never opened, EFAULT for a bad
        // pointer: the sign matters, guest code compares against negative
        // errno values.
        let (_memory, kernel) = kernel();

        assert!(matches!(
            kernel.handle_syscall(4, &[42, 0x1000, 4, 0, 0, 0]),
            SyscallResult::Error(-9)
        ));
        assert!(matches!(
            kernel.handle_syscall(5, &[0xdead_beef, 0, 0, 0, 0, 0]),
            SyscallResult::Error(-14)
        ));
    }
}
