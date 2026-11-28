//! HLE libSce pad - Controller PS4 DualShock 4 (HLE)
//! Reimplementazione indipendente

use tracing::debug;

/// Stato pulsanti DualShock 4
#[repr(C)]
#[derive(Debug, Default, Clone, Copy)]
pub struct ScePadData {
    pub buttons: u32,     // bitmask pulsanti
    pub lx: u8,           // Analog stick sinistro X
    pub ly: u8,           // Analog stick sinistro Y  
    pub rx: u8,           // Analog stick destro X
    pub ry: u8,           // Analog stick destro Y
    pub l2: u8,           // Trigger L2 analogico
    pub r2: u8,           // Trigger R2 analogico
    pub timestamp: u64,
    pub connected: bool,
}

/// Bit pulsanti DS4
pub mod buttons {
    pub const L3:        u32 = 1 << 1;
    pub const R3:        u32 = 1 << 2;
    pub const OPTIONS:   u32 = 1 << 3;
    pub const UP:        u32 = 1 << 4;
    pub const RIGHT:     u32 = 1 << 5;
    pub const DOWN:      u32 = 1 << 6;
    pub const LEFT:      u32 = 1 << 7;
    pub const L2:        u32 = 1 << 8;
    pub const R2:        u32 = 1 << 9;
    pub const L1:        u32 = 1 << 10;
    pub const R1:        u32 = 1 << 11;
    pub const TRIANGLE:  u32 = 1 << 12;
    pub const CIRCLE:    u32 = 1 << 13;
    pub const CROSS:     u32 = 1 << 14;
    pub const SQUARE:    u32 = 1 << 15;
    pub const TOUCHPAD:  u32 = 1 << 20;
}

pub fn hle_pad_init(_args: &[u64]) -> u64 {
    debug!("scePadInit()");
    0 // SCE_OK
}

pub fn hle_pad_open(args: &[u64]) -> u64 {
    let user_id = args.get(0).copied().unwrap_or(0);
    debug!("scePadOpen(userId={})", user_id);
    0 // handle pad 0
}

pub fn hle_pad_read_state(args: &[u64]) -> u64 {
    let _handle = args.get(0).copied().unwrap_or(0);
    let data_addr = args.get(1).copied().unwrap_or(0);
    
    debug!("scePadReadState(handle={}, data={:#x})", _handle, data_addr);
    
    // TODO: leggi stato reale da gamepad connesso (via SDL2/evdev)
    // Per ora: pad disconnesso
    // In futuro: popola ScePadData con input reali
    
    0 // SCE_OK
}

pub fn hle_pad_close(args: &[u64]) -> u64 {
    debug!("scePadClose({})", args.get(0).copied().unwrap_or(0));
    0
}
