//! Audio - HLE side of libSceAudio plus the buffer that feeds the device.
//!
//! Titles submit 48 kHz float buffers. The host device may run at another rate
//! and at another buffer size, so submissions are resampled and queued in a
//! ring that the output callback drains.
//!
//! There is no device backend yet: opening one without a device present would
//! fail at start-up on headless machines, and the container this is developed
//! in has no sound card. Everything below the device is implemented and tested,
//! so the backend only has to call [`AudioSystem::pull_samples`] from its
//! callback.

use anyhow::Result;
use parking_lot::RwLock;
use std::sync::atomic::{AtomicU64, Ordering};
use tracing::{debug, info};

/// PS4 titles mix at 48 kHz.
pub const GUEST_SAMPLE_RATE: u32 = 48_000;

/// Frames kept in the queue (1 second at 48 kHz), enough to absorb a stall.
const RING_FRAMES: usize = 48_000;

/// Interleaved float sample queue.
///
/// Overflow drops the oldest audio: a title that outruns the device should hear
/// a glitch, never a growing delay.
pub struct SampleRing {
    data: Vec<f32>,
    channels: usize,
    read: usize,
    write: usize,
    len: usize,
    dropped: u64,
}

impl SampleRing {
    pub fn new(channels: usize, frames: usize) -> Self {
        Self {
            data: vec![0.0; channels * frames],
            channels,
            read: 0,
            write: 0,
            len: 0,
            dropped: 0,
        }
    }

    pub fn channels(&self) -> usize {
        self.channels
    }

    /// Frames currently queued.
    pub fn len(&self) -> usize {
        self.len
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Frames discarded because the queue was full.
    pub fn dropped(&self) -> u64 {
        self.dropped
    }

    /// Appends interleaved samples, dropping the oldest frames if needed.
    pub fn push(&mut self, samples: &[f32]) {
        let frames = samples.len() / self.channels;
        let capacity = self.data.len() / self.channels;

        if frames > capacity {
            // Only the newest second can be heard anyway.
            self.push(&samples[samples.len() - capacity * self.channels..]);
            return;
        }

        while self.len + frames > capacity {
            self.pop_frame();
            self.dropped += 1;
        }

        for frame in samples.chunks_exact(self.channels) {
            let base = self.write * self.channels;
            self.data[base..base + self.channels].copy_from_slice(frame);
            self.write = (self.write + 1) % capacity;
            self.len += 1;
        }
    }

    /// Fills `out` with interleaved samples, returning how many frames were
    /// written. A short read means the queue ran dry: the caller should pad with
    /// silence, which it does by leaving the tail of `out` untouched.
    pub fn pull(&mut self, out: &mut [f32]) -> usize {
        let requested = out.len() / self.channels;
        let frames = requested.min(self.len);
        let capacity = self.data.len() / self.channels;

        for frame in 0..frames {
            let base = self.read * self.channels;
            let target = frame * self.channels;
            out[target..target + self.channels]
                .copy_from_slice(&self.data[base..base + self.channels]);
            self.read = (self.read + 1) % capacity;
        }

        self.len -= frames;
        frames
    }

    fn pop_frame(&mut self) {
        let capacity = self.data.len() / self.channels;
        self.read = (self.read + 1) % capacity;
        self.len -= 1;
    }
}

/// Linear resampling between two rates.
///
/// Enough for menu music and dialogue; a title with a lot of high-frequency
/// content would want a windowed-sinc resampler.
pub fn resample(input: &[f32], channels: usize, from: u32, to: u32) -> Vec<f32> {
    if from == to || input.is_empty() || to == 0 || from == 0 {
        return input.to_vec();
    }

    let in_frames = input.len() / channels;
    let ratio = from as f64 / to as f64;
    let out_frames = ((in_frames as f64) / ratio).ceil() as usize;
    let mut out = Vec::with_capacity(out_frames * channels);

    for frame in 0..out_frames {
        let position = frame as f64 * ratio;
        let index = position.floor() as usize;
        let fraction = (position - index as f64) as f32;
        let next = (index + 1).min(in_frames - 1);

        for channel in 0..channels {
            let a = input[index * channels + channel];
            let b = input[next * channels + channel];
            out.push(a + (b - a) * fraction);
        }
    }

    out
}

/// Emulated audio output.
pub struct AudioSystem {
    initialized: bool,
    sample_rate: u32,
    channels: u8,
    ring: RwLock<SampleRing>,
    underruns: AtomicU64,
}

impl AudioSystem {
    pub fn new() -> Result<Self> {
        info!("Audio: initialising");

        Ok(Self {
            initialized: true,
            sample_rate: GUEST_SAMPLE_RATE,
            channels: 2,
            ring: RwLock::new(SampleRing::new(2, RING_FRAMES)),
            underruns: AtomicU64::new(0),
        })
    }

    /// Samples the guest submits, resampled into the queue.
    pub fn play(&self, samples: &[f32]) -> Result<()> {
        if !self.initialized || samples.is_empty() {
            return Ok(());
        }

        let device_rate = self.sample_rate;
        let converted = resample(samples, self.channels as usize, GUEST_SAMPLE_RATE, device_rate);
        self.ring.write().push(&converted);
        debug!(
            "Audio: queued {} frames at {} Hz",
            converted.len() / self.channels as usize,
            device_rate
        );
        Ok(())
    }

