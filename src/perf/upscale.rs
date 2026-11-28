//! Spatial upscaling and sharpening for presented frames.
//!
//! A PS4 title renders at 1920x1080, but the emulator can render internally at
//! a lower resolution and scale the result up before presenting. The filters
//! here are ordinary separable resampling kernels (bilinear, Catmull-Rom
//! bicubic, Lanczos-2) followed by an optional contrast-limited sharpening
//! pass.
//!
//! These are CPU implementations. They run today, and they also pin down the
//! behaviour the Vulkan path has to reproduce once it produces frames.

use anyhow::{bail, Result};
use std::f32::consts::PI;

/// An RGBA8 frame.
#[derive(Clone, PartialEq)]
pub struct Frame {
    pub width: u32,
    pub height: u32,
    pub data: Vec<u8>,
}

impl Frame {
    pub fn new(width: u32, height: u32) -> Self {
        Self {
            width,
            height,
            data: vec![0; width as usize * height as usize * 4],
        }
    }

    pub fn filled(width: u32, height: u32, rgba: [u8; 4]) -> Self {
        let mut frame = Self::new(width, height);
        for pixel in frame.data.chunks_exact_mut(4) {
            pixel.copy_from_slice(&rgba);
        }
        frame
    }

    pub fn size(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    pub fn pixel(&self, x: u32, y: u32) -> [u8; 4] {
        let offset = (y as usize * self.width as usize + x as usize) * 4;
        [
            self.data[offset],
            self.data[offset + 1],
            self.data[offset + 2],
            self.data[offset + 3],
        ]
    }

    fn set_pixel(&mut self, x: u32, y: u32, rgba: [u8; 4]) {
        let offset = (y as usize * self.width as usize + x as usize) * 4;
        self.data[offset..offset + 4].copy_from_slice(&rgba);
    }
}

/// Resampling kernel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Filter {
    /// No filtering: nearest neighbour.
    Nearest,
    /// Two-tap linear interpolation.
    Bilinear,
    /// Catmull-Rom bicubic, sharper than bilinear without ringing.
    CatmullRom,
    /// Lanczos with a=2, sharpest of the three at the cost of light ringing.
    Lanczos2,
}

impl Filter {
    pub const ALL: [Self; 4] = [Self::Nearest, Self::Bilinear, Self::CatmullRom, Self::Lanczos2];

    pub fn label(&self) -> &'static str {
        match self {
            Self::Nearest => "Nearest",
            Self::Bilinear => "Bilinear",
            Self::CatmullRom => "Catmull-Rom",
            Self::Lanczos2 => "Lanczos-2",
        }
    }

    /// Radius of the kernel in source pixels.
    fn support(&self) -> f32 {
        match self {
            Self::Nearest => 0.5,
            Self::Bilinear => 1.0,
            Self::CatmullRom => 2.0,
            Self::Lanczos2 => 2.0,
        }
    }
}

/// One source sample that contributes to a destination sample.
#[derive(Debug, Clone, Copy)]
struct Tap {
    index: u32,
    weight: f32,
}

/// A resampler configured for one source and destination size.
///
/// Weights are precomputed so that per-frame work is a pair of dot products.
pub struct Upscaler {
    filter: Filter,
    sharpness: f32,
    source: (u32, u32),
    target: (u32, u32),
    x_taps: Vec<Vec<Tap>>,
    y_taps: Vec<Vec<Tap>>,
    scratch: Vec<f32>,
}

impl Upscaler {
    pub fn new(filter: Filter, sharpness: f32, source: (u32, u32), target: (u32, u32)) -> Result<Self> {
        if source.0 == 0 || source.1 == 0 {
            bail!("source frame is empty: {}x{}", source.0, source.1);
        }
        if target.0 == 0 || target.1 == 0 {
            bail!("target frame is empty: {}x{}", target.0, target.1);
        }

        Ok(Self {
            filter,
            sharpness: sharpness.clamp(0.0, 1.0),
            source,
            target,
            x_taps: build_taps(source.0, target.0, filter),
            y_taps: build_taps(source.1, target.1, filter),
            scratch: Vec::new(),
        })
    }

    pub fn matches(&self, source: (u32, u32), target: (u32, u32)) -> bool {
        self.source == source && self.target == target
    }

    pub fn filter(&self) -> Filter {
        self.filter
    }

    pub fn sharpness(&self) -> f32 {
        self.sharpness
    }

