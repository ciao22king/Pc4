//! Status bar — bottom bar with FPS, emulation state, game info

use egui::{Context, TopBottomPanel};
use crate::ui::{icons, theme::{FontSize, Palette}};
use super::app::Pc4App;

pub struct StatusBar;

impl StatusBar {
    pub fn show(ctx: &Context, app: &Pc4App) {
        TopBottomPanel::bottom("status_bar")
            .exact_height(26.0)
            .frame(
                egui::Frame::none()
                    .fill(Palette::BG_DARKEST)
                    .inner_margin(egui::Margin { left: 12.0, right: 12.0, top: 2.0, bottom: 2.0 })
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.set_min_height(22.0);

                    // ── Left: Emulation state ──────────────────────────────
                    let (state_icon, state_color, state_label) = match app.emu_state {
                        EmuState::Idle    => (icons::STOP,  Palette::TEXT_MUTED,    "Idle"),
                        EmuState::Running => (icons::PLAY,  Palette::SUCCESS,       "Running"),
                        EmuState::Paused  => (icons::PAUSE, Palette::WARNING,       "Paused"),
                    };

                    ui.label(egui::RichText::new(state_icon).color(state_color).size(11.0));
                    ui.label(egui::RichText::new(state_label).color(state_color).size(FontSize::SMALL));

                    if let Some(ref title) = app.running_game_title {
                        ui.separator();
                        ui.label(egui::RichText::new(title).color(Palette::TEXT_SECONDARY).size(FontSize::SMALL));
                    }

                    // ── Right: Metrics ────────────────────────────────────
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        // Version
                        ui.label(
                            egui::RichText::new(concat!("Pc4 v", env!("CARGO_PKG_VERSION")))
                                .color(Palette::TEXT_MUTED)
                                .size(FontSize::TINY)
                        );

                        ui.separator();

                        // GPU backend
                        ui.label(
                            egui::RichText::new(format!("{} Vulkan", icons::GPU))
                                .color(Palette::TEXT_MUTED)
                                .size(FontSize::SMALL)
                        );

                        ui.separator();

                        // FPS counter
                        let fps_color = if app.fps >= 55.0 { Palette::SUCCESS }
                                        else if app.fps >= 30.0 { Palette::WARNING }
                                        else { Palette::ERROR };
                        ui.label(
                            egui::RichText::new(format!("{} {:.0} FPS", icons::FPS, app.fps))
                                .color(fps_color)
                                .size(FontSize::SMALL)
                        );

                        if app.emu_state == EmuState::Running {
                            ui.separator();
                            // Frame time
                            ui.label(
                                egui::RichText::new(format!("{:.1} ms", 1000.0 / app.fps.max(1.0)))
                                    .color(Palette::TEXT_MUTED)
                                    .size(FontSize::SMALL)
                            );
                        }
                    });
                });
            });
    }
}

#[derive(PartialEq, Clone, Copy)]
pub enum EmuState { Idle, Running, Paused }
