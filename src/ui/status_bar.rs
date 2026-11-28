//! Status bar: emulation state on the left, live counters on the right.

use egui::{Context, TopBottomPanel};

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
                    .fill(Palette::BG_DARK)
                    .stroke(egui::Stroke::new(1.0_f32, Palette::BORDER_SUBTLE))
                    .inner_margin(egui::Margin {
                        left: 12.0,
                        right: 12.0,
                        top: 0.0,
                        bottom: 0.0,
                    }),
            )
            .show(ctx, |ui| {
                ui.horizontal_centered(|ui| {
                    let (color, label) = match app.emu_state {
                        EmuState::Idle => (Palette::TEXT_MUTED, "Idle"),
                        EmuState::Running => (Palette::SUCCESS, "Running"),
                        EmuState::Paused => (Palette::WARNING, "Paused"),
                    };

                    let (dot_rect, _) =
                        ui.allocate_exact_size(egui::Vec2::splat(8.0), egui::Sense::hover());
                    ui.painter().circle_filled(dot_rect.center(), 3.0, color);
                    ui.label(
                        egui::RichText::new(label)
                            .color(color)
                            .size(FontSize::SMALL),
                    );

                    ui.add_space(6.0);
                    ui.label(
                        egui::RichText::new(
                            app.running_game_title.as_deref().unwrap_or("No title loaded"),
                        )
                        .color(Palette::TEXT_SECONDARY)
                        .size(FontSize::SMALL),
                    );

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            egui::RichText::new(concat!("v", env!("CARGO_PKG_VERSION")))
                                .color(Palette::TEXT_MUTED)
                                .size(FontSize::TINY),
                        );
                        ui.add_space(Spacing::MD);

                        let plan = crate::perf::PerformancePlan::resolve(
                            &app.profile,
                            crate::perf::DEFAULT_OUTPUT,
                            &app.settings.performance(),
                        );
                        let plan_text = if plan.is_scaling() {
                            format!(
                                "{} · {:.0}%",
                                plan.settings.filter.label(),
                                plan.vertical_ratio() * 100.0
                            )
                        } else {
                            "Native".to_string()
                        };
                        ui.label(
                            egui::RichText::new(plan_text)
                                .color(Palette::TEXT_MUTED)
                                .size(FontSize::TINY),
                        )
                        .on_hover_text(plan.describe());

                        ui.add_space(Spacing::MD);
                        ui.label(
                            egui::RichText::new(match app.settings.gpu_backend {
                                GpuBackendSetting::Vulkan => "Vulkan",
                                GpuBackendSetting::OpenGl => "OpenGL",
                            })
                            .color(Palette::TEXT_MUTED)
                            .size(FontSize::TINY),
                        );
                        ui.add_space(Spacing::MD);

                        let fps_color = if app.fps >= 55.0 {
                            Palette::SUCCESS
                        } else if app.fps >= 30.0 {
                            Palette::WARNING
                        } else {
                            Palette::ERROR
                        };
                        ui.label(
                            egui::RichText::new(format!("{:.1} ms", app.frame_time_ms))
                                .color(Palette::TEXT_MUTED)
                                .size(FontSize::TINY),
                        );
                        ui.add_space(Spacing::MD);
                        ui.label(
                            egui::RichText::new(format!("{:.0} fps", app.fps))
                                .color(if app.fps >= 0.5 {
                                    fps_color
                                } else {
                                    Palette::TEXT_MUTED
                                })
                                .size(FontSize::SMALL),
                        );
                    });
                });
            });
    }
}

#[derive(PartialEq, Clone, Copy)]
pub enum EmuState {
    Idle,
    Running,
    Paused,
}
