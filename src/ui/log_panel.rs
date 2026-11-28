//! Dockable system log panel for live emulator diagnostics.

use egui::{Align2, Context, FontId, ScrollArea, Sense, TopBottomPanel, Vec2};

use super::app::Pc4App;
use super::icons::{self, Icon};
use super::theme::{FontSize, Palette, Spacing};
use crate::utils::log::{clear_logs, get_logs, LogLevel};

pub struct LogPanel;

impl LogPanel {
    pub fn show(ctx: &Context, app: &mut Pc4App) {
        if !app.show_log_panel {
            return;
        }

        TopBottomPanel::bottom("log_panel")
            .resizable(true)
            .min_height(110.0)
            .default_height(170.0)
            .frame(
                egui::Frame::none()
                    .fill(Palette::BG_DARK)
                    .stroke(egui::Stroke::new(1.0_f32, Palette::BORDER_SUBTLE))
                    .inner_margin(egui::Margin {
                        left: Spacing::MD,
                        right: Spacing::MD,
                        top: Spacing::SM,
                        bottom: Spacing::SM,
                    }),
            )
            .show(ctx, |ui| {
                let entries = get_logs();

                ui.horizontal(|ui| {
                    let (rect, _) = ui.allocate_exact_size(Vec2::splat(13.0), Sense::hover());
                    icons::paint(ui.painter(), rect, Icon::Terminal, Palette::TEXT_SECONDARY, 1.3);
                    ui.label(
                        egui::RichText::new("System log")
                            .size(FontSize::SMALL)
                            .strong()
                            .color(Palette::TEXT_SECONDARY),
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

                ui.add_space(Spacing::XS);
                super::theme::hairline(ui);
                ui.add_space(Spacing::XS);

                ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .stick_to_bottom(true)
                    .show(ui, |ui| {
                        for entry in &entries {
                            log_row(ui, entry);
                        }
                    });
            });
    }
}

fn log_row(ui: &mut egui::Ui, entry: &crate::utils::log::LogEntry) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 17.0), Sense::hover());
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
    painter.circle_filled(egui::pos2(rect.left() + 60.0, rect.center().y), 3.0, color);
    painter.text(
        egui::pos2(rect.left() + 70.0, rect.center().y),
        Align2::LEFT_CENTER,
        entry.level.label(),
        FontId::monospace(FontSize::TINY - 0.5),
        color,
    );
    painter.text(
        egui::pos2(rect.left() + 106.0, rect.center().y),
        Align2::LEFT_CENTER,
        format!("[{}]", entry.target),
        FontId::monospace(FontSize::TINY - 0.5),
        Palette::TEXT_SECONDARY,
    );
    painter.text(
        egui::pos2(rect.left() + 196.0, rect.center().y),
        Align2::LEFT_CENTER,
        &entry.message,
        FontId::monospace(FontSize::SMALL),
        Palette::TEXT_PRIMARY,
    );
}
