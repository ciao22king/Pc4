//! HLE (High Level Emulation) - Librerie PS4
//! 
//! Reimplementazione indipendente delle librerie PS4 (libSce*).
//! 
//! NOTA LEGALE: Queste sono implementazioni ORIGINALI basate su:
//! - Reverse engineering (legale per interoperabilità)
//! - Documentazione pubblica
//! - Comportamento osservato
//! 
//! NON è una copia delle librerie Sony. NON ridistribuisce codice Sony.

pub mod libc;
pub mod libkernel;
pub mod libscepad;
pub mod libsceavplayer;
pub mod libscengs;

use anyhow::Result;
use std::collections::HashMap;
use tracing::{debug, warn};

/// Tipo funzione HLE
pub type HleFunction = fn(&[u64]) -> u64;

/// Registro funzioni HLE
pub struct HleRegistry {
    functions: HashMap<String, HleFunction>,
}

impl HleRegistry {
    pub fn new() -> Self {
        let mut reg = Self {
            functions: HashMap::new(),
        };
        
        // Registra tutte le funzioni HLE disponibili
        reg.register_libc();
        reg.register_libkernel();
        reg.register_libscepad();
        
        reg
    }

    pub fn register(&mut self, name: &str, func: HleFunction) {
        debug!("HLE: registrazione {}", name);
        self.functions.insert(name.to_string(), func);
    }

    pub fn lookup(&self, name: &str) -> Option<HleFunction> {
        self.functions.get(name).copied()
    }

    pub fn call(&self, name: &str, args: &[u64]) -> Result<u64> {
        match self.lookup(name) {
            Some(func) => Ok(func(args)),
            None => {
                warn!("HLE: funzione non implementata: {}", name);
                Ok(0) // STUB
            }
        }
    }

    fn register_libc(&mut self) {
        self.register("malloc", libc::hle_malloc);
        self.register("free", libc::hle_free);
        self.register("memset", libc::hle_memset);
        self.register("memcpy", libc::hle_memcpy);
        self.register("strlen", libc::hle_strlen);
        self.register("printf", libc::hle_printf);
        self.register("sprintf", libc::hle_sprintf);
    }

    fn register_libkernel(&mut self) {
        self.register("sceKernelGetProcessTime", libkernel::hle_get_process_time);
        self.register("sceKernelUsleep", libkernel::hle_usleep);
        self.register("sceKernelSleep", libkernel::hle_sleep);
        self.register("sceKernelCreateThread", libkernel::hle_create_thread);
        self.register("sceKernelStartThread", libkernel::hle_start_thread);
        self.register("sceKernelDeleteThread", libkernel::hle_delete_thread);
        self.register("sceKernelGetSystemTimeWide", libkernel::hle_get_system_time);
        self.register("sceKernelAllocateMainDirectMemory", libkernel::hle_alloc_main_memory);
        self.register("sceKernelMapDirectMemory", libkernel::hle_map_direct_memory);
    }

    fn register_libscepad(&mut self) {
        self.register("scePadInit", libscepad::hle_pad_init);
        self.register("scePadOpen", libscepad::hle_pad_open);
        self.register("scePadReadState", libscepad::hle_pad_read_state);
        self.register("scePadClose", libscepad::hle_pad_close);
    }
}
