//! HLE libScePad - DualShock 4 controller.
//!
//! The front end pushes the current controller state into the
//! [`HleContext`](super::HleContext); `scePadReadState` copies it into the
//! guest buffer. No host gamepad API is used: the GUI already owns input.

use tracing::debug;

use super::{HleContext, PAD_DATA_SIZE};

/// Error code the emulator returns for a bad guest pointer.
const SCE_PAD_ERROR_INVALID_ARG: u64 = 0x8002_0006;

pub fn hle_pad_init(_ctx: &HleContext, _args: &[u64]) -> u64 {
    debug!("scePadInit()");
    0 // SCE_OK
}

/// Returns the pad handle. A single emulated pad exists, so the handle is 0.
pub fn hle_pad_open(ctx: &HleContext, args: &[u64]) -> u64 {
    let user_id = args.first().copied().unwrap_or(0);
    debug!("scePadOpen(userId={})", user_id);

    if !ctx.pad().connected {
        return 0;
    }

    1
}

pub fn hle_pad_read_state(ctx: &HleContext, args: &[u64]) -> u64 {
    let handle = args.first().copied().unwrap_or(0);
    let data_addr = args.get(1).copied().unwrap_or(0);
    let pad = ctx.pad();

    debug!(
        "scePadReadState(handle={}, data={:#x}, buttons={:#x})",
        handle, data_addr, pad.buttons
    );

    if handle == 0 || data_addr == 0 {
        return SCE_PAD_ERROR_INVALID_ARG;
    }

    // Clear the whole structure first: titles read fields the emulator does not
    // fill yet (touch, gyro, timestamp) and must see zeroes, not heap garbage.
    let zeroes = vec![0u8; PAD_DATA_SIZE as usize];
    if ctx.memory().write_bytes(data_addr, &zeroes).is_err() {
        return SCE_PAD_ERROR_INVALID_ARG;
    }

    let state = pad.to_guest_bytes();
    if ctx.memory().write_bytes(data_addr, &state).is_err() {
        return SCE_PAD_ERROR_INVALID_ARG;
    }

    0 // SCE_OK
}

/// Releases the pad. The emulated pad keeps working after a close, because
/// titles reopen it between menu transitions.
pub fn hle_pad_close(_ctx: &HleContext, args: &[u64]) -> u64 {
    debug!("scePadClose({})", args.first().copied().unwrap_or(0));
    0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hle::PadState;
    use crate::memory::MemorySystem;
    use std::sync::Arc;

    fn context() -> HleContext {
        let memory = Arc::new(MemorySystem::new(64 * 1024 * 1024).unwrap());
        HleContext::new(memory).unwrap()
    }

    #[test]
    fn read_state_copies_the_pad_into_guest_memory() {
        let ctx = context();
        let buffer = ctx.malloc(PAD_DATA_SIZE);

        ctx.set_pad(PadState {
            buttons: 0x0000_4000, // CROSS
            lx: 10,
            ly: 20,
            rx: 200,
            ry: 250,
            l2: 0,
            r2: 255,
            connected: true,
        });

        assert_eq!(hle_pad_read_state(&ctx, &[1, buffer]), 0);

        let bytes = ctx.memory().read_bytes(buffer, 10).unwrap();
        assert_eq!(&bytes[0..4], &[0x00, 0x40, 0x00, 0x00]);
        assert_eq!(&bytes[4..10], &[10, 20, 200, 250, 0, 255]);
    }

    #[test]
    fn unread_sensor_fields_are_zeroed() {
        let ctx = context();
        let buffer = ctx.malloc(PAD_DATA_SIZE);
        ctx.memory().write_bytes(buffer, &[0xAA; 16]).unwrap();

        assert_eq!(hle_pad_read_state(&ctx, &[1, buffer]), 0);

        let tail = ctx.memory().read_bytes(buffer + 16, 16).unwrap();
        assert_eq!(tail, vec![0u8; 16]);
    }

    #[test]
    fn a_bad_buffer_is_reported_not_ignored() {
        let ctx = context();

        assert_eq!(
            hle_pad_read_state(&ctx, &[1, 0xdead_0000]),
            SCE_PAD_ERROR_INVALID_ARG
        );
        assert_eq!(hle_pad_read_state(&ctx, &[0, 0x1000]), SCE_PAD_ERROR_INVALID_ARG);
    }

    #[test]
    fn open_returns_a_handle_for_a_connected_pad() {
        let ctx = context();
        assert_eq!(hle_pad_open(&ctx, &[0]), 1);

        ctx.set_pad(PadState::default());
        assert_eq!(hle_pad_open(&ctx, &[0]), 0, "no pad, no handle");
    }
}
