//! Game Properties modal dialog.

use egui::{Context, Window};
use crate::ui::{
    icons,
    theme::{FontSize, Palette, Radii, Spacing},
};
use super::app::Pc4App;

pub struct PropertiesWindow;

impl PropertiesWindow {
    pub fn show(ctx: &Context, app: &mut Pc4App) {
        let Some(ref target_id) = app.properties_game_id.clone() else {
            return;
        };
        let Some(game) = app.games.iter().find(|g| &g.title_id == target_id).cloned() else {
            app.properties_game_id = None;
            return;
        };

        let mut open = true;
        Window::new(format!("{}  Properties — {}", icons::INFO, game.title))
            .open(&mut open)
            .resizable(false)
            .collapsible(false)
            .fixed_size([440.0, 310.0])
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .frame(egui::Frame::window(&ctx.style()).fill(Palette::BG_PANEL))
            .show(ctx, |ui| {
                ui.add_space(Spacing::XS);
                egui::Grid::new("props_grid")
                    .num_columns(2)
                    .spacing([Spacing::LG, Spacing::SM])
                    .show(ui, |ui| {
                        prop_row(ui, "Title", &game.title);
                        prop_row(ui, "Title ID", &game.title_id);
                        prop_row(ui, "Format", &game.format);
                        prop_row(ui, "Version", &game.version);
                        prop_row(ui, "Size", &game.size_str());
                        prop_row(ui, "Play Time", &game.play_time_str());
                        prop_row(ui, "Compatibility", game.compat.label());
                        prop_row(ui, "Path", &game.path);
                    });

                ui.add_space(Spacing::LG);
                ui.separator();
                ui.add_space(Spacing::SM);

                ui.horizontal(|ui| {
                    if ui
                        .add(egui::Button::new(format!("{}  Launch", icons::PLAY)).fill(Palette::ACCENT).rounding(Radii::SM))
                        .clicked()
                    {
                        app.action_launch_game(&game.path);
                        app.properties_game_id = None;
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("Close").clicked() {
                            app.properties_game_id = None;
                        }
                    });
                });
            });

        if !open {
            app.properties_game_id = None;
        }
    }
}

fn prop_row(ui: &mut egui::Ui, label: &str, value: &str) {
    ui.label(egui::RichText::new(label).color(Palette::TEXT_MUTED).size(FontSize::SMALL));
    ui.label(egui::RichText::new(value).color(Palette::TEXT_PRIMARY).size(FontSize::SMALL));
    ui.end_row();
}
