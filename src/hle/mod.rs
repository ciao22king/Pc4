//! HLE (High Level Emulation) - PS4 libraries
//!
//! Independent reimplementation of the PS4 libraries (libSce*).
//!
//! LEGAL NOTE: these are ORIGINAL implementations based on:
//! - Reverse engineering (lawful for interoperability)
//! - Public documentation
//! - Observed behaviour
//!
//! It is not a copy of the Sony libraries and ships no Sony code.
//!
//! Every function receives the [`HleContext`], which is what makes them real:
//! `malloc` hands out guest memory, `memset` writes it, `strlen` reads it, and
//! `scePadReadState` reports the state the front end collected.

pub mod libc;
pub mod libkernel;
pub mod libscepad;
pub mod libsceavplayer;
pub mod libscengs;

use anyhow::Result;
use parking_lot::RwLock;
use std::collections::HashMap;
use std::sync::Arc;
use tracing::{debug, warn};

use crate::memory::{MemoryProtection, MemorySystem};

/// Signature of an HLE function.
pub type HleFunction = fn(&HleContext, &[u64]) -> u64;

/// Guest address space reserved for the C heap.
const HEAP_BASE: u64 = 0x0000_0200_0000_0000;
const HEAP_SIZE: u64 = 256 * 1024 * 1024;

/// malloc alignment, the x86-64 ABI default.
const MALLOC_ALIGN: u64 = 16;

/// Size of the ScePadData block written for the guest.
pub const PAD_DATA_SIZE: u64 = 0x100;

/// Controller state as seen by the emulated pad.
///
/// The front end fills this in; `scePadReadState` copies it into guest memory.
#[derive(Debug, Clone, Copy, Default)]
pub struct PadState {
    pub buttons: u32,
    pub lx: u8,
    pub ly: u8,
    pub rx: u8,
    pub ry: u8,
    pub l2: u8,
    pub r2: u8,
    pub connected: bool,
}

impl PadState {
    /// Neutral sticks, no buttons, pad plugged in.
    pub fn resting() -> Self {
        Self {
            lx: 128,
            ly: 128,
            rx: 128,
            ry: 128,
            connected: true,
            ..Default::default()
        }
    }

    /// Serialises the part of `ScePadData` that titles actually read.
    ///
    /// `buttons` is a u32 at offset 0, then the two sticks and the two analog
    /// triggers at offsets 4 to 9. The rest of the structure (touch pad, gyro,
    /// timestamp) stays zeroed until those sensors exist.
    pub fn to_guest_bytes(&self) -> [u8; 10] {
        let buttons = self.buttons.to_le_bytes();
        [
            buttons[0], buttons[1], buttons[2], buttons[3],
            self.lx, self.ly, self.rx, self.ry, self.l2, self.r2,
        ]
    }
}

/// Everything an HLE call may touch.
pub struct HleContext {
    memory: Arc<MemorySystem>,
    /// Next free address in the C heap.
    heap_next: RwLock<u64>,
    pad: RwLock<PadState>,
}

impl HleContext {
    pub fn new(memory: Arc<MemorySystem>) -> Result<Self> {
        memory.mmap(
            HEAP_BASE,
            HEAP_SIZE,
            MemoryProtection::READ_WRITE,
            "hle_heap",
        )?;

        Ok(Self {
            memory,
            heap_next: RwLock::new(HEAP_BASE),
            pad: RwLock::new(PadState::resting()),
        })
    }

    pub fn memory(&self) -> &Arc<MemorySystem> {
        &self.memory
    }

    /// Allocates guest memory, 16-byte aligned. Returns 0 when out of heap.
    ///
    /// A bump allocator matches how a title behaves at start-up and cannot
    /// fragment. `free` is a no-op for now, so a long session that allocates
    /// and frees in a loop would exhaust the heap: the fix is a real allocator,
    /// and this comment is the reminder.
    pub fn malloc(&self, size: u64) -> u64 {
        if size == 0 {
            return 0;
        }

        let mut next = self.heap_next.write();
        let start = (*next + MALLOC_ALIGN - 1) & !(MALLOC_ALIGN - 1);
        let end = start + size;
        if end > HEAP_BASE + HEAP_SIZE {
            return 0;
        }

        *next = end;
        start
    }

    /// Bytes handed out by [`Self::malloc`] so far.
    pub fn heap_used(&self) -> u64 {
        *self.heap_next.read() - HEAP_BASE
    }

    /// Drops the whole heap, as if the process had exited.
    pub fn heap_reset(&self) {
        *self.heap_next.write() = HEAP_BASE;
    }