    /// Resamples `source` into `target`, then sharpens the result.
    pub fn run(&mut self, source: &Frame, target: &mut Frame) -> Result<()> {
        if source.size() != self.source {
            bail!(
                "unexpected source size {}x{}, expected {}x{}",
                source.width,
                source.height,
                self.source.0,
                self.source.1
            );
        }
        if target.size() != self.target {
            bail!(
                "unexpected target size {}x{}, expected {}x{}",
                target.width,
                target.height,
                self.target.0,
                self.target.1
            );
        }

        let src_w = source.width as usize;
        let src_h = source.height as usize;
        let dst_w = target.width as usize;

        // Horizontal pass: source -> scratch, kept in f32 to avoid quantising
        // twice when a vertical pass and a sharpen follow.
        self.scratch.resize(dst_w * src_h * 4, 0.0);
        for y in 0..src_h {
            let row = y * src_w * 4;
            for (x, taps) in self.x_taps.iter().enumerate() {
                let mut acc = [0.0f32; 4];
                for tap in taps {
                    let offset = row + tap.index as usize * 4;
                    for channel in 0..4 {
                        acc[channel] += source.data[offset + channel] as f32 * tap.weight;
                    }
                }
                let out = (y * dst_w + x) * 4;
                self.scratch[out..out + 4].copy_from_slice(&acc);
            }
        }

        // Vertical pass: scratch -> target, rounded once.
        for (y, taps) in self.y_taps.iter().enumerate() {
            for x in 0..dst_w {
                let mut acc = [0.0f32; 4];
                for tap in taps {
                    let offset = (tap.index as usize * dst_w + x) * 4;
                    for channel in 0..4 {
                        acc[channel] += self.scratch[offset + channel] * tap.weight;
                    }
                }
                for channel in 0..4 {
                    acc[channel] = acc[channel].clamp(0.0, 255.0);
                }
                target.set_pixel(x as u32, y as u32, [
                    round_u8(acc[0]),
                    round_u8(acc[1]),
                    round_u8(acc[2]),
                    round_u8(acc[3]),
                ]);
            }
        }

        if self.sharpness > 0.0 {
            sharpen(target, self.sharpness);
        }

        Ok(())
    }
}

fn round_u8(value: f32) -> u8 {
    (value + 0.5) as u8
}

/// Kernel evaluated at `x` source pixels from its centre.
fn kernel(filter: Filter, x: f32) -> f32 {
    let x = x.abs();
    match filter {
        Filter::Nearest => {
            if x < 0.5 {
                1.0
            } else {
                0.0
            }
        }
        Filter::Bilinear => {
            if x < 1.0 {
                1.0 - x
            } else {
                0.0
            }
        }
        Filter::CatmullRom => bicubic(x, 0.0, 0.5),
        Filter::Lanczos2 => {
            if x < 1e-6 {
                1.0
            } else if x >= 2.0 {
                0.0
            } else {
                let px = PI * x;
                2.0 * px.sin() * (px * 0.5).sin() / (px * px)
            }
        }
    }
}

/// Mitchell-Netravali cubic with parameters `b` and `c`.
fn bicubic(x: f32, b: f32, c: f32) -> f32 {
    let x2 = x * x;
    let x3 = x2 * x;

    if x < 1.0 {
        ((12.0 - 9.0 * b - 6.0 * c) * x3
            + (-18.0 + 12.0 * b + 6.0 * c) * x2
            + (6.0 - 2.0 * b))
            / 6.0
    } else if x < 2.0 {
        ((-b - 6.0 * c) * x3
            + (6.0 * b + 30.0 * c) * x2
            + (-12.0 * b - 48.0 * c) * x
            + (8.0 * b + 24.0 * c))
            / 6.0
    } else {
        0.0
    }
}

/// Precomputes the taps of every destination sample.
///
/// Downscaling widens the kernel by the scale factor, which is the standard way
/// to keep a separable filter from aliasing when it is used to shrink.
fn build_taps(source_len: u32, target_len: u32, filter: Filter) -> Vec<Vec<Tap>> {
    let scale = target_len as f32 / source_len as f32;
    let kernel_scale = scale.min(1.0);
    let support = filter.support() / kernel_scale;
    let last = source_len as i64 - 1;

    (0..target_len)
        .map(|index| {
            let centre = (index as f32 + 0.5) / scale - 0.5;
            let first = (centre - support).floor() as i64;
            let last_tap = (centre + support).ceil() as i64;

            let mut taps: Vec<Tap> = Vec::with_capacity(4);
            let mut total = 0.0f32;
            for j in first..=last_tap {
                let weight = kernel(filter, (j as f32 - centre) * kernel_scale);
                if weight.abs() < 1e-6 {
                    continue;
                }
                taps.push(Tap {
                    index: j.clamp(0, last) as u32,
                    weight,
                });
                total += weight;
            }

            if total.abs() < 1e-6 {
                return vec![Tap {
                    index: centre.round().clamp(0.0, last as f32) as u32,
                    weight: 1.0,
                }];
            }

            for tap in &mut taps {
                tap.weight /= total;
            }
            taps
        })
        .collect()
}

