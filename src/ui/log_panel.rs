//! Dockable System Log Panel for live emulator diagnostics.

use egui::{Context, ScrollArea, TopBottomPanel};
use crate::ui::{
    icons,
    theme::{FontSize, Palette, Radii, Spacing},
};
use crate::utils::log::{clear_logs, get_logs, LogLevel};
use super::app::Pc4App;

pub struct LogPanel;

impl LogPanel {
    pub fn show(ctx: &Context, app: &mut Pc4App) {
        if !app.show_log_panel {
            return;
        }

        TopBottomPanel::bottom("log_panel")
            .resizable(true)
            .min_height(130.0)
            .default_height(180.0)
            .frame(
                egui::Frame::none()
                    .fill(Palette::BG_DARK)
                    .stroke(egui::Stroke::new(1.0_f32, Palette::BORDER))
                    .inner_margin(egui::Margin::same(Spacing::SM)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new(format!("{}  SYSTEM LOG", icons::LOG))
                            .color(Palette::TEXT_SECONDARY)
                            .size(FontSize::TINY)
                            .strong(),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button(icons::CLOSE).on_hover_text("Close Log Panel").clicked() {
                            app.show_log_panel = false;
                        }
                        if ui.small_button("Clear").clicked() {
                            clear_logs();
                        }
                    });
                });

                ui.add(egui::Separator::default().horizontal());

                let entries = get_logs();
                ScrollArea::vertical()
                    .auto_shrink([false; 2])
                    .stick_to_bottom(true)
                    .show(ui, |ui| {
                        for entry in &entries {
                            let color = match entry.level {
                                LogLevel::Info  => Palette::INFO,
                                LogLevel::Warn  => Palette::WARNING,
                                LogLevel::Error => Palette::ERROR,
                                LogLevel::Debug => Palette::TEXT_MUTED,
                            };
                            ui.horizontal(|ui| {
                                ui.label(
                                    egui::RichText::new(&entry.timestamp)
                                        .color(Palette::TEXT_MUTED)
                                        .monospace()
                                        .size(FontSize::TINY),
                                );
                                egui::Frame::none()
                                    .fill(Palette::BG_CARD)
                                    .rounding(Radii::SM)
                                    .inner_margin(egui::Margin { left: 4.0, right: 4.0, top: 0.0, bottom: 0.0 })
                                    .show(ui, |ui| {
                                        ui.label(
                                            egui::RichText::new(entry.level.label())
                                                .color(color)
                                                .monospace()
                                                .size(FontSize::TINY),
                                        );
                                    });
                                ui.label(
                                    egui::RichText::new(format!("[{}]", entry.target))
                                        .color(Palette::TEXT_SECONDARY)
                                        .monospace()
                                        .size(FontSize::TINY),
                                );
                                ui.label(
                                    egui::RichText::new(&entry.message)
                                        .color(Palette::TEXT_PRIMARY)
                                        .monospace()
                                        .size(FontSize::SMALL),
                                );
                            });
                        }
                    });
            });
    }
}
