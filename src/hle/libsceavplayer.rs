//! HLE libSceAvPlayer - Media Player stub
//! Independent reimplementation

use tracing::debug;

pub fn hle_avplayer_init(_args: &[u64]) -> u64 {
    debug!("sceAvPlayerInit()");
    0
}
