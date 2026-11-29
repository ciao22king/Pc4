//! About dialog: build information and the legal notice.

use egui::{Context, Rect, Ui, Vec2, Window};

use super::icons::{self, Icon};
use super::theme::{self, FontSize, Palette, Radii, Spacing};

pub struct AboutWindow;

impl AboutWindow {
    pub fn show(ctx: &Context, open: &mut bool) {
        let mut close_clicked = false;

        Window::new("About Pc4")
            .open(open)
            .resizable(false)
            .collapsible(false)
            .title_bar(false)
            .fixed_size([470.0, 440.0])
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .frame(
                egui::Frame::none()
                    .fill(Palette::BG_PANEL)
                    .stroke(egui::Stroke::new(1.0_f32, Palette::BORDER))
                    .rounding(Radii::LG)
                    .inner_margin(egui::Margin::same(Spacing::XL)),
            )
            .show(ctx, |ui| {
                ui.vertical_centered(|ui| {
                    let (mark_rect, _) = ui.allocate_exact_size(Vec2::splat(56.0), egui::Sense::hover());
                    ui.painter().rect_filled(mark_rect, Radii::LG, Palette::ACCENT);
                    icons::paint(
                        ui.painter(),
                        Rect::from_center_size(mark_rect.center(), Vec2::splat(32.0)),
                        Icon::Disc,
                        Palette::ON_ACCENT,
                        1.4,
                    );

                    ui.add_space(Spacing::MD);
                    ui.label(
                        egui::RichText::new("Pc4")
                            .size(FontSize::TITLE)
                            .strong()
                            .color(Palette::TEXT_PRIMARY),
                    );
                    ui.label(
                        egui::RichText::new("PlayStation 4 emulator")
                            .size(FontSize::BODY)
                            .color(Palette::TEXT_SECONDARY),
                    );
                    ui.add_space(Spacing::XS);
                    ui.label(
                        egui::RichText::new(concat!("Version ", env!("CARGO_PKG_VERSION")))
                            .size(FontSize::TINY)
                            .color(Palette::TEXT_MUTED),
                    );
                });

                ui.add_space(Spacing::LG);
                theme::hairline(ui);
                ui.add_space(Spacing::LG);

                ui.label(
                    egui::RichText::new(
                        "Open-source emulator for the PlayStation 4, written in Rust and C++. \
                         Runs homebrew ELF, decrypted SELF and PKG titles through an \
                         independent high-level reimplementation.",
                    )
                    .size(FontSize::BODY)
                    .color(Palette::TEXT_SECONDARY),
                );

                ui.add_space(Spacing::LG);

                egui::Frame::none()
                    .fill(Palette::BG_CARD)
                    .stroke(egui::Stroke::new(1.0_f32, Palette::BORDER_SUBTLE))
                    .rounding(Radii::MD)
                    .inner_margin(egui::Margin::same(Spacing::MD))
                    .show(ui, |ui| {
                        ui.horizontal_top(|ui| {
                            let (rect, _) =
                                ui.allocate_exact_size(Vec2::splat(14.0), egui::Sense::hover());
                            icons::paint(ui.painter(), rect, Icon::Shield, Palette::SUCCESS, 1.3);
                            ui.add_space(Spacing::SM);
                            ui.vertical(|ui| {
                                ui.label(
                                    egui::RichText::new("No proprietary Sony content")
                                        .size(FontSize::SMALL)
                                        .strong()
                                        .color(Palette::TEXT_PRIMARY),
                                );
                                ui.add_space(2.0);
                                ui.label(
                                    egui::RichText::new(
                                        "Pc4 ships no firmware, BIOS, encryption keys or system \
                                         libraries. Use it only with homebrew or dumps you own.",
                                    )
                                    .size(FontSize::TINY)
                                    .color(Palette::TEXT_MUTED),
                                );
                            });
                        });
                    });

                ui.add_space(Spacing::LG);

                ui.horizontal(|ui| {
                    link(ui, "GitHub", "https://github.com/ciao22king/Pc4");
                    bullet(ui);
                    link(
                        ui,
                        "License",
                        "https://github.com/ciao22king/Pc4/blob/main/LICENSE",
                    );
                    bullet(ui);
                    link(
                        ui,
                        "Legal notice",
                        "https://github.com/ciao22king/Pc4/blob/main/LEGAL.md",
                    );
                });

                ui.add_space(Spacing::LG);

                ui.vertical_centered(|ui| {
                    if icons::button(ui, None, "Close", icons::BtnKind::Normal, true).clicked() {
                        close_clicked = true;
                    }
                });
            });

        if close_clicked {
            *open = false;
        }
    }
}

fn link(ui: &mut Ui, label: &str, url: &str) {
    ui.hyperlink_to(egui::RichText::new(label).size(FontSize::SMALL), url);
}

fn bullet(ui: &mut Ui) {
    ui.label(
        egui::RichText::new("·")
            .size(FontSize::SMALL)
            .color(Palette::TEXT_MUTED),
    );
}
