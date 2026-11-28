//! Turns a hardware profile and a display size into a rendering plan.
//!
//! The plan decides three things: how many pixels the emulator renders, which
//! filter scales them up to the display, and whether the scale may move while a
//! game is running.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use super::hardware::{GpuVendor, HardwareProfile, Tier};
use super::upscale::Filter;

/// What the user asked for. Stored with the rest of the settings.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PerformanceSettings {
    /// Fraction of the display resolution the emulator renders at.
    pub render_scale: f32,
    /// Filter used to scale the frame up to the display.
    pub filter: Filter,
    /// Strength of the sharpening pass, 0.0 to 1.0.
    pub sharpness: f32,
    /// Frame rate the emulator aims for. Zero means unlimited.
    pub target_fps: u32,
    /// Let the render scale follow the frame budget.
    pub dynamic_resolution: bool,
    /// Prefer stability over image quality.
    pub compatibility_mode: bool,
}

impl Default for PerformanceSettings {
    fn default() -> Self {
        Self {
            render_scale: 1.0,
            filter: Filter::CatmullRom,
            sharpness: 0.3,
            target_fps: 60,
            dynamic_resolution: true,
            compatibility_mode: false,
        }
    }
}

impl PerformanceSettings {
    pub fn clamped(mut self) -> Self {
        self.render_scale = self.render_scale.clamp(0.5, 1.0);
        self.sharpness = self.sharpness.clamp(0.0, 1.0);
        if self.target_fps > 240 {
            self.target_fps = 240;
        }
        self
    }
}

/// State of DLSS on this machine.
///
/// DLSS is proprietary NVIDIA code. It needs the NGX runtime *and* per-frame
/// depth, motion vectors and an optical-flow buffer from the title, none of
/// which this emulator produces yet. The status is reported so the interface
/// can say why the option is unavailable instead of failing silently.
#[derive(Debug, Clone, PartialEq)]
pub struct DlssStatus {
    pub vendor_is_nvidia: bool,
    pub runtime: Option<PathBuf>,
    pub usable: bool,
    pub note: String,
}

impl DlssStatus {
    pub fn short(&self) -> &'static str {
        if self.usable {
            "available"
        } else if self.runtime.is_some() {
            "runtime found, not usable yet"
        } else if self.vendor_is_nvidia {
            "runtime missing"
        } else {
            "needs an NVIDIA GPU"
        }
    }
}

/// Probes this machine for DLSS.
pub fn dlss_status(vendor: GpuVendor) -> DlssStatus {
    probe_dlss(vendor, &dlss_candidate_paths())
}

fn dlss_candidate_paths() -> Vec<PathBuf> {
    let mut candidates = Vec::new();

    #[cfg(target_os = "windows")]
    {
        if let Ok(root) = std::env::var("SystemRoot") {
            candidates.push(PathBuf::from(root).join("System32").join("nvngx_dlss.dll"));
        }
        candidates.push(PathBuf::from(r"C:\Windows\System32\nvngx_dlss.dll"));
    }

    #[cfg(not(target_os = "windows"))]
    {
        for dir in [
            "/usr/lib/x86_64-linux-gnu",
            "/usr/lib/aarch64-linux-gnu",
            "/usr/lib64",
            "/usr/lib",
        ] {
            candidates.push(PathBuf::from(dir).join("libnvidia-ngx.so.1"));
            candidates.push(PathBuf::from(dir).join("libnvidia-ngx.so"));
        }
    }

    candidates
}

/// Checks the candidate list. Split out from [`dlss_status`] so tests can pass
/// their own paths.
pub fn probe_dlss(vendor: GpuVendor, candidates: &[PathBuf]) -> DlssStatus {
    let vendor_is_nvidia = vendor == GpuVendor::Nvidia;
    let runtime = candidates.iter().find(|path| path.exists()).cloned();

    let usable = false;

    let note = if !vendor_is_nvidia {
        format!(
            "DLSS needs an NVIDIA GPU; this machine reports {}.",
            vendor.label()
        )
    } else if runtime.is_none() {
        "NVIDIA GPU found, but the NGX runtime is missing. Update the driver."
            .to_string()
    } else {
        "NGX runtime found. DLSS also needs per-title depth and motion vectors, which Pc4 does not \
         provide yet, so the spatial upscaler is used instead."
            .to_string()
    };

    DlssStatus {
        vendor_is_nvidia,
        runtime,
        usable,
        note,
    }
}

/// The resolved plan for the current session.
#[derive(Debug, Clone)]
pub struct PerformancePlan {
    pub output: (u32, u32),
    pub render: (u32, u32),
    pub settings: PerformanceSettings,
    pub tier: Tier,
    pub dlss: DlssStatus,
    pub notes: Vec<String>,
}

