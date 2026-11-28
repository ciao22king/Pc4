//! CPU Emulation - AMD Jaguar x86-64
//! 
//! The PS4 uses an 8-core AMD Jaguar x86-64 processor.
//! Emulating on an x86-64 host allows near-native execution,
//! so only syscall patching is required.

use anyhow::Result;
use tracing::{info, trace};
use std::sync::Arc;
use crate::memory::MemorySystem;

/// x86-64 registers
#[derive(Debug, Default, Clone)]
pub struct Registers {
    // General Purpose Registers
    pub rax: u64, pub rbx: u64, pub rcx: u64, pub rdx: u64,
    pub rsi: u64, pub rdi: u64, pub rbp: u64, pub rsp: u64,
    pub r8:  u64, pub r9:  u64, pub r10: u64, pub r11: u64,
    pub r12: u64, pub r13: u64, pub r14: u64, pub r15: u64,
    
    // Instruction Pointer
    pub rip: u64,
    
    // Flags
    pub rflags: u64,
    
    // Segment Registers (FS/GS per TLS)
    pub fs_base: u64,
    pub gs_base: u64,
    
    // XMM Registers (SSE/AVX)
    pub xmm: [[u8; 16]; 16],
    pub ymm: [[u8; 32]; 16],  // AVX
}

/// CPU execution mode
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum CpuMode {
    /// Software interpreter (slow but always correct)
    Interpreter,
    /// LLVM JIT (fast)
    Jit,
}

/// A single CPU core (the PS4 has eight)
pub struct CpuCore {
    pub id: usize,
    pub regs: Registers,
    pub mode: CpuMode,
    pub cycles: u64,
    pub halted: bool,
}

impl CpuCore {
    pub fn new(id: usize, mode: CpuMode) -> Self {
        Self {
            id,
            regs: Registers::default(),
            mode,
            cycles: 0,
            halted: false,
        }
    }

    /// Executes one instruction (interpreter mode)
    pub fn step_interpreter(&mut self, memory: &MemorySystem) -> Result<()> {
        // Fetch the instruction
        let _instr_bytes = memory.read_bytes(self.regs.rip, 15)?;
        
        // Decode - a full x86 decoder would live here
        // Placeholder for now
        trace!("Core {}: RIP={:#x}", self.id, self.regs.rip);
        
        self.cycles += 1;
        Ok(())
    }
}

/// Complete CPU system (8 cores)
pub struct Cpu {
    cores: Vec<CpuCore>,
    mode: CpuMode,
    memory: Arc<MemorySystem>,
    
    /// Game entry point
    entry_point: u64,
    
    /// Thread ID of the main core
    main_core: usize,
}

impl Cpu {
    pub fn new(
        num_threads: usize, 
        enable_jit: bool, 
        memory: Arc<MemorySystem>
    ) -> Result<Self> {
        let mode = if enable_jit { CpuMode::Jit } else { CpuMode::Interpreter };
        
        // The PS4 always has eight physical cores
        let num_cores = 8.min(num_threads.max(1));
        
        info!("CPU: {} cores, mode {:?}", num_cores, mode);
        
        let cores = (0..num_cores)
            .map(|id| CpuCore::new(id, mode))
            .collect();

        Ok(Self {
            cores,
            mode,
            memory,
            entry_point: 0,
            main_core: 0,
        })
    }

    pub fn set_entry_point(&mut self, addr: u64) {
        self.entry_point = addr;
        self.cores[self.main_core].regs.rip = addr;
        info!("CPU entry point: {:#x}", addr);
    }

    /// Runs N cycles on every core
    pub fn step(&mut self, cycles: u64) -> Result<()> {
        // Only core 0 (the main thread) runs for now
        // TODO: multi-core thread scheduling
        let core = &mut self.cores[self.main_core];
        
        if core.halted {
            return Ok(());
        }

        for _ in 0..cycles {
            match self.mode {
                CpuMode::Interpreter => {
                    core.step_interpreter(&self.memory)?;
                }
                CpuMode::Jit => {
                    // JIT: compile the basic block, then run it
                    // TODO: LLVM JIT implementation
                    core.step_interpreter(&self.memory)?;
                }
            }
        }

        Ok(())
    }

    pub fn get_register(&self, core_id: usize, name: &str) -> Option<u64> {
        let core = self.cores.get(core_id)?;
        match name {
            "rax" => Some(core.regs.rax),
            "rbx" => Some(core.regs.rbx),
            "rcx" => Some(core.regs.rcx),
            "rdx" => Some(core.regs.rdx),
            "rip" => Some(core.regs.rip),
            "rsp" => Some(core.regs.rsp),
            _ => None,
        }
    }

    pub fn cores_count(&self) -> usize {
        self.cores.len()
    }
}
