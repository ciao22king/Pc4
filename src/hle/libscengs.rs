//! HLE libSceNgs - Audio NGS stub
//! Independent reimplementation

use tracing::debug;

pub fn hle_ngs_init(_args: &[u64]) -> u64 {
    debug!("sceNgsInit()");
    0
}
