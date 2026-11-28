//! About dialog — version, stack, and legal compliance notice.

use egui::{Context, Window};
use crate::ui::{
    icons,
    theme::{FontSize, Palette, Radii, Spacing},
};

pub struct AboutWindow;

impl AboutWindow {
    pub fn show(ctx: &Context, open: &mut bool) {
        let mut close_clicked = false;
        Window::new(format!("{}  About Pc4", icons::INFO))
            .open(open)
            .resizable(false)
            .collapsible(false)
            .fixed_size([450.0, 370.0])
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .frame(egui::Frame::window(&ctx.style()).fill(Palette::BG_PANEL))
            .show(ctx, |ui| {
                ui.vertical_centered(|ui| {
                    ui.add_space(Spacing::MD);

                    ui.label(
                        egui::RichText::new("Pc4")
                            .size(44.0)
                            .color(Palette::ACCENT_BRIGHT)
                            .strong(),
                    );
                    ui.label(
                        egui::RichText::new("PlayStation 4 Emulator")
                            .size(FontSize::LARGE)
                            .color(Palette::TEXT_SECONDARY),
                    );
                    ui.add_space(4.0);
                    ui.label(
                        egui::RichText::new(concat!("Version ", env!("CARGO_PKG_VERSION")))
                            .size(FontSize::BODY)
                            .color(Palette::TEXT_MUTED),
                    );

                    ui.add_space(Spacing::MD);
                    ui.separator();
                    ui.add_space(Spacing::SM);

                    ui.horizontal_wrapped(|ui| {
                        for (badge, color) in [
                            ("Rust",     Palette::WARNING),
                            ("C++20",    Palette::INFO),
                            ("Vulkan",   Palette::ACCENT_BRIGHT),
                            ("egui",     Palette::SUCCESS),
                            ("LLVM JIT", Palette::GOLD),
                        ] {
                            egui::Frame::none()
                                .fill(egui::Color32::from_rgba_premultiplied(
                                    color.r() / 6,
                                    color.g() / 6,
                                    color.b() / 6,
                                    255,
                                ))
                                .rounding(Radii::PILL)
                                .inner_margin(egui::Margin { left: 10.0, right: 10.0, top: 3.0, bottom: 3.0 })
                                .show(ui, |ui| {
                                    ui.label(egui::RichText::new(badge).color(color).size(FontSize::SMALL));
                                });
                        }
                    });

                    ui.add_space(Spacing::MD);

                    egui::Frame::none()
                        .fill(Palette::BG_CARD)
                        .stroke(egui::Stroke::new(1.0_f32, Palette::BORDER))
                        .rounding(Radii::MD)
                        .inner_margin(egui::Margin::same(Spacing::MD))
                        .show(ui, |ui| {
                            ui.set_width(380.0);
                            ui.label(
                                egui::RichText::new(format!("{}  Legal Notice", icons::INFO))
                                    .color(Palette::TEXT_ACCENT)
                                    .size(FontSize::SMALL)
                                    .strong(),
                            );
                            ui.add_space(4.0);
                            ui.label(
                                egui::RichText::new(
                                    "Pc4 includes no Sony firmware, BIOS, encryption keys, or \
                                     proprietary system files. Emulation is implemented via \
                                     independent clean-room HLE (Sony v. Connectix, 2000). \
                                     Use only homebrew or personal game dumps you legally own.",
                                )
                                .color(Palette::TEXT_MUTED)
                                .size(FontSize::SMALL),
                            );
                        });

                    ui.add_space(Spacing::MD);

                    ui.horizontal(|ui| {
                        ui.hyperlink_to(
                            format!("{} GitHub", icons::GITHUB),
                            "https://github.com/ciao22king/Pc4",
                        );
                        ui.separator();
                        ui.hyperlink_to(
                            "License (GPL-2.0)",
                            "https://github.com/ciao22king/Pc4/blob/main/LICENSE",
                        );
                        ui.separator();
                        ui.hyperlink_to(
                            "LEGAL.md",
                            "https://github.com/ciao22king/Pc4/blob/main/LEGAL.md",
                        );
                    });

                    ui.add_space(Spacing::MD);
                    if ui
                        .add(egui::Button::new("  Close  ").fill(Palette::BG_WIDGET).rounding(Radii::MD))
                        .clicked()
                    {
                        close_clicked = true;
                    }
                });
            });
        if close_clicked {
            *open = false;
        }
    }
}
