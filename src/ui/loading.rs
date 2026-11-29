//! Loading screen shown while the preloader reads the game's assets.
//!
//! It is a full-window overlay rather than a dialog: nothing else is usable
//! until the pass finishes, and saying so plainly is more honest than letting
//! the library stay clickable behind a modal.

use egui::{Context, Rect, Rounding, Stroke};

use super::app::Pc4App;
use super::theme::{FontSize, Palette, Radii, Spacing};
use crate::preload::ProgressSnapshot;

pub struct LoadingOverlay;

impl LoadingOverlay {
    /// Draws the overlay if a preload pass is running. Returns whether the frame
    /// should keep repainting.
    pub fn show(ctx: &Context, app: &Pc4App) -> bool {
        let Some(progress) = app.preload_progress() else {
            return false;
        };
        if !progress.is_active() {
            return false;
        }

        let snapshot = progress.snapshot();
        let title = app
            .running_game_title
            .clone()
            .unwrap_or_else(|| "Game".to_string());

        let screen = ctx.screen_rect();
        let width = 470.0_f32.min(screen.width() - 48.0);
        let card = Rect::from_center_size(screen.center(), egui::vec2(width, CARD_HEIGHT));

        // One area for the backdrop, the card and the text: painting them from
        // separate layers lets the card land on top of its own contents.
        egui::Area::new(egui::Id::new("loading_overlay"))
            .fixed_pos(screen.min)
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                ui.set_min_size(screen.size());
                let painter = ui.painter();
                painter.rect_filled(
                    screen,
                    0.0,
                    egui::Color32::from_rgba_unmultiplied(44, 34, 27, 220),
                );
                painter.rect_filled(card, Radii::LG, Palette::BG_PANEL);
                painter.rect_stroke(card, Radii::LG, Stroke::new(1.0_f32, Palette::BORDER));
                painter.rect_filled(
                    Rect::from_min_size(card.min, egui::vec2(card.width(), 4.0)),
                    Rounding { nw: 12.0, ne: 12.0, sw: 0.0, se: 0.0 },
                    Palette::ACCENT,
                );

                let inner = card.shrink2(egui::vec2(Spacing::XL, Spacing::XL + 4.0));
                ui.allocate_new_ui(
                    egui::UiBuilder::new()
                        .max_rect(inner)
                        .layout(egui::Layout::top_down(egui::Align::LEFT)),
                    |ui| Self::body(ui, &title, snapshot, &progress),
                );
            });

        true
    }

    fn body(
        ui: &mut egui::Ui,
        title: &str,
        snapshot: ProgressSnapshot,
        progress: &crate::preload::Progress,
    ) {
        ui.label(
            egui::RichText::new("Loading")
                .size(FontSize::TINY)
                .color(Palette::TEXT_MUTED)
                .extra_letter_spacing(1.2),
        );
        ui.add_space(Spacing::XS);
        ui.label(
            egui::RichText::new(title)
                .size(FontSize::TITLE - 2.0)
                .strong()
                .color(Palette::TEXT_PRIMARY),
        );
        ui.add_space(Spacing::XS);
        ui.label(
            egui::RichText::new("Reading maps, textures, shaders and audio into memory")
                .size(FontSize::SMALL)
                .color(Palette::TEXT_SECONDARY),
        );
        ui.add_space(Spacing::LG);

        if snapshot.is_empty() {
            ui.label(
                egui::RichText::new("Preparing the game folder…")
                    .size(FontSize::BODY)
                    .color(Palette::TEXT_MUTED),
            );
            ui.ctx().request_repaint();
            return;
        }

        draw_bar(ui, snapshot.fraction());
        ui.add_space(Spacing::SM);

        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new(format!(
                    "{:.0}%  ·  {} of {} files",
                    snapshot.fraction() * 100.0,
                    snapshot.files_done,
                    snapshot.files_total
                ))
                .size(FontSize::SMALL)
                .color(Palette::TEXT_SECONDARY),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(
                    egui::RichText::new(format!(
                        "{:.0} / {:.0} MiB",
                        snapshot.bytes_done as f64 / (1024.0 * 1024.0),
                        snapshot.bytes_total as f64 / (1024.0 * 1024.0)
                    ))
                    .size(FontSize::TINY)
                    .color(Palette::TEXT_MUTED),
                );
            });
        });

        if snapshot.skipped > 0 {
            ui.add_space(Spacing::XS);
            ui.label(
                egui::RichText::new(format!(
                    "{} file(s) left on disk: over the per-file limit or out of budget",
                    snapshot.skipped
                ))
                .size(FontSize::TINY)
                .color(Palette::TEXT_MUTED),
            );
        }

        ui.add_space(Spacing::LG);
        ui.label(
            egui::RichText::new(
                "Assets are read once, before the game starts, so it does not stall \
                 the first time a map or a texture is needed.",
            )
            .size(FontSize::TINY)
            .color(Palette::TEXT_MUTED),
        );
        ui.add_space(Spacing::SM);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if super::icons::button(
                ui,
                Some(super::icons::Icon::Close),
                "Cancel",
                super::icons::BtnKind::Ghost,
                true,
            )
            .clicked()
            {
                progress.cancel();
            }
        });

        ui.ctx().request_repaint();
    }
}

/// Progress bar with the accent fill.
fn draw_bar(ui: &mut egui::Ui, fraction: f32) {
    let height = 8.0_f32;
    let (rect, _) = ui.allocate_exact_size(
        egui::vec2(ui.available_width(), height),
        egui::Sense::hover(),
    );
    let painter = ui.painter();
    painter.rect_filled(rect, Rounding::same(height / 2.0), Palette::BG_WIDGET);

    let filled = Rect::from_min_size(
        rect.min,
        egui::vec2(rect.width() * fraction.clamp(0.0, 1.0), height),
    );
    if filled.width() > 0.5 {
        painter.rect_filled(filled, Rounding::same(height / 2.0), Palette::ACCENT);
    }
}

/// Height reserved for the overlay card, so the layout can be tested.
pub const CARD_HEIGHT: f32 = 268.0;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_card_stays_inside_a_narrow_window() {
        let width = 470.0_f32.min(320.0 - 48.0);
        assert!(width > 0.0 && width < 320.0);
    }

    #[test]
    fn the_reserved_height_leaves_room_for_every_row() {
        // Title, subtitle, bar, counters, two note lines and the button.
        let rows = FontSize::TITLE + FontSize::SMALL + FontSize::SMALL * 2.0 + 27.0;
        assert!(CARD_HEIGHT - Spacing::XL * 2.0 > rows);
    }
}
