//! Application chrome: menu strip and primary action toolbar.

use egui::{Color32, Context, Rect, TopBottomPanel, Ui, Vec2};

use super::app::Pc4App;
use super::icons::{self, BtnKind, Icon};
use super::status_bar::EmuState;
use super::theme::{FontSize, Metrics, Palette, Radii, Spacing};

#[derive(PartialEq, Clone, Copy, serde::Serialize, serde::Deserialize)]
pub enum ViewMode {
    Grid,
    List,
}

pub struct MenuBar;

impl MenuBar {
    pub fn show(ctx: &Context, app: &mut Pc4App) {
        Self::menu_strip(ctx, app);
        Self::toolbar(ctx, app);
    }

    fn menu_strip(ctx: &Context, app: &mut Pc4App) {
        TopBottomPanel::top("menu_bar")
            .exact_height(Metrics::MENU_BAR)
            .frame(
                egui::Frame::none()
                    .fill(Palette::BG_DARK)
                    .inner_margin(egui::Margin {
                        left: 12.0,
                        right: 12.0,
                        top: 0.0,
                        bottom: 0.0,
                    }),
            )
            .show(ctx, |ui| {
                ui.horizontal_centered(|ui| {
                    Self::brand(ui);

                    ui.add_space(Spacing::SM);
                    ui.add(egui::Separator::default().vertical().spacing(Spacing::MD));
                    ui.add_space(Spacing::XS);

                    ui.menu_button("File", |ui| Self::menu_file(ui, app));
                    ui.menu_button("Emulation", |ui| Self::menu_emulation(ui, app));
                    ui.menu_button("View", |ui| Self::menu_view(ui, app));
                    ui.menu_button("Tools", |ui| Self::menu_tools(ui, app));
                    ui.menu_button("Help", |ui| Self::menu_help(ui, app));

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.add_space(Spacing::XS);
                        let (state_color, state_label) = match app.emu_state {
                            EmuState::Idle => (Palette::TEXT_MUTED, "Idle"),
                            EmuState::Running => (Palette::SUCCESS, "Running"),
                            EmuState::Paused => (Palette::WARNING, "Paused"),
                        };
                        ui.label(
                            egui::RichText::new(state_label)
                                .color(state_color)
                                .size(FontSize::SMALL),
                        );
                        let (dot_rect, _) =
                            ui.allocate_exact_size(Vec2::splat(8.0), egui::Sense::hover());
                        ui.painter()
                            .circle_filled(dot_rect.center(), 3.0, state_color);

                        ui.add_space(Spacing::MD);
                        ui.add(egui::Separator::default().vertical().spacing(Spacing::MD));
                        ui.add_space(Spacing::MD);

                        ui.label(
                            egui::RichText::new("No Sony firmware")
                                .color(Palette::TEXT_MUTED)
                                .size(FontSize::TINY),
                        );
                        let (shield_rect, _) =
                            ui.allocate_exact_size(Vec2::splat(13.0), egui::Sense::hover());
                        icons::paint(
                            ui.painter(),
                            shield_rect,
                            Icon::Shield,
                            Palette::TEXT_MUTED,
                            1.2,
                        );
                    });
                });
            });
    }

    fn brand(ui: &mut Ui) {
        let (mark_rect, _) = ui.allocate_exact_size(Vec2::splat(22.0), egui::Sense::hover());
        ui.painter()
            .rect_filled(mark_rect, Radii::SM, Palette::ACCENT);
        icons::paint(
            ui.painter(),
            Rect::from_center_size(mark_rect.center(), Vec2::splat(13.0)),
            Icon::Disc,
            Color32::WHITE,
            1.5,
        );

        ui.add_space(Spacing::XS);
        ui.label(
            egui::RichText::new("Pc4")
                .color(Palette::TEXT_PRIMARY)
                .size(FontSize::MEDIUM)
                .strong(),
        );
    }

    fn toolbar(ctx: &Context, app: &mut Pc4App) {
        TopBottomPanel::top("action_toolbar")
            .exact_height(Metrics::TOOLBAR)
            .frame(
                egui::Frame::none()
                    .fill(Palette::BG_PANEL)
                    .stroke(egui::Stroke::new(1.0_f32, Palette::BORDER_SUBTLE))
                    .inner_margin(egui::Margin {
                        left: 12.0,
                        right: 12.0,
                        top: 0.0,
                        bottom: 0.0,
                    }),
            )
            .show(ctx, |ui| {
                ui.horizontal_centered(|ui| {
                    if icons::button(ui, Some(Icon::Disc), "Open", BtnKind::Normal, true)
                        .on_hover_text("Open an ELF, SELF or PKG file  (Ctrl+O)")
                        .clicked()
                    {
                        app.action_open_game();
                    }
                    if icons::button(ui, Some(Icon::Folder), "Add folder", BtnKind::Normal, true)
                        .on_hover_text("Scan a folder for titles")
                        .clicked()
                    {
                        app.action_add_game_folder();
                    }

                    icons::separator(ui);

                    let running = app.is_running();
                    let paused = app.emu_state == EmuState::Paused;

                    if icons::button(
                        ui,
                        Some(Icon::Play),
                        "Play",
                        BtnKind::Accent,
                        !running && app.selected_game.is_some(),
                    )
                    .on_hover_text("Boot the selected title  (F5)")
                    .clicked()
                    {
                        app.action_start();
                    }
                    if icons::button(
                        ui,
                        Some(if paused { Icon::Play } else { Icon::Pause }),
                        if paused { "Resume" } else { "Pause" },
                        BtnKind::Normal,
                        running,
                    )
                    .on_hover_text("Pause or resume emulation  (F6)")
                    .clicked()
                    {
                        app.action_pause_resume();
                    }
                    if icons::button(ui, Some(Icon::Stop), "Stop", BtnKind::Normal, running)
                        .on_hover_text("Stop emulation  (F7)")
                        .clicked()
                    {
                        app.action_stop();
                    }
                    if icons::button(ui, Some(Icon::Restart), "", BtnKind::Normal, running)
                        .on_hover_text("Restart the running title  (F8)")
                        .clicked()
                    {
                        app.action_restart();
                    }

                    icons::separator(ui);

                    if icons::button(ui, Some(Icon::Gear), "Settings", BtnKind::Ghost, true)
                        .on_hover_text("Emulator settings")
                        .clicked()
                    {
                        app.show_settings = !app.show_settings;
                    }
                    if icons::button(
                        ui,
                        Some(Icon::Terminal),
                        "Logs",
                        if app.show_log_panel {
                            BtnKind::Normal
                        } else {
                            BtnKind::Ghost
                        },
                        true,
                    )
                    .on_hover_text("Toggle the system log")
                    .clicked()
                    {
                        app.show_log_panel = !app.show_log_panel;
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        for (label, size) in [("L", 190.0_f32), ("M", 156.0), ("S", 126.0)] {
                            let active = (app.card_size - size).abs() < 1.0;
                            let kind = if active {
                                BtnKind::Normal
                            } else {
                                BtnKind::Ghost
                            };
                            if icons::button(ui, None, label, kind, true)
                                .on_hover_text("Card size")
                                .clicked()
                            {
                                app.card_size = size;
                            }
                        }
                        ui.add_space(Spacing::XS);
                        ui.label(
                            egui::RichText::new("Grid size")
                                .color(Palette::TEXT_MUTED)
                                .size(FontSize::TINY),
                        );
                    });
                });
            });
    }

    fn menu_file(ui: &mut Ui, app: &mut Pc4App) {
        ui.set_min_width(230.0);

        if menu_item(ui, "Open game…", Some("Ctrl+O")) {
            app.action_open_game();
            ui.close_menu();
        }
        if menu_item(ui, "Add game folder…", None) {
            app.action_add_game_folder();
            ui.close_menu();
        }

        ui.separator();

        ui.menu_button("Recent games", |ui| {
            if app.recent_games.is_empty() {
                ui.label(
                    egui::RichText::new("No recent titles")
                        .color(Palette::TEXT_MUTED)
                        .size(FontSize::SMALL),
                );
            } else {
                for game in app.recent_games.clone().iter().take(10) {
                    if ui.button(game.as_str()).clicked() {
                        app.load_game_path(game.into());
                        ui.close_menu();
                    }
                }
                ui.separator();
                if menu_item(ui, "Clear list", None) {
                    app.recent_games.clear();
                    ui.close_menu();
                }
            }
        });

        ui.separator();

        if menu_item(ui, "Save screenshot", Some("F12")) {
            app.action_screenshot();
            ui.close_menu();
        }

        ui.separator();

        if menu_item(ui, "Exit", Some("Alt+F4")) {
            std::process::exit(0);
        }
    }

    fn menu_emulation(ui: &mut Ui, app: &mut Pc4App) {
        ui.set_min_width(230.0);
        let running = app.is_running();

        if ui
            .add_enabled(
                !running && app.selected_game.is_some(),
                egui::Button::new("Start").shortcut_text("F5"),
            )
            .clicked()
        {
            app.action_start();
            ui.close_menu();
        }
        if ui
            .add_enabled(
                running,
                egui::Button::new("Pause / Resume").shortcut_text("F6"),
            )
            .clicked()
        {
            app.action_pause_resume();
            ui.close_menu();
        }
        if ui
            .add_enabled(running, egui::Button::new("Stop").shortcut_text("F7"))
            .clicked()
        {
            app.action_stop();
            ui.close_menu();
        }
        if ui
            .add_enabled(running, egui::Button::new("Restart").shortcut_text("F8"))
            .clicked()
        {
            app.action_restart();
            ui.close_menu();
        }

        ui.separator();

        if menu_item(ui, "Patches…", None) {
            app.show_patches = !app.show_patches;
            ui.close_menu();
        }
        if menu_item(ui, "Cheat codes…", None) {
            app.show_cheats = !app.show_cheats;
            ui.close_menu();
        }
    }

    fn menu_view(ui: &mut Ui, app: &mut Pc4App) {
        ui.set_min_width(220.0);

        if menu_item(ui, "Fullscreen", Some("F11")) {
            app.toggle_fullscreen(ui.ctx());
            ui.close_menu();
        }

        ui.separator();
        ui.label(
            egui::RichText::new("Library layout")
                .color(Palette::TEXT_MUTED)
                .size(FontSize::TINY),
        );
        ui.radio_value(&mut app.view_mode, ViewMode::Grid, "Grid");
        ui.radio_value(&mut app.view_mode, ViewMode::List, "List");

        ui.separator();

        ui.checkbox(&mut app.show_fps_overlay, "Performance overlay");
        ui.checkbox(&mut app.show_debug_info, "Detailed metrics");
        ui.checkbox(&mut app.show_log_panel, "System log panel");
    }

    fn menu_tools(ui: &mut Ui, app: &mut Pc4App) {
        ui.set_min_width(220.0);

        if menu_item(ui, "Settings…", None) {
            app.show_settings = true;
            ui.close_menu();
        }

        ui.separator();

        if menu_item(ui, "System log", None) {
            app.show_log_panel = true;
            ui.close_menu();
        }
        if menu_item(ui, "Shader cache…", None) {
            app.show_shader_cache = true;
            ui.close_menu();
        }
        if menu_item(ui, "Clear shader cache", None) {
            app.action_clear_shader_cache();
            ui.close_menu();
        }
    }

    fn menu_help(ui: &mut Ui, app: &mut Pc4App) {
        ui.set_min_width(210.0);

        if menu_item(ui, "About Pc4", None) {
            app.show_about = true;
            ui.close_menu();
        }
        if menu_item(ui, "Legal notice", None) {
            app.show_about = true;
            ui.close_menu();
        }
    }
}

fn menu_item(ui: &mut Ui, label: &str, shortcut: Option<&str>) -> bool {
    let mut button = egui::Button::new(label);
    if let Some(shortcut) = shortcut {
        button = button.shortcut_text(shortcut);
    }
    ui.add(button).clicked()
}
