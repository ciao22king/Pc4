//! HLE libc - Implementazione indipendente delle funzioni C standard

use tracing::debug;

pub fn hle_malloc(args: &[u64]) -> u64 {
    let size = args.get(0).copied().unwrap_or(0);
    debug!("malloc({})", size);
    // TODO: allocare nella memoria virtuale dell'emulatore
    0x1000_0000 // placeholder
}

pub fn hle_free(args: &[u64]) -> u64 {
    let ptr = args.get(0).copied().unwrap_or(0);
    debug!("free({:#x})", ptr);
    // TODO: deallocare dalla memoria virtuale
    0
}

pub fn hle_memset(args: &[u64]) -> u64 {
    let _dst = args.get(0).copied().unwrap_or(0);
    let _val = args.get(1).copied().unwrap_or(0);
    let _len = args.get(2).copied().unwrap_or(0);
    debug!("memset({:#x}, {}, {})", _dst, _val, _len);
    // TODO: scrivi in memoria virtuale
    _dst
}

pub fn hle_memcpy(args: &[u64]) -> u64 {
    let dst = args.get(0).copied().unwrap_or(0);
    debug!("memcpy({:#x}, ...)", dst);
    dst
}

pub fn hle_strlen(args: &[u64]) -> u64 {
    debug!("strlen({:#x})", args.get(0).copied().unwrap_or(0));
    0
}

pub fn hle_printf(args: &[u64]) -> u64 {
    debug!("printf({:#x})", args.get(0).copied().unwrap_or(0));
    0
}

pub fn hle_sprintf(_args: &[u64]) -> u64 {
    debug!("sprintf(...)");
    0
}
