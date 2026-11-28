//! Performance layer: hardware detection, quality planning and frame scaling.
//!
//! The emulator cannot make a title run faster than the CPU and GPU subsystems
//! allow, but it can decide how many pixels to render and how to present them.
//! This module owns that decision:
//!
//! - [`hardware`] reads what the host exposes;
//! - [`plan`] turns a profile plus user settings into a [`PerformancePlan`];
//! - [`upscale`] does the actual resampling and sharpening.
//!
//! Proprietary upscalers are not implemented: DLSS needs NVIDIA's NGX SDK and
//! per-title motion vectors, and FSR 2/3 need motion vectors as well. The plan
//! reports their availability honestly and uses the spatial filters here.

pub mod hardware;
pub mod native;
pub mod plan;
pub mod upscale;

pub use hardware::{GpuVendor, HardwareProfile, Tier};
pub use plan::{
    frame_budget_ms, scaled_size, DlssStatus, DynamicResolution, PerformancePlan,
    PerformanceSettings,
};
pub use upscale::{Backend, Filter, Frame, Upscaler};

/// Display size assumed when nothing more specific is known.
pub const DEFAULT_OUTPUT: (u32, u32) = (1920, 1080);

/// Glue between detection, user settings and the renderer.
pub struct PerformanceManager {
    profile: HardwareProfile,
    output: (u32, u32),
    plan: PerformancePlan,
    dynamic: Option<DynamicResolution>,
}

impl PerformanceManager {
    pub fn new(output: (u32, u32), settings: PerformanceSettings) -> Self {
        Self::from_profile(HardwareProfile::detect(), output, settings)
    }

    pub fn from_profile(
        profile: HardwareProfile,
        output: (u32, u32),
        settings: PerformanceSettings,
    ) -> Self {
        let plan = PerformancePlan::resolve(&profile, output, &settings);
        let mut manager = Self {
            profile,
            output,
            plan,
            dynamic: None,
        };
        manager.rebuild_controller();
        manager
    }

    pub fn profile(&self) -> &HardwareProfile {
        &self.profile
    }

    pub fn plan(&self) -> &PerformancePlan {
        &self.plan
    }

    pub fn settings(&self) -> &PerformanceSettings {
        &self.plan.settings
    }

    pub fn output(&self) -> (u32, u32) {
        self.output
    }

    /// Size the renderer should draw into for the current plan.
    pub fn render_size(&self) -> (u32, u32) {
        self.plan.render
    }

    pub fn frame_budget_ms(&self) -> f32 {
        self.plan.frame_budget_ms()
    }

    pub fn set_settings(&mut self, settings: PerformanceSettings) {
        self.plan = PerformancePlan::resolve(&self.profile, self.output, &settings);
        self.rebuild_controller();
    }

    pub fn set_output_size(&mut self, output: (u32, u32)) {
        self.output = output;
        let settings = self.plan.settings.clone();
        self.plan = PerformancePlan::resolve(&self.profile, output, &settings);
        self.rebuild_controller();
    }

    /// Fills in the defaults that suit this machine.
    pub fn apply_recommendation(&mut self, target_fps: u32) {
        let recommended = PerformancePlan::recommend(&self.profile, target_fps);
        self.set_settings(recommended);
    }

    /// Feeds one presented frame to the dynamic resolution controller.
    ///
    /// Returns the new settings when the render scale moved, so the caller can
    /// rebuild its pipeline.
    pub fn observe_frame(&mut self, frame_ms: f32) -> Option<PerformanceSettings> {
        let budget = self.frame_budget_ms();
        let controller = self.dynamic.as_mut()?;
        let scale = controller.observe(frame_ms, budget)?;
        if (scale - self.plan.settings.render_scale).abs() < 1e-3 {
            return None;
        }

        let mut settings = self.plan.settings.clone();
        settings.render_scale = scale;
        // Keep the controller: rebuilding it would reset the cooldown and let
        // the scale ratchet down every three frames.
        self.plan = PerformancePlan::resolve(&self.profile, self.output, &settings);
        Some(settings)
    }

    fn rebuild_controller(&mut self) {
        let settings = &self.plan.settings;
        self.dynamic = if settings.dynamic_resolution && settings.target_fps > 0 {
            Some(DynamicResolution::new(
                settings.render_scale,
                0.5,
                settings.render_scale.max(0.5),
            ))
        } else {
            None
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn profile(cores: usize, ram_mb: u64) -> HardwareProfile {
        HardwareProfile {
            cpu_physical: cores,
            cpu_logical: cores * 2,
            ram_mb,
            gpu_vendor: GpuVendor::Amd,
            gpu_name: None,
            vram_mb: None,
            avx2: true,
        }
    }

    #[test]
    fn render_size_follows_the_settings() {
        let settings = PerformanceSettings {
            render_scale: 0.5,
            dynamic_resolution: false,
            ..Default::default()
        };
        let manager = PerformanceManager::from_profile(profile(8, 16_384), (1920, 1080), settings);

        assert_eq!(manager.render_size(), (960, 540));
        assert_eq!(manager.output(), (1920, 1080));
    }

    #[test]
    fn changing_the_output_recomputes_the_plan() {
        let settings = PerformanceSettings {
            render_scale: 0.5,
            dynamic_resolution: false,
            ..Default::default()
        };
        let mut manager =
            PerformanceManager::from_profile(profile(8, 16_384), (1920, 1080), settings);

        manager.set_output_size((2560, 1440));
        assert_eq!(manager.render_size(), (1280, 720));
    }

    #[test]
    fn recommendation_updates_the_plan() {
        let mut manager = PerformanceManager::from_profile(
            profile(4, 8_192),
            (1920, 1080),
            PerformanceSettings::default(),
        );

        manager.apply_recommendation(30);
        assert_eq!(manager.settings().target_fps, 30);
        assert!(manager.render_size().0 < 1920);
    }

    #[test]
    fn dynamic_resolution_returns_new_settings_when_the_scale_moves() {
        let settings = PerformanceSettings {
            render_scale: 1.0,
            dynamic_resolution: true,
            target_fps: 60,
            ..Default::default()
        };
        let mut manager =
            PerformanceManager::from_profile(profile(8, 16_384), (1920, 1080), settings);

        assert!(manager.observe_frame(40.0).is_none());
        assert!(manager.observe_frame(40.0).is_none());

        let moved = manager.observe_frame(40.0).expect("scale should drop");
        assert!(moved.render_scale < 1.0);
        assert!(manager.render_size().0 < 1920);
    }

    #[test]
    fn a_static_plan_never_moves_the_scale() {
        let settings = PerformanceSettings {
            render_scale: 0.9,
            dynamic_resolution: false,
            ..Default::default()
        };
        let mut manager =
            PerformanceManager::from_profile(profile(8, 16_384), (1920, 1080), settings);

        for _ in 0..120 {
            assert!(manager.observe_frame(80.0).is_none());
        }
        assert_eq!(manager.render_size(), scaled_size((1920, 1080), 0.9));
    }
}
