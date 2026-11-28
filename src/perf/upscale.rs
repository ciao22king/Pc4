//! Spatial upscaling and sharpening for presented frames.
//!
//! A PS4 title renders at 1920x1080, but the emulator can render internally at
//! a lower resolution and scale the result up before presenting. The filters
//! here are ordinary separable resampling kernels (bilinear, Catmull-Rom
//! bicubic, Lanczos-2) followed by an optional contrast-limited sharpening
//! pass.
//!
//! The work is split between two languages on purpose:
//!
//! - Rust decides *what* to do: it picks the kernel, builds the tap table
//!   (which sample contributes how much to every destination pixel) and splits
//!   the frame across threads with rayon.
//! - C++ runs the AVX2 hot loops (`cpp/perf/upscale_kernels.cpp`): the vertical
//!   pass and the sharpening row kernel.
//!
//! The Rust versions of those two kernels stay in this file. They are the
//! reference the C++ code is checked against, they run on machines without
//! AVX2, and the tests force them to prove they agree.

use anyhow::{bail, Result};
use rayon::prelude::*;
use std::f32::consts::PI;

use super::native;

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
        let (pixels, _) = frame.data.as_chunks_mut::<4>();
        for pixel in pixels {
            *pixel = rgba;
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

/// Tap table flattened into arrays so both languages can walk it.
///
/// Rows with fewer taps than `max_taps` are padded with zero weight: the sum is
/// unchanged and the C++ indexing stays branch-free.
struct TapTable {
    indices: Vec<u32>,
    weights: Vec<f32>,
    counts: Vec<u32>,
    max_taps: usize,
}

impl TapTable {
    fn build(source_len: u32, target_len: u32, filter: Filter) -> Self {
        let rows = build_taps(source_len, target_len, filter);
        let max_taps = rows.iter().map(Vec::len).max().unwrap_or(1).max(1);

        let mut indices = Vec::with_capacity(rows.len() * max_taps);
        let mut weights = Vec::with_capacity(rows.len() * max_taps);
        let mut counts = Vec::with_capacity(rows.len());

        for row in &rows {
            counts.push(row.len() as u32);
            for slot in 0..max_taps {
                match row.get(slot) {
                    Some(tap) => {
                        indices.push(tap.index);
                        weights.push(tap.weight);
                    }
                    None => {
                        indices.push(0);
                        weights.push(0.0);
                    }
                }
            }
        }

        Self {
            indices,
            weights,
            counts,
            max_taps,
        }
    }

    fn row(&self, index: usize) -> impl Iterator<Item = (usize, f32)> + '_ {
        let start = index * self.max_taps;
        let count = self.counts[index] as usize;
        (0..count).map(move |slot| {
            (
                self.indices[start + slot] as usize,
                self.weights[start + slot],
            )
        })
    }

    fn len(&self) -> usize {
        self.counts.len()
    }
}

/// Which implementation runs the hot loops.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Backend {
    /// Pure Rust, always available.
    Rust,
    /// AVX2 kernels from the C++ half of the tree.
    Native,
}

impl Backend {
    /// Native kernels when the CPU has AVX2, unless `PC4_UPSCALE` overrides it.
    pub fn detect() -> Self {
        match std::env::var("PC4_UPSCALE").as_deref() {
            Ok("rust") | Ok("ref") => Backend::Rust,
            Ok("native") | Ok("cpp") => {
                if native::available() {
                    Backend::Native
                } else {
                    Backend::Rust
                }
            }
            _ if native::available() => Backend::Native,
            _ => Backend::Rust,
        }
    }

    /// Same choice as [`Self::detect`], resolved once.
    ///
    /// The UI asks every frame and parsing the environment each time would show
    /// up in a frame profile.
    pub fn current() -> Self {
        static CURRENT: std::sync::OnceLock<Backend> = std::sync::OnceLock::new();
        *CURRENT.get_or_init(Backend::detect)
    }

    pub fn label(&self) -> &'static str {
        match self {
            Backend::Rust => "Rust reference",
            Backend::Native => native::backend_label(),
        }
    }
}

/// A resampler configured for one source and destination size.
///
/// Weights are precomputed so that per-frame work is a pair of dot products.
pub struct Upscaler {
    filter: Filter,
    sharpness: f32,
    source: (u32, u32),
    target: (u32, u32),
    x_table: TapTable,
    y_table: TapTable,
    backend: Backend,
    scratch: Vec<f32>,
}

impl Upscaler {
    pub fn new(
        filter: Filter,
        sharpness: f32,
        source: (u32, u32),
        target: (u32, u32),
    ) -> Result<Self> {
        Self::with_backend(filter, sharpness, source, target, Backend::detect())
    }