impl PerformancePlan {
    pub fn resolve(profile: &HardwareProfile, output: (u32, u32), settings: &PerformanceSettings) -> Self {
        let mut settings = settings.clone().clamped();

        // Compatibility mode trades image quality for a predictable frame time.
        if settings.compatibility_mode {
            settings.render_scale = settings.render_scale.min(0.75);
            if settings.sharpness > 0.0 {
                settings.filter = Filter::Bilinear;
            }
        }

        let render = scaled_size(output, settings.render_scale);
        let dlss = dlss_status(profile.gpu_vendor);

        let mut notes = Vec::new();

        if render == output {
            notes.push("Rendering at native resolution, no upscaling.".to_string());
        } else {
            notes.push(format!(
                "Rendering at {}x{} and scaling to {}x{} with {}.",
                render.0,
                render.1,
                output.0,
                output.1,
                settings.filter.label()
            ));
        }

        if settings.dynamic_resolution && settings.target_fps > 0 {
            notes.push(format!(
                "Dynamic resolution keeps the frame budget at {:.1} ms.",
                frame_budget_ms(settings.target_fps)
            ));
        }

        if settings.compatibility_mode {
            notes.push("Compatibility mode caps the render scale at 75%.".to_string());
        }

        if cfg!(target_os = "linux") && !profile.avx2 && profile.cpu_physical > 0 {
            notes.push("This CPU has no AVX2: expect a lower frame rate.".to_string());
        }

        notes.push(dlss.note.clone());

        Self {
            output,
            render,
            settings,
            tier: profile.tier(),
            dlss,
            notes,
        }
    }

    /// Defaults that suit the detected hardware.
    pub fn recommend(profile: &HardwareProfile, target_fps: u32) -> PerformanceSettings {
        let (render_scale, filter, sharpness, dynamic) = match profile.tier() {
            Tier::Entry => (0.67, Filter::Bilinear, 0.4, true),
            Tier::Mainstream => (0.78, Filter::CatmullRom, 0.3, true),
            Tier::HighEnd => (1.0, Filter::Lanczos2, 0.25, false),
        };

        PerformanceSettings {
            render_scale,
            filter,
            sharpness,
            target_fps,
            dynamic_resolution: dynamic,
            compatibility_mode: !profile.avx2 && profile.cpu_physical > 0,
        }
    }

    pub fn frame_budget_ms(&self) -> f32 {
        frame_budget_ms(self.settings.target_fps)
    }

    pub fn is_scaling(&self) -> bool {
        self.render != self.output
    }

    pub fn vertical_ratio(&self) -> f32 {
        self.render.1 as f32 / self.output.1 as f32
    }

    /// One line for the log and the status bar.
    pub fn describe(&self) -> String {
        if self.is_scaling() {
            format!(
                "{}x{} -> {}x{} ({:.0}%), {}",
                self.render.0,
                self.render.1,
                self.output.0,
                self.output.1,
                self.vertical_ratio() * 100.0,
                self.settings.filter.label()
            )
        } else {
            format!("{}x{} native", self.output.0, self.output.1)
        }
    }
}

/// Frame budget in milliseconds, or zero when the target is unlimited.
pub fn frame_budget_ms(target_fps: u32) -> f32 {
    if target_fps == 0 {
        0.0
    } else {
        1000.0 / target_fps as f32
    }
}

/// Renders size for a scale, rounded to even numbers and never below 320x180.
pub fn scaled_size(output: (u32, u32), scale: f32) -> (u32, u32) {
    let scale = scale.clamp(0.25, 1.0);
    let width = ((output.0 as f32 * scale).round() as u32).max(320) & !1;
    let height = ((output.1 as f32 * scale).round() as u32).max(180) & !1;
    (width.min(output.0), height.min(output.1))
}

/// Moves the render scale to stay inside the frame budget.
///
/// The controller is deliberately slow: it needs several late frames before it
/// drops the resolution and many comfortable frames before it raises it again,
/// with a cooldown in between, so the image does not pump.
#[derive(Debug, Clone)]
pub struct DynamicResolution {
    scale: f32,
    min: f32,
    max: f32,
    late_frames: u8,
    early_frames: u16,
    cooldown: u8,
}

impl DynamicResolution {
    pub const STEP: f32 = 0.05;
    const LATE_FRAMES: u8 = 3;
    const EARLY_FRAMES: u16 = 90;
    const COOLDOWN_FRAMES: u8 = 30;

    pub fn new(scale: f32, min: f32, max: f32) -> Self {
        let min = min.clamp(0.5, 1.0);
        let max = max.clamp(min, 1.0);
        Self {
            scale: scale.clamp(min, max),
            min,
            max,
            late_frames: 0,
            early_frames: 0,
            cooldown: 0,
        }
    }

