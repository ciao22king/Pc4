//! Menu bar and main action toolbar.

use egui::{menu, Color32, Context, TopBottomPanel, Ui};
use crate::ui::{
    icons,
    status_bar::EmuState,
    theme::{FontSize, Palette, Radii},
};

#[derive(PartialEq, Clone, Copy, serde::Serialize, serde::Deserialize)]
pub enum ViewMode {
    Grid,
    List,
}

pub struct MenuBar;

impl MenuBar {
    pub fn show(ctx: &Context, app: &mut super::app::Pc4App) {
        // ── Menu strip ──────────────────────────────────────────────────────
        TopBottomPanel::top("menu_bar")
            .frame(
                egui::Frame::none()
                    .fill(Palette::BG_DARKEST)
                    .inner_margin(egui::Margin { left: 10.0, right: 10.0, top: 4.0, bottom: 4.0 }),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    // Geometric brand badge
                    let (badge_rect, _) = ui.allocate_exact_size(egui::vec2(20.0, 20.0), egui::Sense::hover());
                    ui.painter().rect_filled(badge_rect, Radii::SM, Palette::ACCENT);
                    ui.painter().text(
                        badge_rect.center(),
                        egui::Align2::CENTER_CENTER,
                        "P4",
                        egui::FontId::proportional(10.0),
                        Color32::WHITE,
                    );

                    ui.label(
                        egui::RichText::new("Pc4")
                            .color(Palette::TEXT_PRIMARY)
                            .size(15.0)
                            .strong(),
                    );
                    ui.separator();

                    menu::bar(ui, |ui| {
                        Self::menu_file(ui, app);
                        Self::menu_emulation(ui, app);
                        Self::menu_view(ui, app);
                        Self::menu_tools(ui, app);
                        Self::menu_help(ui, app);
                    });

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        egui::Frame::none()
                            .fill(Color32::from_rgba_premultiplied(72, 199, 142, 22))
                            .stroke(egui::Stroke::new(1.0_f32, Color32::from_rgba_premultiplied(72, 199, 142, 70)))
                            .rounding(Radii::PILL)
                            .inner_margin(egui::Margin { left: 8.0, right: 8.0, top: 2.0, bottom: 2.0 })
                            .show(ui, |ui| {
                                ui.label(
                                    egui::RichText::new("HLE · No Sony BIOS")
                                        .color(Palette::SUCCESS)
                                        .size(FontSize::TINY),
                                );
                            });
                    });
                });
            });

        // ── Action toolbar ──────────────────────────────────────────────────
        TopBottomPanel::top("action_toolbar")
            .frame(
                egui::Frame::none()
                    .fill(Palette::BG_DARK)
                    .stroke(egui::Stroke::new(1.0_f32, Palette::BORDER))
                    .inner_margin(egui::Margin { left: 10.0, right: 10.0, top: 6.0, bottom: 6.0 }),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    if toolbar_btn(ui, icons::DISC, "Open", "Open ELF / SELF / PKG (Ctrl+O)", true).clicked() {
                        app.action_open_game();
                    }
                    if toolbar_btn(ui, icons::FOLDER_OPEN, "Add Folder", "Scan folder for PS4 games", true).clicked() {
                        app.action_add_game_folder();
                    }

                    ui.separator();

                    let has_selection = app.selected_game.is_some();
                    let running = app.is_running();
                    let paused = app.emu_state == EmuState::Paused;

                    if toolbar_accent_btn(
                        ui,
                        icons::PLAY,
                        "Play",
                        "Boot selected game (F5)",
                        !running && has_selection,
                    ).clicked() {
                        app.action_start();
                    }

                    let pause_label = if paused { "Resume" } else { "Pause" };
                    let pause_icon = if paused { icons::PLAY } else { icons::PAUSE };
                    if toolbar_btn(ui, pause_icon, pause_label, "Pause / Resume (F6)", running).clicked() {
                        app.action_pause_resume();
                    }

                    if toolbar_btn(ui, icons::STOP, "Stop", "Stop emulation (F7)", running).clicked() {
                        app.action_stop();
                    }

                    if toolbar_btn(ui, icons::RESTART, "Restart", "Restart game (F8)", running).clicked() {
                        app.action_restart();
                    }

                    ui.separator();

                    if toolbar_btn(ui, icons::SETTINGS, "Settings", "Emulator settings", true).clicked() {
                        app.show_settings = !app.show_settings;
                    }

                    let log_btn = egui::Button::new(
                        egui::RichText::new(format!("{} Logs", icons::LOG))
                            .color(if app.show_log_panel { Palette::TEXT_ACCENT } else { Palette::TEXT_SECONDARY })
                            .size(FontSize::SMALL),
                    )
                    .fill(if app.show_log_panel { Palette::BG_SELECTED } else { Palette::BG_WIDGET })
                    .rounding(Radii::SM);
                    if ui.add(log_btn).on_hover_text("Toggle System Log Panel").clicked() {
                        app.show_log_panel = !app.show_log_panel;
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.add(
                            egui::Slider::new(&mut app.card_size, 100.0..=220.0)
                                .show_value(false)
                                .step_by(10.0),
                        )
                        .on_hover_text("Grid card size");
                        ui.label(
                            egui::RichText::new("Zoom")
                                .color(Palette::TEXT_MUTED)
                                .size(FontSize::TINY),
                        );
                    });
                });
            });
    }

    fn menu_file(ui: &mut Ui, app: &mut super::app::Pc4App) {
        ui.menu_button("File", |ui| {
            ui.set_min_width(220.0);

            if ui.add(egui::Button::new(format!("{}  Open Game…", icons::DISC)).shortcut_text("Ctrl+O")).clicked() {
                app.action_open_game();
                ui.close_menu();
            }
            if ui.add(egui::Button::new(format!("{}  Add Game Folder…", icons::FOLDER_OPEN))).clicked() {
                app.action_add_game_folder();
                ui.close_menu();
            }

            ui.separator();

            ui.menu_button(format!("{}  Recent Games", icons::FOLDER), |ui| {
                if app.recent_games.is_empty() {
                    ui.label(egui::RichText::new("No recent games").color(Palette::TEXT_MUTED));
                } else {
                    for game in app.recent_games.clone().iter().take(10) {
                        if ui.button(game.as_str()).clicked() {
                            app.load_game_path(game.into());
                            ui.close_menu();
                        }
                    }
                    ui.separator();
                    if ui.button("Clear Recent").clicked() {
                        app.recent_games.clear();
                        ui.close_menu();
                    }
                }
            });

            ui.separator();

            if ui.add(egui::Button::new(format!("{}  Screenshot", icons::SCREENSHOT)).shortcut_text("F12")).clicked() {
                app.action_screenshot();
                ui.close_menu();
            }

            ui.separator();

            if ui.add(egui::Button::new(format!("{}  Exit", icons::CLOSE)).shortcut_text("Alt+F4")).clicked() {
                std::process::exit(0);
            }
        });
    }

    fn menu_emulation(ui: &mut Ui, app: &mut super::app::Pc4App) {
        ui.menu_button("Emulation", |ui| {
            ui.set_min_width(220.0);
            let running = app.is_running();

            if ui.add_enabled(!running && app.selected_game.is_some(), egui::Button::new(
                format!("{}  Start", icons::PLAY)
            ).shortcut_text("F5")).clicked() {
                app.action_start();
                ui.close_menu();
            }
            if ui.add_enabled(running, egui::Button::new(
                format!("{}  Pause / Resume", icons::PAUSE)
            ).shortcut_text("F6")).clicked() {
                app.action_pause_resume();
                ui.close_menu();
            }
            if ui.add_enabled(running, egui::Button::new(
                format!("{}  Stop", icons::STOP)
            ).shortcut_text("F7")).clicked() {
                app.action_stop();
                ui.close_menu();
            }
            if ui.add_enabled(running, egui::Button::new(
                format!("{}  Restart", icons::RESTART)
            ).shortcut_text("F8")).clicked() {
                app.action_restart();
                ui.close_menu();
            }

            ui.separator();

            if ui.button(format!("{}  Patches", icons::PATCH)).clicked() {
                app.show_patches = !app.show_patches;
                ui.close_menu();
            }
            if ui.button(format!("{}  Cheat Codes", icons::CHEAT)).clicked() {
                app.show_cheats = !app.show_cheats;
                ui.close_menu();
            }
        });
    }

    fn menu_view(ui: &mut Ui, app: &mut super::app::Pc4App) {
        ui.menu_button("View", |ui| {
            ui.set_min_width(210.0);

            if ui.add(egui::Button::new(
                format!("{}  Fullscreen", icons::FULLSCREEN)
            ).shortcut_text("F11")).clicked() {
                app.toggle_fullscreen(ui.ctx());
                ui.close_menu();
            }

            ui.separator();

            ui.label(egui::RichText::new("LIBRARY LAYOUT").color(Palette::TEXT_MUTED).small());
            ui.radio_value(&mut app.view_mode, ViewMode::Grid, format!("{}  Grid View", icons::GRID));
            ui.radio_value(&mut app.view_mode, ViewMode::List, format!("{}  List View", icons::LIST));

            ui.separator();

            ui.checkbox(&mut app.show_fps_overlay, format!("{}  FPS Overlay", icons::FPS));
            ui.checkbox(&mut app.show_log_panel,   format!("{}  Log Panel",   icons::LOG));
            ui.checkbox(&mut app.show_debug_info,  format!("{}  Debug Metrics", icons::CPU));
        });
    }

    fn menu_tools(ui: &mut Ui, app: &mut super::app::Pc4App) {
        ui.menu_button("Tools", |ui| {
            ui.set_min_width(210.0);

            if ui.button(format!("{}  Settings", icons::SETTINGS)).clicked() {
                app.show_settings = true;
                ui.close_menu();
            }

            ui.separator();

            if ui.button(format!("{}  System Log", icons::LOG)).clicked() {
                app.show_log_panel = true;
                ui.close_menu();
            }
            if ui.button(format!("{}  Shader Cache Info", icons::SHADER_CACHE)).clicked() {
                app.show_shader_cache = true;
                ui.close_menu();
            }

            ui.separator();

            if ui.button(format!("{}  Clear Shader Cache", icons::REFRESH)).clicked() {
                app.action_clear_shader_cache();
                ui.close_menu();
            }
        });
    }

    fn menu_help(ui: &mut Ui, app: &mut super::app::Pc4App) {
        ui.menu_button("Help", |ui| {
            ui.set_min_width(200.0);

            if ui.button(format!("{}  About Pc4…", icons::INFO)).clicked() {
                app.show_about = true;
                ui.close_menu();
            }
            if ui.button(format!("{}  Legal Notice", icons::INFO)).clicked() {
                app.show_about = true;
                ui.close_menu();
            }
        });
    }
}

fn toolbar_btn(ui: &mut Ui, icon: &str, label: &str, tooltip: &str, enabled: bool) -> egui::Response {
    let text = egui::RichText::new(format!("{} {}", icon, label))
        .size(FontSize::SMALL)
        .color(if enabled { Palette::TEXT_PRIMARY } else { Palette::TEXT_MUTED });
    ui.add_enabled(
        enabled,
        egui::Button::new(text).fill(Palette::BG_WIDGET).rounding(Radii::SM),
    )
    .on_hover_text(tooltip)
}

fn toolbar_accent_btn(ui: &mut Ui, icon: &str, label: &str, tooltip: &str, enabled: bool) -> egui::Response {
    let fill = if enabled { Palette::ACCENT } else { Palette::BG_WIDGET };
    let text_col = if enabled { Color32::WHITE } else { Palette::TEXT_MUTED };
    ui.add_enabled(
        enabled,
        egui::Button::new(egui::RichText::new(format!("{} {}", icon, label)).size(FontSize::SMALL).color(text_col))
            .fill(fill)
            .rounding(Radii::SM),
    )
    .on_hover_text(tooltip)
}
