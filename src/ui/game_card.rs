//! Performance overlay drawn on top of the main window.

use egui::{Align2, Area, Color32, Context, Order};

use super::app::Pc4App;
use super::icons::{self, Icon};
use super::theme::{FontSize, Palette, Radii, Spacing};

pub struct FpsOverlay;

impl FpsOverlay {
    pub fn show(ctx: &Context, app: &Pc4App) {
        let dialog_open = app.show_settings
            || app.show_about
            || app.properties_game_id.is_some()
            || app.show_shader_cache
            || app.show_patches
            || app.show_cheats;

        if !app.show_fps_overlay || dialog_open {
            return;
        }

        if app.central_rect.width() <= 0.0 {
            return;
        }

        Area::new(egui::Id::new("fps_overlay"))
            .order(Order::Foreground)
            .pivot(Align2::RIGHT_BOTTOM)
            .fixed_pos(app.central_rect.right_bottom() - egui::vec2(16.0, 16.0))
            .show(ctx, |ui| {
                egui::Frame::none()
                    .fill(Color32::from_rgba_unmultiplied(44, 34, 27, 236))
                    .stroke(egui::Stroke::new(1.0_f32, Palette::RAIL_BORDER))
                    .rounding(Radii::MD)
                    .inner_margin(egui::Margin::same(12.0))
                    .show(ui, |ui| {
                        ui.set_min_width(126.0);

                        let fps_color = if app.fps >= 55.0 {
                            Color32::from_rgb(124, 196, 154)
                        } else if app.fps >= 30.0 {
                            Color32::from_rgb(233, 180, 76)
                        } else {
                            Color32::from_rgb(232, 139, 126)
                        };

                        ui.horizontal(|ui| {
                            let (rect, _) = ui.allocate_exact_size(
                                egui::Vec2::splat(13.0),
                                egui::Sense::hover(),
                            );
                            icons::paint(ui.painter(), rect, Icon::Activity, fps_color, 1.4);
                            ui.label(
                                egui::RichText::new(if app.fps >= 0.5 {
                                    format!("{:.0}", app.fps)
                                } else {
                                    "--".to_string()
                                })
                                .size(FontSize::LARGE)
                                .strong()
                                .color(fps_color),
                            );
                            ui.label(
                                egui::RichText::new("fps")
                                    .size(FontSize::TINY)
                                    .color(Palette::RAIL_MUTED),
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    ui.label(
                                        egui::RichText::new(if app.fps >= 0.5 {
                                            format!("{:.1} ms", app.frame_time_ms)
                                        } else {
                                            "—".to_string()
                                        })
                                        .size(FontSize::TINY)
                                        .color(Palette::RAIL_MUTED),
                                    );
                                },
                            );
                        });

                        if app.show_debug_info {
                            ui.add_space(Spacing::SM);
                            let (rect, _) = ui.allocate_exact_size(
                                egui::vec2(ui.available_width(), 1.0),
                                egui::Sense::hover(),
                            );
                            ui.painter().rect_filled(rect, egui::Rounding::ZERO, Palette::RAIL_BORDER);
                            ui.add_space(Spacing::SM);

                            stat_row(ui, "Shaders", &format!("{}", app.shaders_compiled));
                            stat_row(ui, "Threads", &format!("{}", app.settings.cpu_threads));
                            stat_row(
                                ui,
                                "CPU",
                                match app.settings.cpu_mode {
                                    super::settings::CpuMode::Jit => "JIT",
                                    super::settings::CpuMode::Interpreter => "Interpreter",
                                },
                            );
                        }
                    });
            });
    }
}

fn stat_row(ui: &mut egui::Ui, label: &str, value: &str) {
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new(label)
                .size(FontSize::TINY)
                .color(Palette::RAIL_MUTED),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(
                egui::RichText::new(value)
                    .size(FontSize::TINY)
                    .color(Palette::RAIL_TEXT),
            );
        });
    });
}
