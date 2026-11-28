//! CPU Emulation - AMD Jaguar x86-64
//! 
//! La PS4 usa un processore AMD Jaguar a 8 core x86-64.
//! L'emulazione su host x86-64 permette esecuzione quasi-nativa
//! con solo syscall patching necessario.

use anyhow::Result;
use tracing::{info, debug, trace};
use std::sync::Arc;
use crate::memory::MemorySystem;

/// Registri x86-64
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

/// Modalità di esecuzione CPU
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum CpuMode {
    /// Interprete software (lento ma sempre corretto)
    Interpreter,
    /// JIT via LLVM (veloce)
    Jit,
}

/// CPU Core singolo (PS4 ha 8 core)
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

    /// Esegui un'istruzione (interpreter mode)
    pub fn step_interpreter(&mut self, memory: &MemorySystem) -> Result<()> {
        // Fetch istruzione
        let _instr_bytes = memory.read_bytes(self.regs.rip, 15)?;
        
        // Decode - qui si userebbe un decoder x86 completo
        // Per ora placeholder
        trace!("Core {}: RIP={:#x}", self.id, self.regs.rip);
        
        self.cycles += 1;
        Ok(())
    }
}

/// Sistema CPU completo (8 core)
pub struct Cpu {
    cores: Vec<CpuCore>,
    mode: CpuMode,
    memory: Arc<MemorySystem>,
    
    /// Entry point del gioco
    entry_point: u64,
    
    /// Thread ID del core principale
    main_core: usize,
}

impl Cpu {
    pub fn new(
        num_threads: usize, 
        enable_jit: bool, 
        memory: Arc<MemorySystem>
    ) -> Result<Self> {
        let mode = if enable_jit { CpuMode::Jit } else { CpuMode::Interpreter };
        
        // PS4 ha sempre 8 core fisici
        let num_cores = 8.min(num_threads.max(1));
        
        info!("🖥️  CPU: {} core, modalità {:?}", num_cores, mode);
        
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

    /// Esegui N cicli su tutti i core
    pub fn step(&mut self, cycles: u64) -> Result<()> {
        // Per ora esegui solo core 0 (main thread)
        // In futuro: thread scheduling multi-core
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
                    // JIT: compila blocco basic block e esegui
                    // TODO: implementazione LLVM JIT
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
