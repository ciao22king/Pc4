//! Input System - controller and keyboard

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

    /// Reads input events; returns true when the user asked to quit
    pub fn poll_quit(&self) -> bool {
        // TODO: poll from the winit event loop
        self.quit_requested
    }
}
