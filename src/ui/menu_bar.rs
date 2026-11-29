//! Application header: brand, the two library actions, run controls and one
//! overflow menu. Everything else lives behind that menu so the first screen
//! stays calm.

use egui::{Context, Rect, TopBottomPanel, Ui, Vec2};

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
        TopBottomPanel::top("app_header")
            .exact_height(Metrics::TOOLBAR)
            .frame(
                egui::Frame::none()
                    .fill(Palette::BG_PANEL)
                    .inner_margin(egui::Margin {
                        left: 20.0,
                        right: 20.0,
                        top: 0.0,
                        bottom: 0.0,
                    }),
            )
            .show(ctx, |ui| {
                let rect = ui.max_rect();
                ui.painter().rect_filled(
                    Rect::from_min_size(
                        egui::pos2(rect.left(), rect.bottom() - 1.0),
                        Vec2::new(rect.width(), 1.0),
                    ),
                    egui::Rounding::ZERO,
                    Palette::BORDER,
                );

                ui.horizontal_centered(|ui| {
                    Self::brand(ui);
                    ui.add_space(Spacing::XL);
                    Self::rule(ui, 26.0);
                    ui.add_space(Spacing::LG);

                    if icons::button(ui, Some(Icon::Disc), "Open game", BtnKind::Accent, true)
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

                    if app.is_running() {
                        ui.add_space(Spacing::SM);
                        Self::rule(ui, 26.0);
                        ui.add_space(Spacing::SM);
                        Self::run_controls(ui, app);
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.menu_button("Menu", |ui| Self::overflow(ui, app));

                        ui.add_space(Spacing::XS);
                        if icons::icon_button(
                            ui,
                            Icon::Gear,
                            app.show_settings,
                            "Settings",
                        )
                        .clicked()
                        {
                            app.show_settings = !app.show_settings;
                        }
                        if icons::icon_button(
                            ui,
                            Icon::Terminal,
                            app.show_log_panel,
                            "System log",
                        )
                        .clicked()
                        {
                            app.show_log_panel = !app.show_log_panel;
                        }

                        ui.add_space(Spacing::MD);
                        Self::state_pill(ui, app);
                    });
                });
            });
    }

    fn brand(ui: &mut Ui) {
        let (mark_rect, _) = ui.allocate_exact_size(Vec2::splat(34.0), egui::Sense::hover());
        ui.painter().rect_filled(mark_rect, Radii::MD, Palette::ACCENT);
        icons::paint(
            ui.painter(),
            Rect::from_center_size(mark_rect.center(), Vec2::splat(19.0)),
            Icon::Disc,
            Palette::ON_ACCENT,
            1.5,
        );

        ui.add_space(Spacing::MD);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            ui.label(
                egui::RichText::new("Pc4")
                    .color(Palette::TEXT_PRIMARY)
                    .size(FontSize::LARGE)
                    .strong(),
            );
            ui.label(
                egui::RichText::new("PlayStation 4 emulator")
                    .color(Palette::TEXT_MUTED)
                    .size(FontSize::TINY),
            );
        });
    }

    fn state_pill(ui: &mut Ui, app: &Pc4App) {
        let (color, label) = match app.emu_state {
            EmuState::Idle => (Palette::TEXT_MUTED, "Ready"),
            EmuState::Running => (Palette::SUCCESS, "Running"),
            EmuState::Paused => (Palette::WARNING, "Paused"),
        };
        let text = match &app.running_game_title {
            Some(title) if app.emu_state != EmuState::Idle => {
                format!("{}  ·  {}", label, truncate(title, 28))
            }
            _ => label.to_string(),
        };

        let font = egui::FontId::proportional(FontSize::SMALL);
        let galley = ui.painter().layout_no_wrap(text, font, color);
        let (rect, _) = ui.allocate_exact_size(
            Vec2::new(galley.size().x + 30.0, 26.0),
            egui::Sense::hover(),
        );
        let painter = ui.painter();
        painter.rect_filled(rect, Radii::PILL, Palette::BG_WIDGET);
        painter.circle_filled(
            egui::pos2(rect.left() + 13.0, rect.center().y),
            3.5,
            color,
        );
        painter.galley(
            egui::pos2(rect.left() + 22.0, rect.center().y - galley.size().y / 2.0),
            galley,
            color,
        );
    }

    fn run_controls(ui: &mut Ui, app: &mut Pc4App) {
        let paused = app.emu_state == EmuState::Paused;
        if icons::button(
            ui,
            Some(if paused { Icon::Play } else { Icon::Pause }),
            if paused { "Resume" } else { "Pause" },
            BtnKind::Normal,
            true,
        )
        .on_hover_text("Pause or resume emulation  (F6)")
        .clicked()
        {
            app.action_pause_resume();
        }
        if icons::button(ui, Some(Icon::Stop), "Stop", BtnKind::Danger, true)
            .on_hover_text("Stop emulation  (F7)")
            .clicked()
        {
            app.action_stop();
        }
        if icons::icon_button(ui, Icon::Restart, false, "Restart the running title  (F8)")
            .clicked()
        {
            app.action_restart();
        }
    }

    fn rule(ui: &mut Ui, height: f32) {
        let (rect, _) = ui.allocate_exact_size(Vec2::new(1.0, height), egui::Sense::hover());
        ui.painter().rect_filled(rect, egui::Rounding::ZERO, Palette::BORDER);
        ui.add_space(Spacing::MD);
    }

    fn overflow(ui: &mut Ui, app: &mut Pc4App) {
        ui.set_min_width(248.0);

        if menu_item(ui, "Open game…", Some("Ctrl+O")) {
            app.action_open_game();
            ui.close_menu();
        }
        if menu_item(ui, "Add folder…", None) {
            app.action_add_game_folder();
            ui.close_menu();
        }

        ui.separator();
        ui.menu_button("Recent games", |ui| {
            if app.recent_games.is_empty() {
                ui.label(
                    egui::RichText::new("Nothing yet")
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
        if menu_item(ui, "Fullscreen", Some("F11")) {
            app.toggle_fullscreen(ui.ctx());
            ui.close_menu();
        }
        if menu_item(ui, "Save screenshot", Some("F12")) {
            app.action_screenshot();
            ui.close_menu();
        }

        ui.separator();
        ui.radio_value(&mut app.view_mode, ViewMode::Grid, "Grid view");
        ui.radio_value(&mut app.view_mode, ViewMode::List, "List view");
        ui.checkbox(&mut app.show_fps_overlay, "Performance overlay");
        ui.checkbox(&mut app.show_debug_info, "Detailed metrics");
        ui.checkbox(&mut app.show_log_panel, "System log");

        ui.separator();
        if menu_item(ui, "Patches…", None) {
            app.show_patches = true;
            ui.close_menu();
        }
        if menu_item(ui, "Cheat codes…", None) {
            app.show_cheats = true;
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

        ui.separator();
        if menu_item(ui, "Settings…", None) {
            app.show_settings = true;
            ui.close_menu();
        }
        if menu_item(ui, "About Pc4", None) {
            app.show_about = true;
            ui.close_menu();
        }

        ui.separator();
        if menu_item(ui, "Exit", Some("Alt+F4")) {
            std::process::exit(0);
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

fn truncate(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_string();
    }
    let mut out: String = text.chars().take(max.saturating_sub(1)).collect();
    out.push('…');
    out
}