/// Unsharp mask limited to the local 5-tap range.
///
/// Clamping to the range of the neighbourhood means the pass can restore edge
/// contrast but cannot invent overshoot, so no halos appear.
fn sharpen(frame: &mut Frame, amount: f32) {
    let width = frame.width as usize;
    let height = frame.height as usize;
    if width < 3 || height < 3 {
        return;
    }

    let row_len = width * 4;
    let mut previous = vec![0u8; row_len];
    let mut current = vec![0u8; row_len];
    let mut next = vec![0u8; row_len];

    previous.copy_from_slice(&frame.data[..row_len]);

    for y in 0..height {
        let row = y * row_len;
        current.copy_from_slice(&frame.data[row..row + row_len]);
        if y + 1 < height {
            next.copy_from_slice(&frame.data[row + row_len..row + 2 * row_len]);
        } else {
            next.copy_from_slice(&current);
        }

        for x in 0..width {
            let left = if x == 0 { 0 } else { (x - 1) * 4 };
            let right = if x + 1 < width { (x + 1) * 4 } else { x * 4 };
            let centre = x * 4;

            for channel in 0..4 {
                let c = current[centre + channel] as f32;
                let l = current[left + channel] as f32;
                let r = current[right + channel] as f32;
                let u = previous[centre + channel] as f32;
                let d = next[centre + channel] as f32;

                let average = (l + r + u + d) * 0.25;
                let low = c.min(l).min(r).min(u).min(d);
                let high = c.max(l).max(r).max(u).max(d);
                let sharpened = (c + amount * (c - average)).clamp(low, high);

                current[centre + channel] = round_u8(sharpened);
            }
        }

        frame.data[row..row + row_len].copy_from_slice(&current);
        previous.copy_from_slice(&current);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ramp(width: u32, height: u32) -> Frame {
        let mut frame = Frame::new(width, height);
        for y in 0..height {
            for x in 0..width {
                let value = ((x * 255) / width.max(1)) as u8;
                frame.set_pixel(x, y, [value, value, value, 255]);
            }
        }
        frame
    }

    fn step_edge(width: u32, height: u32) -> Frame {
        let mut frame = Frame::new(width, height);
        for y in 0..height {
            for x in 0..width {
                let value = if x < width / 2 { 0 } else { 255 };
                frame.set_pixel(x, y, [value, value, value, 255]);
            }
        }
        frame
    }

    fn min_max_gradient(frame: &Frame) -> i32 {
        let mut previous: Option<i32> = None;
        let mut peak = 0;
        for x in 0..frame.width {
            let value = frame.pixel(x, frame.height / 2)[0] as i32;
            if let Some(prev) = previous {
                peak = peak.max((value - prev).abs());
            }
            previous = Some(value);
        }
        peak
    }

    #[test]
    fn nearest_doubles_a_frame_without_inventing_pixels() {
        let source = ramp(4, 2);
        let mut target = Frame::new(8, 4);
        let mut upscaler = Upscaler::new(Filter::Nearest, 0.0, (4, 2), (8, 4)).unwrap();
        upscaler.run(&source, &mut target).unwrap();

        assert_eq!(target.size(), (8, 4));
        for y in 0..4 {
            for x in 0..8 {
                assert_eq!(
                    target.pixel(x, y),
                    source.pixel(x / 2, y / 2),
                    "pixel {x},{y} should be a copy of its source"
                );
            }
        }
    }

    #[test]
    fn every_filter_keeps_a_flat_colour_flat() {
        let source = Frame::filled(32, 32, [96, 128, 160, 255]);

        for filter in Filter::ALL {
            let mut target = Frame::new(96, 96);
            let mut upscaler = Upscaler::new(filter, 0.6, (32, 32), (96, 96)).unwrap();
            upscaler.run(&source, &mut target).unwrap();

            for (index, value) in target.data.iter().enumerate() {
                let expected = [96u8, 128, 160, 255][index % 4];
                assert!(
                    (*value as i32 - expected as i32).abs() <= 1,
                    "{:?} shifted a flat colour at byte {index}",
                    filter
                );
            }
        }
    }

    #[test]
    fn bilinear_reproduces_a_linear_ramp() {
        let mut source = Frame::new(2, 1);
        source.set_pixel(0, 0, [0, 0, 0, 255]);
        source.set_pixel(1, 0, [200, 200, 200, 255]);

        let mut target = Frame::new(4, 1);
        let mut upscaler = Upscaler::new(Filter::Bilinear, 0.0, (2, 1), (4, 1)).unwrap();
        upscaler.run(&source, &mut target).unwrap();

        let values: Vec<u8> = (0..4).map(|x| target.pixel(x, 0)[0]).collect();
        assert_eq!(values, vec![0, 50, 150, 200]);
    }

    #[test]
    fn lanczos_renders_a_step_edge_sharper_than_bilinear() {
        let source = step_edge(16, 16);

        let mut bilinear = Frame::new(96, 96);
        Upscaler::new(Filter::Bilinear, 0.0, (16, 16), (96, 96))
            .unwrap()
            .run(&source, &mut bilinear)
            .unwrap();

        let mut lanczos = Frame::new(96, 96);
        Upscaler::new(Filter::Lanczos2, 0.0, (16, 16), (96, 96))
            .unwrap()
            .run(&source, &mut lanczos)
            .unwrap();

        assert!(
            min_max_gradient(&lanczos) > min_max_gradient(&bilinear),
            "Lanczos-2 should keep the edge steeper than bilinear"
        );
    }

    #[test]
    fn sharpening_increases_edge_contrast_without_overshoot() {
        let source = step_edge(32, 8);
        let mut soft = Frame::new(128, 32);
        Upscaler::new(Filter::Bilinear, 0.0, (32, 8), (128, 32))
            .unwrap()
            .run(&source, &mut soft)
            .unwrap();

        let mut sharp = soft.clone();
        sharpen(&mut sharp, 0.8);

        assert!(
            min_max_gradient(&sharp) >= min_max_gradient(&soft),
            "sharpening must not soften the edge"
        );

        let flat = Frame::filled(64, 64, [120, 120, 120, 255]);
        let mut untouched = flat.clone();
        sharpen(&mut untouched, 1.0);
        assert_eq!(untouched.data, flat.data, "a flat area must stay flat");
    }

    #[test]
    fn downscaling_produces_the_requested_size() {
        let source = ramp(64, 64);
        let mut target = Frame::new(32, 32);
        let mut upscaler = Upscaler::new(Filter::CatmullRom, 0.0, (64, 64), (32, 32)).unwrap();
        upscaler.run(&source, &mut target).unwrap();

        assert_eq!(target.size(), (32, 32));
        assert_eq!(target.data.len(), 32 * 32 * 4);
    }

    #[test]
    fn runs_are_deterministic() {
        let source = ramp(48, 27);

        let mut first = Frame::new(160, 90);
        let mut second = Frame::new(160, 90);

        Upscaler::new(Filter::Lanczos2, 0.35, (48, 27), (160, 90))
            .unwrap()
            .run(&source, &mut first)
            .unwrap();
        Upscaler::new(Filter::Lanczos2, 0.35, (48, 27), (160, 90))
            .unwrap()
            .run(&source, &mut second)
            .unwrap();

        assert_eq!(first.data, second.data);
    }

    #[test]
    fn size_mismatches_are_rejected() {
        let source = Frame::new(16, 16);
        let mut target = Frame::new(64, 64);

        let mut upscaler = Upscaler::new(Filter::Bilinear, 0.0, (16, 16), (64, 64)).unwrap();
        assert!(upscaler.run(&Frame::new(8, 8), &mut target).is_err());
        assert!(upscaler.run(&source, &mut Frame::new(32, 32)).is_err());
    }

    #[test]
    fn empty_frames_are_rejected() {
        assert!(Upscaler::new(Filter::Bilinear, 0.0, (0, 16), (64, 64)).is_err());
        assert!(Upscaler::new(Filter::Bilinear, 0.0, (16, 16), (0, 64)).is_err());
    }

    #[test]
    fn weights_of_every_destination_sample_sum_to_one() {
        for filter in Filter::ALL {
            for (src, dst) in [(2u32, 5u32), (5, 2), (1080, 720)] {
                for taps in build_taps(src, dst, filter) {
                    let total: f32 = taps.iter().map(|t| t.weight).sum();
                    assert!(
                        (total - 1.0).abs() < 1e-4,
                        "{:?} {src}->{dst} produced weights summing to {total}",
                        filter
                    );
                }
            }
        }
    }
}
