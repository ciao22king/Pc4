//! Input System - Controller e tastiera

use anyhow::Result;
use tracing::info;

pub struct InputSystem {
    quit_requested: bool,
}

impl InputSystem {
    pub fn new() -> Result<Self> {
        info!("🎮 Input: inizializzazione...");
        Ok(Self { quit_requested: false })
    }

    /// Leggi eventi input e ritorna true se l'utente ha richiesto di uscire
    pub fn poll_quit(&self) -> bool {
        // TODO: polling da winit event loop
        self.quit_requested
    }
}