    pub fn with_backend(
        filter: Filter,
        sharpness: f32,
        source: (u32, u32),
        target: (u32, u32),
        backend: Backend,
    ) -> Result<Self> {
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
            x_table: TapTable::build(source.0, target.0, filter),
            y_table: TapTable::build(source.1, target.1, filter),
            backend,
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

    pub fn backend(&self) -> Backend {
        self.backend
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

        // Horizontal pass: source -> f32 scratch, kept in floating point so the
        // frame is only quantised once, after the vertical pass.
        self.scratch.clear();
        self.scratch.resize(dst_w * src_h * 4, 0.0);

        {
            let x_table = &self.x_table;
            let scratch = &mut self.scratch;
            let backend = self.backend;

            scratch
                .par_chunks_mut(dst_w * 4)
                .enumerate()
                .for_each(|(y, out)| {
                    let row = &source.data[y * src_w * 4..(y + 1) * src_w * 4];

                    if backend == Backend::Native {
                        // SAFETY: `row` is `src_w * 4` bytes of the source, `out`
                        // is `dst_w * 4` floats and the table describes `dst_w`
                        // columns. Each worker owns a different scratch row.
                        unsafe {
                            native::resample_h(
                                row.as_ptr(),
                                src_w as u32,
                                dst_w as u32,
                                &x_table.indices,
                                &x_table.weights,
                                x_table.max_taps as u32,
                                &x_table.counts,
                                out.as_mut_ptr(),
                            );
                        }
                        return;
                    }

                    let (pixels, _) = out.as_chunks_mut::<4>();
                    for (x, pixel) in pixels.iter_mut().enumerate() {
                        let mut sum = [0.0f32; 4];
                        for (index, weight) in x_table.row(x) {
                            let offset = index * 4;
                            for channel in 0..4 {
                                sum[channel] += row[offset + channel] as f32 * weight;
                            }
                        }
                        pixel.copy_from_slice(&sum);
                    }
                });
        }

        self.resample_vertical(target);

        if self.sharpness > 0.0 {
            self.sharpen_frame(target);
        }

        Ok(())
    }

    fn resample_vertical(&self, target: &mut Frame) {
        let dst_w = target.width as usize;
        let dst_h = target.height as usize;
        let stride = dst_w * 4;
        debug_assert_eq!(self.y_table.len(), dst_h);

        match self.backend {
            Backend::Native => {
                // One band per worker, so each thread hands the C++ kernel a
                // disjoint slice and nothing has to be locked.
                let workers = rayon::current_num_threads().max(1);
                let rows_per_band = dst_h.div_ceil(workers).max(1);
                let scratch = &self.scratch;
                let table = &self.y_table;

                target
                    .data
                    .par_chunks_mut(stride * rows_per_band)
                    .enumerate()
                    .for_each(|(band, chunk)| {
                        let row_begin = band * rows_per_band;
                        let row_end = row_begin + chunk.len() / stride;
                        // SAFETY: the band is a disjoint mutable slice of the
                        // target, the scratch outlives the call and the table
                        // describes `dst_h` rows.
                        unsafe {
                            native::resample_v(
                                scratch,
                                dst_w as u32,
                                &table.indices,
                                &table.weights,
                                &table.counts,
                                table.max_taps as u32,
                                row_begin as u32,
                                row_end as u32,
                                chunk,
                            );
                        }
                    });
            }
            Backend::Rust => {
                let scratch = &self.scratch;
                let table = &self.y_table;
                target
                    .data
                    .par_chunks_mut(stride)
                    .enumerate()
                    .for_each(|(y, out)| {
                        let (pixels, _) = out.as_chunks_mut::<4>();
                        for (x, pixel) in pixels.iter_mut().enumerate() {
                            let mut acc = [0.0f32; 4];
                            for (index, weight) in table.row(y) {
                                let offset = (index * dst_w + x) * 4;
                                for channel in 0..4 {
                                    acc[channel] += scratch[offset + channel] * weight;
                                }
                            }
                            for channel in 0..4 {
                                acc[channel] = acc[channel].clamp(0.0, 255.0);
                                pixel[channel] = round_u8(acc[channel]);
                            }
                        }
                    });
            }
        }
    }

    fn sharpen_frame(&self, frame: &mut Frame) {
        match self.backend {
            Backend::Rust => sharpen(frame, self.sharpness),
            Backend::Native => sharpen_native(frame, self.sharpness),
        }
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

/// Clamped unsharp mask, Rust reference implementation.
///
/// Every row reads only the untouched source rows, so rows never feed back into
/// each other and the pass parallelises over scanlines.
pub fn sharpen(frame: &mut Frame, amount: f32) {
    let amount = amount.clamp(0.0, 1.0);
    let width = frame.width as usize;
    let height = frame.height as usize;
    if amount <= 0.0 || width < 3 || height < 3 {
        return;
    }

    let stride = width * 4;
    let source = frame.data.clone();

    frame
        .data
        .par_chunks_mut(stride)
        .enumerate()
        .for_each(|(y, out)| {
            let prev = &source[y.saturating_sub(1) * stride..][..stride];
            let cur = &source[y * stride..][..stride];
            let next = if y + 1 < height {
                &source[(y + 1) * stride..][..stride]
            } else {
                cur
            };
            sharpen_row_reference(prev, cur, next, out, width, amount);
        });
}

fn sharpen_row_reference(
    prev: &[u8],
    cur: &[u8],
    next: &[u8],
    out: &mut [u8],
    width: usize,
    amount: f32,
) {
    for x in 0..width {
        let left = x.saturating_sub(1);
        let right = if x + 1 < width { x + 1 } else { x };
        let centre = x * 4;

        for channel in 0..4 {
            let value = cur[centre + channel] as f32;
            let l = cur[left * 4 + channel] as f32;
            let r = cur[right * 4 + channel] as f32;
            let u = prev[centre + channel] as f32;
            let d = next[centre + channel] as f32;

            let average = (l + r + u + d) * 0.25;
            let low = value.min(l).min(r).min(u).min(d);
            let high = value.max(l).max(r).max(u).max(d);
            let sharpened = (value + amount * (value - average)).clamp(low, high);

            out[centre + channel] = round_u8(sharpened);
        }
    }
}

/// Same pass, one C++ AVX2 call per scanline.
pub fn sharpen_native(frame: &mut Frame, amount: f32) {
    let width = frame.width as usize;
    let height = frame.height as usize;
    if width < 3 || height < 3 {
        return;
    }

    let stride = width * 4;
    let source = frame.data.clone();

    frame
        .data
        .par_chunks_mut(stride)
        .enumerate()
        .for_each(|(y, out)| {
            let prev_row = y.saturating_sub(1);
            let next_row = if y + 1 < height { y + 1 } else { y };
            let base = source.as_ptr();
            // SAFETY: every row is `stride` bytes, the indices are clamped into
            // the frame, and `out` is this row's own disjoint slice.
            unsafe {
                native::sharpen_row(
                    base.add(prev_row * stride),
                    base.add(y * stride),
                    base.add(next_row * stride),
                    out.as_mut_ptr(),
                    width as u32,
                    amount,
                );
            }
        });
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
    /// Random but reproducible frame, so the cross-language tests cover more
    /// than gradients.
    fn noise(width: u32, height: u32, seed: u64) -> Frame {
        let mut state = seed | 1;
        let mut frame = Frame::new(width, height);
        for byte in frame.data.iter_mut() {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            *byte = (state & 0xFF) as u8;
        }
        frame
    }

    fn reference(filter: Filter, sharpness: f32, source: (u32, u32), target: (u32, u32)) -> Upscaler {
        Upscaler::with_backend(filter, sharpness, source, target, Backend::Rust).unwrap()
    }

    fn native(filter: Filter, sharpness: f32, source: (u32, u32), target: (u32, u32)) -> Upscaler {
        Upscaler::with_backend(filter, sharpness, source, target, Backend::Native).unwrap()
    }

    #[test]
    fn native_and_reference_agree_on_every_filter() {
        if !native::available() {
            eprintln!("skipping: no AVX2 on this CPU, the C++ kernels use the scalar path");
            return;
        }

        let source = noise(37, 23, 0x9E37_79B9_7F4A_7C15);
        for filter in Filter::ALL {
            for sharpness in [0.0, 0.45, 1.0] {
                let mut reference_frame = Frame::new(96, 61);
                reference(filter, sharpness, (37, 23), (96, 61))
                    .run(&source, &mut reference_frame)
                    .unwrap();

                let mut native_frame = Frame::new(96, 61);
                native(filter, sharpness, (37, 23), (96, 61))
                    .run(&source, &mut native_frame)
                    .unwrap();

                assert_eq!(
                    reference_frame.data, native_frame.data,
                    "C++ and Rust disagree for {:?} at sharpness {sharpness}",
                    filter
                );
            }
        }
    }

    #[test]
    fn native_sharpen_matches_the_reference_byte_for_byte() {
        let mut reference_frame = noise(64, 48, 0xDEAD_BEEF_CAFE_1234);
        reference_frame.data[0..4].copy_from_slice(&[10, 200, 30, 255]);

        let mut native_frame = reference_frame.clone();
        sharpen(&mut reference_frame, 0.7);
        sharpen_native(&mut native_frame, 0.7);

        assert_eq!(reference_frame.data, native_frame.data);
    }

    #[test]
    fn native_handles_frames_smaller_than_one_vector() {
        if !native::available() {
            return;
        }

        // 5 pixels wide is below the 8-pixel AVX2 block, so this exercises the
        // scalar tail on both passes.
        let source = noise(5, 4, 0x5EED);
        let mut reference_frame = Frame::new(7, 6);
        let mut native_frame = Frame::new(7, 6);
        reference(Filter::Lanczos2, 0.5, (5, 4), (7, 6))
            .run(&source, &mut reference_frame)
            .unwrap();
        native(Filter::Lanczos2, 0.5, (5, 4), (7, 6))
            .run(&source, &mut native_frame)
            .unwrap();

        assert_eq!(reference_frame.data, native_frame.data);
    }

    #[test]
    fn backend_override_switches_implementation() {
        std::env::set_var("PC4_UPSCALE", "rust");
        assert_eq!(Backend::detect(), Backend::Rust);
        std::env::remove_var("PC4_UPSCALE");
    }

}