    pub fn scale(&self) -> f32 {
        self.scale
    }

    /// Feeds one presented frame. Returns the new scale when it changed.
    pub fn observe(&mut self, frame_ms: f32, budget_ms: f32) -> Option<f32> {
        if budget_ms <= 0.0 || !frame_ms.is_finite() {
            return None;
        }

        if self.cooldown > 0 {
            self.cooldown -= 1;
            return None;
        }

        if frame_ms > budget_ms * 1.05 {
            self.late_frames = self.late_frames.saturating_add(1);
            self.early_frames = 0;

            if self.late_frames >= Self::LATE_FRAMES {
                self.late_frames = 0;
                return self.step(-Self::STEP);
            }
        } else if frame_ms < budget_ms * 0.85 {
            self.early_frames = self.early_frames.saturating_add(1);
            self.late_frames = 0;

            if self.early_frames >= Self::EARLY_FRAMES {
                self.early_frames = 0;
                return self.step(Self::STEP);
            }
        } else {
            self.late_frames = 0;
            self.early_frames = 0;
        }

        None
    }

    fn step(&mut self, delta: f32) -> Option<f32> {
        let next = (self.scale + delta).clamp(self.min, self.max);
        // Round to the step grid so repeated adjustments stay clean.
        let next = (next * 100.0).round() / 100.0;

        if (next - self.scale).abs() < f32::EPSILON {
            self.cooldown = 0;
            return None;
        }

        self.scale = next;
        self.cooldown = Self::COOLDOWN_FRAMES;
        Some(self.scale)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn profile(cores: usize, ram_mb: u64, vendor: GpuVendor) -> HardwareProfile {
        HardwareProfile {
            cpu_physical: cores,
            cpu_logical: cores * 2,
            ram_mb,
            gpu_vendor: vendor,
            gpu_name: None,
            vram_mb: None,
            avx2: true,
        }
    }

    #[test]
    fn scaled_size_is_even_and_bounded() {
        assert_eq!(scaled_size((1920, 1080), 1.0), (1920, 1080));
        assert_eq!(scaled_size((1920, 1080), 0.5), (960, 540));
        assert_eq!(scaled_size((1920, 1080), 0.777), (1492, 838));
        // Below 25% the scale itself is clamped, not the pixel count.
        assert_eq!(scaled_size((1920, 1080), 0.1), (480, 270));
        assert_eq!(scaled_size((320, 180), 1.0), (320, 180));

        let (w, h) = scaled_size((1280, 720), 0.67);
        assert_eq!((w % 2, h % 2), (0, 0));
        assert!(w <= 1280 && h <= 720);
    }

    #[test]
    fn native_plan_reports_no_scaling() {
        let settings = PerformanceSettings {
            render_scale: 1.0,
            ..Default::default()
        };
        let plan = PerformancePlan::resolve(&profile(8, 16_384, GpuVendor::Amd), (1920, 1080), &settings);

        assert!(!plan.is_scaling());
        assert_eq!(plan.describe(), "1920x1080 native");
        assert!((plan.vertical_ratio() - 1.0).abs() < f32::EPSILON);
    }

    #[test]
    fn half_scale_plan_reports_the_upscale() {
        let settings = PerformanceSettings {
            render_scale: 0.5,
            filter: Filter::Lanczos2,
            ..Default::default()
        };
        let plan = PerformancePlan::resolve(&profile(8, 16_384, GpuVendor::Amd), (1920, 1080), &settings);

        assert_eq!(plan.render, (960, 540));
        assert!(plan.is_scaling());
        assert!(plan.describe().contains("960x540"));
        assert!(plan.describe().contains("Lanczos-2"));
    }

    #[test]
    fn compatibility_mode_caps_the_scale_and_uses_the_cheapest_filter() {
        let settings = PerformanceSettings {
            render_scale: 1.0,
            filter: Filter::Lanczos2,
            sharpness: 0.3,
            compatibility_mode: true,
            ..Default::default()
        };
        let plan = PerformancePlan::resolve(&profile(4, 8_192, GpuVendor::Intel), (1920, 1080), &settings);

        assert!(plan.settings.render_scale <= 0.75);
        assert_eq!(plan.settings.filter, Filter::Bilinear);
        assert!(plan.notes.iter().any(|note| note.contains("Compatibility mode")));
    }

    #[test]
    fn recommendations_follow_the_hardware_tier() {
        let entry = PerformancePlan::recommend(&profile(4, 8_192, GpuVendor::Intel), 30);
        assert_eq!(entry.target_fps, 30);
        assert!(entry.render_scale < 0.75);
        assert!(entry.dynamic_resolution);

        let mainstream = PerformancePlan::recommend(&profile(8, 16_384, GpuVendor::Amd), 60);
        assert_eq!(mainstream.target_fps, 60);
        assert!(mainstream.render_scale > entry.render_scale);

        let high_end = PerformancePlan::recommend(&profile(16, 32_768, GpuVendor::Nvidia), 60);
        assert_eq!(high_end.render_scale, 1.0);
        assert!(!high_end.dynamic_resolution);
    }

    #[test]
    fn settings_are_clamped_to_their_documented_ranges() {
        let settings = PerformanceSettings {
            render_scale: 0.1,
            sharpness: 4.0,
            target_fps: 1_000,
            ..Default::default()
        }
        .clamped();

        assert_eq!(settings.render_scale, 0.5);
        assert_eq!(settings.sharpness, 1.0);
        assert_eq!(settings.target_fps, 240);
    }

    #[test]
    fn frame_budget_matches_the_target_rate() {
        assert!((frame_budget_ms(60) - 16.666).abs() < 0.01);
        assert!((frame_budget_ms(30) - 33.333).abs() < 0.01);
        assert_eq!(frame_budget_ms(0), 0.0);
    }

    #[test]
    fn dlss_is_reported_unavailable_without_an_nvidia_gpu() {
        let status = probe_dlss(GpuVendor::Amd, &[]);
        assert!(!status.usable);
        assert!(!status.vendor_is_nvidia);
        assert!(status.note.contains("NVIDIA"));
        assert_eq!(status.short(), "needs an NVIDIA GPU");
    }

    #[test]
    fn dlss_reports_a_missing_runtime_on_nvidia() {
        let status = probe_dlss(GpuVendor::Nvidia, &[PathBuf::from("/nonexistent/nvngx_dlss.dll")]);
        assert!(!status.usable);
        assert!(status.runtime.is_none());
        assert_eq!(status.short(), "runtime missing");
    }

    #[test]
    fn dlss_detects_a_runtime_file_but_stays_unusable() {
        let dir = std::env::temp_dir().join("pc4-dlss-probe-test");
        std::fs::create_dir_all(&dir).unwrap();
        let fake = dir.join("nvngx_dlss.dll");
        std::fs::write(&fake, b"stub").unwrap();

        let status = probe_dlss(GpuVendor::Nvidia, std::slice::from_ref(&fake));
        assert_eq!(status.runtime, Some(fake.clone()));
        assert!(!status.usable, "Pc4 cannot feed DLSS, so it must never claim to");
        assert!(status.note.contains("motion vectors"));
        assert_eq!(status.short(), "runtime found, not usable yet");

        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn dynamic_resolution_drops_after_three_late_frames() {
        let mut controller = DynamicResolution::new(1.0, 0.5, 1.0);

        assert_eq!(controller.observe(20.0, 16.6), None);
        assert_eq!(controller.observe(20.0, 16.6), None);
        let changed = controller.observe(20.0, 16.6);

        assert!(changed.is_some());
        assert!((controller.scale() - 0.95).abs() < 1e-3);
    }

    #[test]
    fn dynamic_resolution_respects_the_cooldown() {
        let mut controller = DynamicResolution::new(1.0, 0.5, 1.0);
        for _ in 0..3 {
            controller.observe(40.0, 16.6);
        }
        assert!((controller.scale() - 0.95).abs() < 1e-3);

        // Immediately late again, but the cooldown swallows the change.
        for _ in 0..6 {
            assert_eq!(controller.observe(40.0, 16.6), None);
        }
    }

    #[test]
    fn dynamic_resolution_raises_only_after_a_long_comfortable_run() {
        let mut controller = DynamicResolution::new(0.8, 0.5, 1.0);

        for _ in 0..80 {
            assert_eq!(controller.observe(8.0, 16.6), None);
        }
        for _ in 0..10 {
            controller.observe(8.0, 16.6);
        }
        assert!((controller.scale() - 0.85).abs() < 1e-3);
    }

    #[test]
    fn dynamic_resolution_stops_at_the_bounds() {
        let mut controller = DynamicResolution::new(0.5, 0.5, 1.0);
        for _ in 0..50 {
            controller.observe(60.0, 16.6);
        }
        assert!((controller.scale() - 0.5).abs() < 1e-3);

        let mut controller = DynamicResolution::new(1.0, 0.5, 1.0);
        for _ in 0..1_000 {
            controller.observe(1.0, 16.6);
        }
        assert!((controller.scale() - 1.0).abs() < 1e-3);
    }

    #[test]
    fn dynamic_resolution_ignores_an_unlimited_target() {
        let mut controller = DynamicResolution::new(0.8, 0.5, 1.0);
        assert_eq!(controller.observe(100.0, 0.0), None);
        assert_eq!(controller.scale(), 0.8);
    }
}