    /// Reads a NUL-terminated guest string.
    pub fn read_cstring(&self, addr: u64) -> Result<Vec<u8>> {
        let mut out = Vec::new();
        let mut chunk = vec![0u8; 256];
        let mut cursor = addr;

        loop {
            self.memory.read_bytes_into(cursor, &mut chunk)?;
            if let Some(end) = chunk.iter().position(|byte| *byte == 0) {
                out.extend_from_slice(&chunk[..end]);
                return Ok(out);
            }
            out.extend_from_slice(&chunk);
            cursor += chunk.len() as u64;

            if out.len() > 64 * 1024 {
                anyhow::bail!("string at {:#x} is not terminated", addr);
            }
        }
    }

    pub fn set_pad(&self, state: PadState) {
        *self.pad.write() = state;
    }

    pub fn pad(&self) -> PadState {
        *self.pad.read()
    }
}

/// HLE function registry.
pub struct HleRegistry {
    functions: HashMap<String, HleFunction>,
}

impl Default for HleRegistry {
    fn default() -> Self {
        Self::new()
    }
}

impl HleRegistry {
    pub fn new() -> Self {
        let mut reg = Self {
            functions: HashMap::new(),
        };

        reg.register_libc();
        reg.register_libkernel();
        reg.register_libscepad();

        reg
    }

    pub fn register(&mut self, name: &str, func: HleFunction) {
        debug!("HLE: registered {}", name);
        self.functions.insert(name.to_string(), func);
    }

    pub fn lookup(&self, name: &str) -> Option<HleFunction> {
        self.functions.get(name).copied()
    }

    /// Number of functions the emulator provides.
    pub fn len(&self) -> usize {
        self.functions.len()
    }

    pub fn is_empty(&self) -> bool {
        self.functions.is_empty()
    }

    pub fn call(&self, context: &HleContext, name: &str, args: &[u64]) -> Result<u64> {
        match self.lookup(name) {
            Some(func) => Ok(func(context, args)),
            None => {
                warn!("HLE: function not implemented: {}", name);
                Ok(0)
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
        self.register(
            "sceKernelAllocateMainDirectMemory",
            libkernel::hle_alloc_main_memory,
        );
        self.register("sceKernelMapDirectMemory", libkernel::hle_map_direct_memory);
    }

    fn register_libscepad(&mut self) {
        self.register("scePadInit", libscepad::hle_pad_init);
        self.register("scePadOpen", libscepad::hle_pad_open);
        self.register("scePadReadState", libscepad::hle_pad_read_state);
        self.register("scePadClose", libscepad::hle_pad_close);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn context() -> HleContext {
        let memory = Arc::new(MemorySystem::new(64 * 1024 * 1024).unwrap());
        HleContext::new(memory).unwrap()
    }

    #[test]
    fn malloc_is_aligned_and_moves_forward() {
        let ctx = context();

        let first = ctx.malloc(1);
        let second = ctx.malloc(8);

        assert_ne!(first, 0);
        assert_eq!(first % 16, 0);
        assert_eq!(second % 16, 0);
        assert!(second >= first + 16);
        assert_eq!(ctx.heap_used(), second + 8 - HEAP_BASE);
    }

    #[test]
    fn malloc_returns_zero_when_the_heap_is_exhausted() {
        let ctx = context();

        assert_ne!(ctx.malloc(HEAP_SIZE - 1), 0);
        assert_eq!(ctx.malloc(64), 0, "the heap must fail, not wrap around");
    }

    #[test]
    fn heap_reset_returns_the_space() {
        let ctx = context();

        ctx.malloc(4096);
        assert!(ctx.heap_used() > 0);

        ctx.heap_reset();
        assert_eq!(ctx.heap_used(), 0);
    }

    #[test]
    fn a_registry_call_reaches_guest_memory() {
        let ctx = context();
        let registry = HleRegistry::new();
        let buffer = ctx.malloc(64);

        let result = registry
            .call(&ctx, "memset", &[buffer, b'x' as u64, 8])
            .unwrap();
        assert_eq!(result, buffer);

        let written = ctx.memory().read_bytes(buffer, 8).unwrap();
        assert_eq!(written, vec![b'x'; 8]);
    }

    #[test]
    fn read_cstring_stops_at_the_terminator() {
        let ctx = context();
        let buffer = ctx.malloc(32);
        ctx.memory()
            .write_bytes(buffer, b"app0:/eboot.bin\0tail")
            .unwrap();

        let text = ctx.read_cstring(buffer).unwrap();
        assert_eq!(text, b"app0:/eboot.bin");
    }

    #[test]
    fn pad_state_defaults_to_a_connected_neutral_pad() {
        let ctx = context();
        let pad = ctx.pad();

        assert!(pad.connected);
        assert_eq!((pad.lx, pad.ly, pad.rx, pad.ry), (128, 128, 128, 128));
        assert_eq!(pad.buttons, 0);
    }
}
