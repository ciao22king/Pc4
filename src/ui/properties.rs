//! Properties dialog for a single library entry.

use egui::{Align2, Color32, Context, FontId, Rect, Sense, Ui, Vec2, Window};

use super::app::Pc4App;
use super::game_library::GameEntry;
use super::icons::{self, Icon};
use super::theme::{self, FontSize, Palette, Radii, Spacing};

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
        let mut close_clicked = false;
        Window::new("Properties")
            .open(&mut open)
            .resizable(false)
            .collapsible(false)
            .title_bar(false)
            .fixed_size([470.0, 372.0])
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .frame(
                egui::Frame::none()
                    .fill(Palette::BG_PANEL)
                    .stroke(egui::Stroke::new(1.0_f32, Palette::BORDER))
                    .rounding(Radii::LG)
                    .inner_margin(egui::Margin::same(Spacing::XL)),
            )
            .show(ctx, |ui| {
                header(ui, &game, &mut close_clicked);

                ui.add_space(Spacing::LG);
                theme::hairline(ui);
                ui.add_space(Spacing::SM);

                row(ui, "Title ID", &game.title_id, true);
                row(ui, "Format", &game.format, false);
                row(ui, "Version", &game.version, false);
                row(ui, "Size", &game.size_str(), false);
                row(ui, "Play time", &game.play_time_str(), false);

                ui.add_space(Spacing::SM);
                theme::section_label(ui, "Path");
                ui.add_space(Spacing::XS);

                egui::Frame::none()
                    .fill(Palette::BG_WIDGET)
                    .rounding(Radii::SM)
                    .inner_margin(egui::Margin::same(Spacing::SM))
                    .show(ui, |ui| {
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(&game.path)
                                    .monospace()
                                    .size(FontSize::TINY)
                                    .color(Palette::TEXT_SECONDARY),
                            )
                            .truncate(),
                        );
                    });

                ui.add_space(Spacing::LG);

                ui.horizontal(|ui| {
                    if icons::button(ui, Some(Icon::Play), "Play", icons::BtnKind::Accent, true)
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

        if close_clicked || !open {
            app.properties_game_id = None;
        }
    }
}

fn header(ui: &mut Ui, game: &GameEntry, open: &mut bool) {
    ui.horizontal(|ui| {
        let (thumb, _) = ui.allocate_exact_size(Vec2::new(56.0, 72.0), Sense::hover());
        let (top, bottom) = theme::cover_gradient(&game.title);
        theme::paint_gradient(ui.painter(), thumb, Radii::MD, top, bottom);
        icons::paint(
            ui.painter(),
            Rect::from_center_size(thumb.center(), Vec2::splat(22.0)),
            Icon::Disc,
            Color32::from_rgba_unmultiplied(42, 33, 27, 110),
            1.2,
        );

        ui.add_space(Spacing::MD);
        ui.vertical(|ui| {
            ui.add_space(Spacing::XS);
            ui.label(
                egui::RichText::new(&game.title)
                    .size(FontSize::LARGE)
                    .strong()
                    .color(Palette::TEXT_PRIMARY),
            );
            ui.label(
                egui::RichText::new(format!("{}  ·  {}", game.title_id, game.format))
                    .size(FontSize::TINY)
                    .color(Palette::TEXT_MUTED),
            );
            ui.add_space(Spacing::SM);

            let color = game.compat.color();
            let galley = ui.painter().layout_no_wrap(
                game.compat.label().to_string(),
                FontId::proportional(FontSize::TINY),
                color,
            );
            let (pill, _) = ui.allocate_exact_size(
                Vec2::new(galley.size().x + 18.0, 20.0),
                Sense::hover(),
            );
            let painter = ui.painter();
            painter.rect_filled(pill, Radii::PILL, color.gamma_multiply(0.10));
            painter.galley(
                egui::pos2(pill.left() + 9.0, pill.center().y - galley.size().y / 2.0),
                galley,
                color,
            );
        });

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
            if icons::icon_button(ui, Icon::Close, false, "Close").clicked() {
                *open = false;
            }
        });
    });
}

fn row(ui: &mut Ui, label: &str, value: &str, mono: bool) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 28.0), Sense::hover());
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
        FontId::proportional(FontSize::BODY)
    };
    painter.text(
        egui::pos2(rect.right(), rect.center().y),
        Align2::RIGHT_CENTER,
        value,
        font,
        Palette::TEXT_PRIMARY,
    );
}
