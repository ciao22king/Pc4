//! Status bar: emulation state on the left, live counters on the right.

use egui::{Color32, Context, Rect, TopBottomPanel, Vec2};

use super::app::Pc4App;
use super::settings::GpuBackendSetting;
use super::theme::{FontSize, Metrics, Palette, Spacing};

pub struct StatusBar;

impl StatusBar {
    pub fn show(ctx: &Context, app: &Pc4App) {
        TopBottomPanel::bottom("status_bar")
            .exact_height(Metrics::STATUS_BAR)
            .frame(
                egui::Frame::none()
                    .fill(Palette::RAIL_BG)
                    .inner_margin(egui::Margin {
                        left: 16.0,
                        right: 16.0,
                        top: 0.0,
                        bottom: 0.0,
                    }),
            )
            .show(ctx, |ui| {
                ui.horizontal_centered(|ui| {
                    let (color, label) = match app.emu_state {
                        EmuState::Idle => (Palette::RAIL_MUTED, "Ready"),
                        EmuState::Running => (Color32::from_rgb(124, 196, 154), "Running"),
                        EmuState::Paused => (Color32::from_rgb(233, 180, 76), "Paused"),
                    };

                    let (dot_rect, _) = ui.allocate_exact_size(Vec2::splat(8.0), egui::Sense::hover());
                    ui.painter().circle_filled(dot_rect.center(), 3.0, color);
                    ui.label(egui::RichText::new(label).color(color).size(FontSize::SMALL));

                    ui.add_space(Spacing::SM);
                    ui.label(
                        egui::RichText::new(
                            app.running_game_title.as_deref().unwrap_or("No title loaded"),
                        )
                        .color(Palette::RAIL_MUTED)
                        .size(FontSize::SMALL),
                    );

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            egui::RichText::new(concat!("v", env!("CARGO_PKG_VERSION")))
                                .color(Palette::RAIL_MUTED)
                                .size(FontSize::TINY),
                        );

                        let plan = crate::perf::PerformancePlan::resolve(
                            &app.profile,
                            crate::perf::DEFAULT_OUTPUT,
                            &app.settings.performance(),
                        );
                        let plan_text = if plan.is_scaling() {
                            format!(
                                "{} {:.0}%",
                                plan.settings.filter.label(),
                                plan.vertical_ratio() * 100.0
                            )
                        } else {
                            "Native".to_string()
                        };
                        ui.add_space(Spacing::MD);
                        ui.label(
                            egui::RichText::new(plan_text)
                                .color(Palette::RAIL_MUTED)
                                .size(FontSize::TINY),
                        )
                        .on_hover_text(plan.describe());

                        ui.add_space(Spacing::MD);
                        ui.label(
                            egui::RichText::new(match app.settings.gpu_backend {
                                GpuBackendSetting::Vulkan => "Vulkan",
                                GpuBackendSetting::OpenGl => "OpenGL",
                            })
                            .color(Palette::RAIL_MUTED)
                            .size(FontSize::TINY),
                        );

                        // An idle window repaints on input only: its frame rate
                        // says nothing, so it shows a dash instead of a number.
                        let idle = app.emu_state == EmuState::Idle;
                        ui.add_space(Spacing::MD);
                        ui.label(
                            egui::RichText::new(if idle {
                                "—".to_string()
                            } else {
                                format!("{:.1} ms", app.frame_time_ms)
                            })
                            .color(Palette::RAIL_MUTED)
                            .size(FontSize::TINY),
                        );

                        ui.add_space(Spacing::MD);
                        ui.label(
                            egui::RichText::new(if idle {
                                "— fps".to_string()
                            } else {
                                format!("{:.0} fps", app.fps)
                            })
                            .color(fps_color(app.emu_state, app.fps))
                            .size(FontSize::SMALL),
                        );

                        ui.add_space(Spacing::MD);
                        let (rect, _) =
                            ui.allocate_exact_size(Vec2::new(1.0, 14.0), egui::Sense::hover());
                        ui.painter().rect_filled(rect, egui::Rounding::ZERO, Palette::RAIL_BORDER);
                    });
                });

                let rect = ui.max_rect();
                ui.painter().rect_filled(
                    Rect::from_min_size(
                        egui::pos2(rect.left(), rect.top()),
                        Vec2::new(rect.width(), 1.0),
                    ),
                    egui::Rounding::ZERO,
                    Palette::RAIL_BORDER,
                );
            });
    }
}

/// Frame counter colour. Idle keeps it muted: an idle window repaints on input
/// only, so its frame rate says nothing about emulation speed.
fn fps_color(state: EmuState, fps: f64) -> Color32 {
    if state != EmuState::Running {
        return Palette::RAIL_MUTED;
    }
    if fps >= 55.0 {
        Color32::from_rgb(124, 196, 154)
    } else if fps >= 30.0 {
        Color32::from_rgb(233, 180, 76)
    } else {
        Color32::from_rgb(232, 139, 126)
    }
}

#[derive(PartialEq, Clone, Copy)]
pub enum EmuState {
    Idle,
    Running,
    Paused,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_frame_counter_only_warns_while_running() {
        assert_eq!(fps_color(EmuState::Idle, 20.0), Palette::RAIL_MUTED);
        assert_eq!(fps_color(EmuState::Paused, 12.0), Palette::RAIL_MUTED);
        assert_eq!(fps_color(EmuState::Running, 60.0), Color32::from_rgb(124, 196, 154));
        assert_eq!(fps_color(EmuState::Running, 55.0), Color32::from_rgb(124, 196, 154));
        assert_eq!(fps_color(EmuState::Running, 42.0), Color32::from_rgb(233, 180, 76));
        assert_eq!(fps_color(EmuState::Running, 29.9), Color32::from_rgb(232, 139, 126));
    }
}
