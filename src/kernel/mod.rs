//! Kernel HLE (High Level Emulation) - Orbis OS Syscalls
//! 
//! IMPORTANTE NOTA LEGALE:
//! Questa è un'implementazione INDIPENDENTE delle syscall PS4.
//! NON è una copia del kernel Orbis OS di Sony.
//! Basata su reverse engineering e documentazione pubblica.
//! 
//! Riferimento legale: Sony v. Connectix (2000) - L'emulazione è legale.

use anyhow::Result;
use tracing::{info, debug, warn, error};
use std::sync::Arc;
use std::collections::HashMap;
use parking_lot::RwLock;

use crate::memory::MemorySystem;
use crate::cpu::Cpu;

pub mod syscalls;
pub mod process;
pub mod thread;
pub mod file_system;
pub mod ipc;

use process::Process;
use thread::Thread;

/// Numero syscall PS4 (Orbis OS, derivato da FreeBSD)
/// Documentati tramite reverse engineering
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
    
    // Threading (PS4 usa pthread-like)
    Thr_new      = 455,
    Thr_exit     = 431,
    Thr_self     = 432,
    
    // PS4-specific
    NpBind       = 532,   // Network Platform
    SceKernelExit = 1,
    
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
            431 => Self::Thr_exit,
            432 => Self::Thr_self,
            455 => Self::Thr_new,
            477 => Self::Mmap,
            532 => Self::NpBind,
            _   => Self::Unknown,
        }
    }
}

/// Risultato di una syscall
#[derive(Debug)]
pub enum SyscallResult {
    Success(u64),
    Error(i64),    // errno
}

impl SyscallResult {
    pub fn ok(val: u64) -> Self { Self::Success(val) }
    pub fn err(errno: i64) -> Self { Self::Error(errno) }
}

/// Kernel HLE - gestisce tutte le syscall
pub struct Kernel {
    memory: Arc<MemorySystem>,
    cpu: Arc<RwLock<Cpu>>,
    
    /// Processi attivi
    processes: RwLock<HashMap<u32, Process>>,
    
    /// Thread attivi
    threads: RwLock<HashMap<u32, Thread>>,
    
    /// File descriptor table (VFS virtuale)
    file_descriptors: RwLock<file_system::FdTable>,
    
    /// Contatori per PID/TID
    next_pid: RwLock<u32>,
    next_tid: RwLock<u32>,
}

impl Kernel {
    pub fn new(
        memory: Arc<MemorySystem>,
        cpu: Arc<RwLock<Cpu>>,
    ) -> Result<Self> {
        info!("🐧 Kernel HLE: inizializzazione Orbis OS emulation");
        
        Ok(Self {
            memory,
            cpu,
            processes: RwLock::new(HashMap::new()),
            threads: RwLock::new(HashMap::new()),
            file_descriptors: RwLock::new(file_system::FdTable::new()),
            next_pid: RwLock::new(1),
            next_tid: RwLock::new(1),
        })
    }

    /// Gestisce una syscall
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
            SyscallNumber::Thr_self => self.sys_thr_self(),
            SyscallNumber::Unknown => {
                warn!("Syscall non implementata: {}", num);
                SyscallResult::err(-38) // ENOSYS
            }
            _ => {
                warn!("Syscall {:?} non ancora implementata", syscall);
                SyscallResult::err(-38)
            }
        }
    }

    // --- Implementazioni Syscall ---

    fn sys_exit(&self, code: i32) -> SyscallResult {
        info!("Processo terminato con codice: {}", code);
        std::process::exit(code);
    }

    fn sys_read(&self, fd: i32, buf_addr: u64, len: usize) -> SyscallResult {
        let fds = self.file_descriptors.read();
        match fds.read(fd, len) {
            Ok(data) => {
                if let Err(e) = self.memory.write_bytes(buf_addr, &data) {
                    error!("sys_read: errore scrittura in memoria: {}", e);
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
        // Leggi stringa path dalla memoria virtuale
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
        flags: i32, _fd: i32, _offset: i64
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

    fn sys_munmap(&self, addr: u64, _len: u64) -> SyscallResult {
        match self.memory.munmap(addr) {
            Ok(_) => SyscallResult::ok(0),
            Err(_) => SyscallResult::err(-22), // EINVAL
        }
    }

    fn sys_mprotect(&self, _addr: u64, _len: u64, _prot: i32) -> SyscallResult {
        // TODO: aggiorna protezioni nella MemoryRegion
        SyscallResult::ok(0)
    }

    fn sys_thr_self(&self) -> SyscallResult {
        // Ritorna TID del thread corrente
        SyscallResult::ok(1) // Thread principale
    }

    /// Leggi stringa C dalla memoria virtuale
    fn read_cstring(&self, addr: u64) -> Result<String> {
        let mut result = Vec::new();
        let mut current = addr;
        
        loop {
            let byte = self.memory.read_bytes(current, 1)?;
            if byte[0] == 0 { break; }
            result.push(byte[0]);
            current += 1;
            
            if result.len() > 4096 {
                anyhow::bail!("Stringa troppo lunga");
            }
        }
        
        Ok(String::from_utf8_lossy(&result).to_string())
    }
}
