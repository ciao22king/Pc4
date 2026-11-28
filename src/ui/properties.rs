//! Properties dialog for a single library entry.

use egui::{Align2, Context, FontId, Rect, Sense, Ui, Vec2, Window};

use super::app::Pc4App;
use super::icons::{self, Icon};
use super::theme::{FontSize, Palette, Radii, Spacing};
use super::game_library::GameEntry;

pub struct PropertiesWindow;

impl PropertiesWindow {
    pub fn show(ctx: &Context, app: &mut Pc4App) {
        let Some(target_id) = app.properties_game_id.clone() else {
            return;
        };
        let Some(game) = app.games.iter().find(|g| g.title_id == target_id).cloned() else {
            app.properties_game_id = None;
            return;
        };

        let mut open = true;
        Window::new("Properties")
            .open(&mut open)
            .resizable(false)
            .collapsible(false)
            .fixed_size([430.0, 336.0])
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .frame(
                egui::Frame::none()
                    .fill(Palette::BG_PANEL)
                    .stroke(egui::Stroke::new(1.0_f32, Palette::BORDER))
                    .rounding(Radii::LG)
                    .inner_margin(egui::Margin::same(Spacing::LG)),
            )
            .show(ctx, |ui| {
                header(ui, &game);

                ui.add_space(Spacing::MD);
                super::theme::hairline(ui);
                ui.add_space(Spacing::SM);

                row(ui, "Title ID", &game.title_id, true);
                row(ui, "Format", &game.format, false);
                row(ui, "Version", &game.version, false);
                row(ui, "Size", &game.size_str(), false);
                row(ui, "Play time", &game.play_time_str(), false);
                row(ui, "Compatibility", game.compat.label(), false);

                ui.add_space(Spacing::SM);
                super::theme::section_label(ui, "Path");
                ui.add_space(Spacing::XS);

                egui::Frame::none()
                    .fill(Palette::BG_DARKEST)
                    .stroke(egui::Stroke::new(1.0_f32, Palette::BORDER_SUBTLE))
                    .rounding(Radii::SM)
                    .inner_margin(egui::Margin::same(Spacing::SM))
                    .show(ui, |ui| {
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(&game.path)
                                    .monospace()
                                    .size(FontSize::TINY + 0.5)
                                    .color(Palette::TEXT_SECONDARY),
                            )
                            .truncate(),
                        );
                    });

                ui.add_space(Spacing::LG);

                ui.horizontal(|ui| {
                    if icons::button(ui, Some(Icon::Play), "Launch", icons::BtnKind::Accent, true)
                        .clicked()
                    {
                        app.action_launch_game(&game.path);
                        app.properties_game_id = None;
                    }
                    if icons::button(ui, Some(Icon::Folder), "Show in folder", icons::BtnKind::Normal, true)
                        .clicked()
                    {
                        app.action_open_file_location(&game.path);
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if icons::button(ui, None, "Close", icons::BtnKind::Ghost, true).clicked() {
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

fn header(ui: &mut Ui, game: &GameEntry) {
    ui.horizontal(|ui| {
        let (thumb, _) = ui.allocate_exact_size(Vec2::splat(40.0), Sense::hover());
        ui.painter().rect_filled(thumb, Radii::SM, Palette::BG_WIDGET);
        icons::paint(
            ui.painter(),
            Rect::from_center_size(thumb.center(), Vec2::splat(18.0)),
            Icon::Disc,
            Palette::TEXT_MUTED,
            1.2,
        );

        ui.add_space(Spacing::SM);
        ui.vertical(|ui| {
            ui.label(
                egui::RichText::new(&game.title)
                    .size(FontSize::MEDIUM)
                    .strong()
                    .color(Palette::TEXT_PRIMARY),
            );
            ui.label(
                egui::RichText::new(format!("{}  ·  {}", game.title_id, game.format))
                    .size(FontSize::TINY)
                    .color(Palette::TEXT_MUTED),
            );
        });

        ui.allocate_ui_with_layout(
            Vec2::new(120.0, 34.0),
            egui::Layout::right_to_left(egui::Align::Center),
            |ui| {
            let color = game.compat.color();
            egui::Frame::none()
                .fill(color.gamma_multiply(0.14))
                .stroke(egui::Stroke::new(1.0_f32, color.gamma_multiply(0.35)))
                .rounding(Radii::PILL)
                .inner_margin(egui::Margin {
                    left: 8.0,
                    right: 8.0,
                    top: 2.0,
                    bottom: 2.0,
                })
                .show(ui, |ui| {
                    ui.label(
                        egui::RichText::new(game.compat.label())
                            .size(FontSize::TINY)
                            .color(color),
                    );
                });
            },
        );
    });
}

fn row(ui: &mut Ui, label: &str, value: &str, mono: bool) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 26.0), Sense::hover());
    let painter = ui.painter();

    painter.text(
        egui::pos2(rect.left(), rect.center().y),
        Align2::LEFT_CENTER,
        label,
        FontId::proportional(FontSize::SMALL),
        Palette::TEXT_MUTED,
    );

    let font = if mono {
        FontId::monospace(FontSize::SMALL)
    } else {
        FontId::proportional(FontSize::SMALL + 0.5)
    };
    painter.text(
        egui::pos2(rect.right(), rect.center().y),
        Align2::RIGHT_CENTER,
        value,
        font,
        Palette::TEXT_PRIMARY,
    );
}
