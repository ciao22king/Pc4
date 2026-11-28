//! FPS / debug overlay — drawn on top of the game viewport

use egui::{Context, Area, Order, Align2};
use crate::ui::{icons, theme::{Palette, Radii, FontSize}};
use super::app::Pc4App;

pub struct FpsOverlay;

impl FpsOverlay {
    pub fn show(ctx: &Context, app: &Pc4App) {
        if !app.show_fps_overlay { return; }

        Area::new(egui::Id::new("fps_overlay"))
            .order(Order::Foreground)
            .anchor(Align2::RIGHT_TOP, [-12.0, 40.0])
            .show(ctx, |ui| {
                egui::Frame::none()
                    .fill(egui::Color32::from_black_alpha(180))
                    .rounding(Radii::MD)
                    .inner_margin(egui::Margin { left: 10.0, right: 10.0, top: 6.0, bottom: 6.0 })
                    .show(ui, |ui| {
                        ui.set_min_width(130.0);

                        let fps_col = if app.fps >= 55.0 { Palette::SUCCESS }
                                      else if app.fps >= 30.0 { Palette::WARNING }
                                      else { Palette::ERROR };

                        // FPS
                        ui.horizontal(|ui| {
                            ui.label(egui::RichText::new(icons::FPS).color(fps_col).size(12.0));
                            ui.label(egui::RichText::new(format!("{:.0} FPS", app.fps)).color(fps_col).size(FontSize::MEDIUM).strong());
                            ui.label(egui::RichText::new(format!("({:.1} ms)", 1000.0 / app.fps.max(1.0))).color(Palette::TEXT_MUTED).size(FontSize::TINY));
                        });

                        if app.show_debug_info {
                            ui.add_space(4.0);
                            ui.separator();
                            ui.add_space(2.0);

                            stat_row(ui, icons::CPU, "CPU", &format!("{:.1}%", app.cpu_usage));
                            stat_row(ui, icons::GPU, "GPU", &format!("{:.1}%", app.gpu_usage));
                            stat_row(ui, icons::MEMORY, "RAM", &format!("{} MB", app.ram_usage_mb));
                            stat_row(ui, icons::SHADER_CACHE, "Shaders", &format!("{} compiled", app.shaders_compiled));
                        }
                    });
            });
    }
}

fn stat_row(ui: &mut egui::Ui, icon: &str, label: &str, value: &str) {
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new(icon).color(Palette::TEXT_MUTED).size(10.0));
        ui.label(egui::RichText::new(label).color(Palette::TEXT_MUTED).size(FontSize::TINY));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(egui::RichText::new(value).color(Palette::TEXT_PRIMARY).size(FontSize::TINY).monospace());
        });
    });
}
