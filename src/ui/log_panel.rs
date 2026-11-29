//! Dockable system log for live emulator diagnostics.

use egui::{Align2, Context, FontId, ScrollArea, Sense, TopBottomPanel, Vec2};

use super::app::Pc4App;
use super::icons::{self, Icon};
use super::theme::{FontSize, Palette, Radii, Spacing};
use crate::utils::log::{clear_logs, get_logs, LogLevel};

pub struct LogPanel;

impl LogPanel {
    pub fn show(ctx: &Context, app: &mut Pc4App) {
        if !app.show_log_panel {
            return;
        }

        TopBottomPanel::bottom("log_panel")
            .resizable(true)
            .min_height(120.0)
            .default_height(190.0)
            .frame(
                egui::Frame::none()
                    .fill(Palette::BG_PANEL)
                    .inner_margin(egui::Margin {
                        left: Spacing::LG,
                        right: Spacing::LG,
                        top: Spacing::MD,
                        bottom: Spacing::MD,
                    }),
            )
            .show(ctx, |ui| {
                let entries = get_logs();

                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new("System log")
                            .size(FontSize::BODY)
                            .strong()
                            .color(Palette::TEXT_PRIMARY),
                    );
                    ui.label(
                        egui::RichText::new(format!("{} entries", entries.len()))
                            .size(FontSize::TINY)
                            .color(Palette::TEXT_MUTED),
                    );

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if icons::icon_button(ui, Icon::Close, false, "Hide the log").clicked() {
                            app.show_log_panel = false;
                        }
                        if icons::button(ui, None, "Clear", icons::BtnKind::Ghost, true).clicked() {
                            clear_logs();
                        }
                    });
                });

                ui.add_space(Spacing::SM);

                egui::Frame::none()
                    .fill(Palette::BG_DARKEST)
                    .rounding(Radii::MD)
                    .inner_margin(egui::Margin::same(Spacing::SM))
                    .show(ui, |ui| {
                        ScrollArea::vertical()
                            .auto_shrink([false, false])
                            .stick_to_bottom(true)
                            .show(ui, |ui| {
                                for entry in &entries {
                                    log_row(ui, entry);
                                }
                            });
                    });
            });

    }
}

fn log_row(ui: &mut egui::Ui, entry: &crate::utils::log::LogEntry) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 18.0), Sense::hover());
    let painter = ui.painter();

    let color = match entry.level {
        LogLevel::Info => Palette::INFO,
        LogLevel::Warn => Palette::WARNING,
        LogLevel::Error => Palette::ERROR,
        LogLevel::Debug => Palette::TEXT_MUTED,
    };

    painter.text(
        egui::pos2(rect.left(), rect.center().y),
        Align2::LEFT_CENTER,
        &entry.timestamp,
        FontId::monospace(FontSize::TINY - 0.5),
        Palette::TEXT_MUTED,
    );
    painter.circle_filled(egui::pos2(rect.left() + 62.0, rect.center().y), 3.0, color);
    painter.text(
        egui::pos2(rect.left() + 72.0, rect.center().y),
        Align2::LEFT_CENTER,
        entry.level.label(),
        FontId::monospace(FontSize::TINY - 0.5),
        color,
    );
    painter.text(
        egui::pos2(rect.left() + 110.0, rect.center().y),
        Align2::LEFT_CENTER,
        format!("[{}]", entry.target),
        FontId::monospace(FontSize::TINY - 0.5),
        Palette::TEXT_SECONDARY,
    );
    painter.text(
        egui::pos2(rect.left() + 200.0, rect.center().y),
        Align2::LEFT_CENTER,
        &entry.message,
        FontId::monospace(FontSize::SMALL),
        Palette::TEXT_PRIMARY,
    );
}