    /// Drains up to `out.len()` samples for the device callback.
    pub fn pull_samples(&self, out: &mut [f32]) -> usize {
        let frames = self.ring.write().pull(out);
        let requested = out.len() / self.channels.max(1) as usize;
        if frames < requested {
            self.underruns.fetch_add(1, Ordering::Relaxed);
        }
        frames
    }

    /// Frames waiting to be played.
    pub fn queued_frames(&self) -> usize {
        self.ring.read().len()
    }

    /// Number of callbacks that found the queue short.
    pub fn underruns(&self) -> u64 {
        self.underruns.load(Ordering::Relaxed)
    }

    /// Frames the queue had to drop because the guest outran the device.
    pub fn dropped_frames(&self) -> u64 {
        self.ring.read().dropped()
    }

    /// Sets the host device rate; the queue is rebuilt to keep the latency.
    pub fn set_device_rate(&mut self, rate: u32) {
        if rate == 0 || rate == self.sample_rate {
            return;
        }
        self.sample_rate = rate;
        self.ring = RwLock::new(SampleRing::new(self.channels as usize, rate as usize));
    }

    pub fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    pub fn channels(&self) -> u8 {
        self.channels
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ramp(frames: usize, channels: usize) -> Vec<f32> {
        (0..frames * channels).map(|i| i as f32).collect()
    }

    #[test]
    fn the_ring_returns_frames_in_order() {
        let mut ring = SampleRing::new(2, 16);
        ring.push(&[1.0, 2.0, 3.0, 4.0, 5.0, 6.0]);

        let mut out = [0.0f32; 4];
        assert_eq!(ring.pull(&mut out), 2);
        assert_eq!(out, [1.0, 2.0, 3.0, 4.0]);
        assert_eq!(ring.len(), 1);
    }

    #[test]
    fn the_ring_wraps_around_its_buffer() {
        let mut ring = SampleRing::new(1, 4);

        for value in 0..10 {
            ring.push(&[value as f32]);
            let mut out = [0.0f32; 1];
            assert_eq!(ring.pull(&mut out), 1);
            assert_eq!(out[0], value as f32);
        }
    }

    #[test]
    fn overflow_drops_the_oldest_audio() {
        let mut ring = SampleRing::new(1, 4);
        ring.push(&[1.0, 2.0, 3.0, 4.0]);
        ring.push(&[5.0, 6.0]);

        assert_eq!(ring.len(), 4, "capacity is respected");
        assert_eq!(ring.dropped(), 2);

        let mut out = [0.0f32; 4];
        ring.pull(&mut out);
        assert_eq!(out, [3.0, 4.0, 5.0, 6.0], "the oldest frames go first");
    }

    #[test]
    fn a_push_larger_than_the_queue_keeps_the_newest_part() {
        let mut ring = SampleRing::new(1, 4);
        let huge: Vec<f32> = (0..100).map(|i| i as f32).collect();
        ring.push(&huge);

        let mut out = [0.0f32; 4];
        ring.pull(&mut out);
        assert_eq!(out, [96.0, 97.0, 98.0, 99.0]);
    }

    #[test]
    fn resampling_to_the_same_rate_is_identity() {
        let input = ramp(8, 2);
        assert_eq!(resample(&input, 2, 48_000, 48_000), input);
    }

    #[test]
    fn resampling_doubles_the_rate_by_interpolating() {
        let input = vec![0.0, 1.0];
        let output = resample(&input, 1, 2, 4);

        assert_eq!(output.len(), 4);
        assert!((output[0] - 0.0).abs() < 1e-6);
        assert!((output[1] - 0.5).abs() < 1e-6);
        assert!((output[2] - 1.0).abs() < 1e-6);
        assert!((output[3] - 1.0).abs() < 1e-6, "the tail holds the last sample");
    }

    #[test]
    fn resampling_keeps_the_channel_layout() {
        let input = vec![1.0, -1.0, 1.0, -1.0];
        let output = resample(&input, 2, 48_000, 24_000);

        assert_eq!(output.len() % 2, 0);
        for frame in output.chunks(2) {
            assert_eq!(frame, [1.0, -1.0]);
        }
    }

    #[test]
    fn playing_queues_resampled_audio() {
        let audio = AudioSystem::new().unwrap();
        audio.play(&ramp(480, 2)).unwrap();

        assert_eq!(audio.queued_frames(), 480);
        assert_eq!(audio.sample_rate(), GUEST_SAMPLE_RATE);
    }

    #[test]
    fn a_short_queue_counts_as_an_underrun() {
        let audio = AudioSystem::new().unwrap();
        audio.play(&[1.0, 1.0]).unwrap();

        let mut out = [0.0f32; 8];
        assert_eq!(audio.pull_samples(&mut out), 1);
        assert_eq!(audio.underruns(), 1);
        assert_eq!(out[0..2], [1.0, 1.0]);
        assert_eq!(out[2..], [0.0; 6], "the device gets silence, not noise");
    }

    #[test]
    fn changing_the_device_rate_rebuilds_the_queue() {
        let mut audio = AudioSystem::new().unwrap();
        audio.play(&ramp(100, 2)).unwrap();

        audio.set_device_rate(44_100);

        assert_eq!(audio.sample_rate(), 44_100);
        assert_eq!(audio.queued_frames(), 0);
    }
}
