//! Game library: sidebar navigation, grid cards and a dense list view.

use egui::{Align2, Color32, Context, FontId, Rect, Response, Rounding, ScrollArea, Sense,
           SidePanel, Stroke, Ui, Vec2};

use super::app::Pc4App;
use super::icons::{self, Icon};
use super::menu_bar::ViewMode;
use super::theme::{mix, FontSize, Palette, Radii, Spacing};

#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct GameEntry {
    pub title: String,
    pub title_id: String,
    pub path: String,
    pub version: String,
    pub format: String,
    pub size_mb: u64,
    pub compat: CompatStatus,
    pub favorite: bool,
    pub play_time_secs: u64,
    pub last_played: Option<String>,
}

impl GameEntry {
    pub fn play_time_str(&self) -> String {
        let h = self.play_time_secs / 3600;
        let m = (self.play_time_secs % 3600) / 60;
        if h > 0 {
            format!("{}h {}m", h, m)
        } else if m > 0 {
            format!("{}m", m)
        } else {
            "—".to_string()
        }
    }

    pub fn size_str(&self) -> String {
        if self.size_mb >= 1024 {
            format!("{:.1} GB", self.size_mb as f64 / 1024.0)
        } else {
            format!("{} MB", self.size_mb)
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum CompatStatus {
    Perfect,
    Playable,
    Ingame,
    Intro,
    Nothing,
    Unknown,
}

impl CompatStatus {
    pub const ALL: [Self; 6] = [
        Self::Perfect,
        Self::Playable,
        Self::Ingame,
        Self::Intro,
        Self::Nothing,
        Self::Unknown,
    ];

    pub fn label(&self) -> &'static str {
        match self {
            Self::Perfect => "Perfect",
            Self::Playable => "Playable",
            Self::Ingame => "In-game",
            Self::Intro => "Intro",
            Self::Nothing => "Unplayable",
            Self::Unknown => "Unknown",
        }
    }

    pub fn color(&self) -> Color32 {
        match self {
            Self::Perfect => Palette::COMPAT_PERFECT,
            Self::Playable => Palette::COMPAT_PLAYABLE,
            Self::Ingame => Palette::COMPAT_INGAME,
            Self::Intro => Palette::COMPAT_INTRO,
            Self::Nothing => Palette::COMPAT_NOTHING,
            Self::Unknown => Palette::COMPAT_UNKNOWN,
        }
    }
}

enum CardAction {
    Select(String),
    Launch(String),
    ToggleFavorite(String),
    OpenProperties(String),
    OpenLocation(String),
    Remove(String),
}

pub struct GameLibrary;

impl GameLibrary {
    pub fn show(ctx: &Context, app: &mut Pc4App) {
        SidePanel::left("library_sidebar")
            .resizable(true)
            .min_width(200.0)
            .max_width(280.0)
            .default_width(232.0)
            .frame(
                egui::Frame::none()
                    .fill(Palette::BG_DARK)
                    .stroke(Stroke::new(1.0_f32, Palette::BORDER_SUBTLE))
                    .inner_margin(egui::Margin::same(Spacing::MD)),
            )
            .show(ctx, |ui| Self::sidebar(ui, app));

        let central = egui::CentralPanel::default()
            .frame(
                egui::Frame::none()
                    .fill(Palette::BG_DARK)
                    .inner_margin(egui::Margin {
                        left: Spacing::LG,
                        right: Spacing::LG,
                        top: Spacing::MD,
                        bottom: Spacing::MD,
                    }),
            )
            .show(ctx, |ui| {
                Self::header(ui, app);
                ui.add_space(Spacing::MD);
                match app.view_mode {
                    ViewMode::Grid => Self::grid_view(ui, app),
                    ViewMode::List => Self::list_view(ui, app),
                }
            });
        app.central_rect = central.response.rect;
    }

    fn sidebar(ui: &mut Ui, app: &mut Pc4App) {
        Self::search_field(ui, app);
        ui.add_space(Spacing::MD);

        let footer_space = 42.0;
        let list_height = (ui.available_height() - footer_space).max(120.0);

        ScrollArea::vertical()
            .auto_shrink([false, false])
            .max_height(list_height)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());

                super::theme::section_label(ui, "Collections");
                ui.add_space(Spacing::XS);

                let all = app.games.len();
                let favorites = app.games.iter().filter(|g| g.favorite).count();
                let recent = app.games.iter().filter(|g| g.last_played.is_some()).count();

                if nav_item(ui, Icon::Grid, "All games", all, app.sidebar_filter == SidebarFilter::All).clicked() {
                    app.sidebar_filter = SidebarFilter::All;
                }
                if nav_item(ui, Icon::Star, "Favorites", favorites, app.sidebar_filter == SidebarFilter::Favorites).clicked() {
                    app.sidebar_filter = SidebarFilter::Favorites;
                }
                if nav_item(ui, Icon::Clock, "Recently played", recent, app.sidebar_filter == SidebarFilter::Recent).clicked() {
                    app.sidebar_filter = SidebarFilter::Recent;
                }

                ui.add_space(Spacing::LG);
                super::theme::section_label(ui, "Compatibility");
                ui.add_space(Spacing::XS);

                for status in CompatStatus::ALL {
                    let count = app.games.iter().filter(|g| g.compat == status).count();
                    let active = app.compat_filter == Some(status);
                    if compat_item(ui, status, count, active).clicked() {
                        app.compat_filter = if active { None } else { Some(status) };
                    }
                }
            });

        ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
            if icons::button(ui, Some(Icon::Folder), "Add folder", icons::BtnKind::Normal, true)
                .on_hover_text("Scan a folder for PS4 titles")
                .clicked()
            {
                app.action_add_game_folder();
            }
        });
    }

    fn search_field(ui: &mut Ui, app: &mut Pc4App) {
        egui::Frame::none()
            .fill(Palette::BG_WIDGET)
            .stroke(Stroke::new(1.0_f32, Palette::BORDER))
            .rounding(Radii::SM)
            .inner_margin(egui::Margin {
                left: 9.0,
                right: 9.0,
                top: 4.0,
                bottom: 4.0,
            })
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let (rect, _) = ui.allocate_exact_size(Vec2::splat(13.0), Sense::hover());
                    icons::paint(ui.painter(), rect, Icon::Search, Palette::TEXT_MUTED, 1.3);
                    ui.add(
                        egui::TextEdit::singleline(&mut app.search_query)
                            .hint_text("Search titles")
                            .desired_width(f32::INFINITY)
                            .frame(false)
                            .font(FontId::proportional(FontSize::SMALL)),
                    );
                });
            });
    }
}

#[derive(PartialEq, Clone, Copy)]
pub enum SidebarFilter {
    All,
    Favorites,
    Recent,
}

/// Sidebar row with an icon, a label and a right-aligned count.
fn nav_item(ui: &mut Ui, icon: Icon, label: &str, count: usize, selected: bool) -> Response {
    let (rect, resp) = ui.allocate_exact_size(
        Vec2::new(ui.available_width(), 30.0),
        Sense::click(),
    );
    let hover = ui
        .ctx()
        .animate_bool_with_time(resp.id.with("hover"), resp.hovered(), 0.12);

    let painter = ui.painter();
    let bg = if selected {
        Palette::BG_SELECTED
    } else {
        mix(Color32::TRANSPARENT, Palette::BG_HOVER, hover)
    };
    if bg != Color32::TRANSPARENT {
        painter.rect_filled(rect, Radii::SM, bg);
    }
    if selected {
        let bar = Rect::from_min_size(
            egui::pos2(rect.left(), rect.top() + 7.0),
            Vec2::new(2.0, rect.height() - 14.0),
        );
        painter.rect_filled(bar, Rounding::same(1.0), Palette::ACCENT);
    }

    let icon_color = if selected {
        Palette::ACCENT_BRIGHT
    } else {
        Palette::TEXT_MUTED
    };
    icons::paint(
        painter,
        Rect::from_center_size(
            egui::pos2(rect.left() + 20.0, rect.center().y),
            Vec2::splat(14.0),
        ),
        icon,
        icon_color,
        1.4,
    );

    painter.text(
        egui::pos2(rect.left() + 36.0, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        FontId::proportional(FontSize::BODY - 0.5),
        if selected {
            Palette::TEXT_PRIMARY
        } else {
            Palette::TEXT_SECONDARY
        },
    );
    painter.text(
        egui::pos2(rect.right() - 8.0, rect.center().y),
        Align2::RIGHT_CENTER,
        count.to_string(),
        FontId::proportional(FontSize::TINY),
        Palette::TEXT_MUTED,
    );

    resp
}

/// Sidebar row for a compatibility tier, with a coloured marker.
fn compat_item(ui: &mut Ui, status: CompatStatus, count: usize, selected: bool) -> Response {
    let (rect, resp) = ui.allocate_exact_size(
        Vec2::new(ui.available_width(), 26.0),
        Sense::click(),
    );
    let hover = ui
        .ctx()
        .animate_bool_with_time(resp.id.with("hover"), resp.hovered(), 0.12);

    let painter = ui.painter();
    let bg = if selected {
        Palette::BG_SELECTED
    } else {
        mix(Color32::TRANSPARENT, Palette::BG_HOVER, hover)
    };
    if bg != Color32::TRANSPARENT {
        painter.rect_filled(rect, Radii::SM, bg);
    }

    painter.circle_filled(
        egui::pos2(rect.left() + 20.0, rect.center().y),
        3.5,
        status.color(),
    );
    painter.text(
        egui::pos2(rect.left() + 36.0, rect.center().y),
        Align2::LEFT_CENTER,
        status.label(),
        FontId::proportional(FontSize::BODY - 0.5),
        if selected {
            Palette::TEXT_PRIMARY
        } else {
            Palette::TEXT_SECONDARY
        },
    );
    painter.text(
        egui::pos2(rect.right() - 8.0, rect.center().y),
        Align2::RIGHT_CENTER,
        count.to_string(),
        FontId::proportional(FontSize::TINY),
        Palette::TEXT_MUTED,
    );

    resp
}

impl GameLibrary {
    fn header(ui: &mut Ui, app: &mut Pc4App) {
        ui.horizontal(|ui| {
            let title = match app.sidebar_filter {
                SidebarFilter::All => "All games",
                SidebarFilter::Favorites => "Favorites",
                SidebarFilter::Recent => "Recently played",
            };
            ui.label(
                egui::RichText::new(title)
                    .size(FontSize::LARGE)
                    .color(Palette::TEXT_PRIMARY)
                    .strong(),
            );
            ui.add_space(Spacing::XS);
            let visible = Self::filtered_games(app).len();
            ui.label(
                egui::RichText::new(format!(
                    "{} {}",
                    visible,
                    if visible == 1 { "title" } else { "titles" }
                ))
                .size(FontSize::SMALL)
                .color(Palette::TEXT_MUTED),
            );

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if icons::icon_button(ui, Icon::List, app.view_mode == ViewMode::List, "List view").clicked() {
                    app.view_mode = ViewMode::List;
                }
                if icons::icon_button(ui, Icon::Grid, app.view_mode == ViewMode::Grid, "Grid view").clicked() {
                    app.view_mode = ViewMode::Grid;
                }

                ui.add_space(Spacing::SM);
                egui::ComboBox::from_id_salt("sort_mode")
                    .selected_text(format!("Sort: {}", app.sort_mode.label()))
                    .width(150.0)
                    .show_ui(ui, |ui| {
                        for mode in SortMode::ALL {
                            ui.selectable_value(&mut app.sort_mode, mode, mode.label());
                        }
                    });

                if let Some(status) = app.compat_filter {
                    ui.add_space(Spacing::SM);
                    let (rect, resp) = ui.allocate_exact_size(
                        Vec2::new(84.0, 22.0),
                        Sense::click(),
                    );
                    let painter = ui.painter();
                    painter.rect_filled(rect, Radii::PILL, status.color().gamma_multiply(0.14));
                    painter.text(
                        egui::pos2(rect.left() + 10.0, rect.center().y),
                        Align2::LEFT_CENTER,
                        status.label(),
                        FontId::proportional(FontSize::TINY),
                        status.color(),
                    );
                    icons::paint(
                        painter,
                        Rect::from_center_size(
                            egui::pos2(rect.right() - 10.0, rect.center().y),
                            Vec2::splat(9.0),
                        ),
                        Icon::Close,
                        status.color(),
                        1.6,
                    );
                    if resp.on_hover_text("Clear filter").clicked() {
                        app.compat_filter = None;
                    }
                }
            });
        });
    }

    fn grid_view(ui: &mut Ui, app: &mut Pc4App) {
        let games = Self::filtered_games(app);
        if games.is_empty() {
            Self::empty_state(ui, app);
            return;
        }

        let card_w = app.card_size;
        let selected = app.selected_game.clone();
        let show_cover = app.settings.show_cover_art;
        let show_size = app.settings.show_file_size;
        let mut actions = Vec::new();

        ScrollArea::vertical()
            .auto_shrink([false, false])
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysVisible)
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing = Vec2::new(Spacing::MD, Spacing::MD);
                ui.horizontal_wrapped(|ui| {
                    for entry in &games {
                        Self::grid_card(
                            ui,
                            entry,
                            card_w,
                            selected.as_deref(),
                            show_cover,
                            show_size,
                            &mut actions,
                        );
                    }
                });
            });

        Self::apply_actions(app, actions);
    }

    fn grid_card(
        ui: &mut Ui,
        entry: &GameEntry,
        w: f32,
        selected_id: Option<&str>,
        show_cover: bool,
        show_size: bool,
        actions: &mut Vec<CardAction>,
    ) {
        let cover_h = (w * 0.9).round();
        let footer_h = 46.0;
        let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, cover_h + footer_h), Sense::click());

        if !ui.is_rect_visible(rect) {
            return;
        }

        let selected = selected_id == Some(entry.title_id.as_str());
        let hover = ui
            .ctx()
            .animate_bool_with_time(resp.id.with("hover"), resp.hovered(), 0.12);

        let painter = ui.painter();
        let bg = mix(Palette::BG_CARD, Palette::BG_WIDGET, hover);
        painter.rect_filled(rect, Radii::MD, bg);

        let border = if selected {
            Stroke::new(1.5_f32, Palette::ACCENT)
        } else {
            Stroke::new(1.0_f32, mix(Palette::BORDER, Palette::BORDER_BRIGHT, hover))
        };
        painter.rect_stroke(rect, Radii::MD, border);

        let cover = Rect::from_min_size(rect.min, Vec2::new(w, cover_h));
        let cover_bg = if show_cover {
            mix(Palette::BG_WIDGET, Palette::BG_HOVER, hover)
        } else {
            Palette::BG_CARD
        };
        painter.rect_filled(
            cover,
            Rounding {
                nw: 6.0,
                ne: 6.0,
                sw: 0.0,
                se: 0.0,
            },
            cover_bg,
        );

        if show_cover {
            icons::paint(
                painter,
                Rect::from_center_size(cover.center(), Vec2::splat(w * 0.26)),
                Icon::Disc,
                Palette::TEXT_MUTED.gamma_multiply(0.45),
                1.1,
            );
        }

        painter.text(
            egui::pos2(cover.left() + 9.0, cover.bottom() - 8.0),
            Align2::LEFT_BOTTOM,
            &entry.format,
            FontId::monospace(FontSize::TINY - 0.5),
            Palette::TEXT_MUTED,
        );

        painter.circle_filled(
            egui::pos2(cover.right() - 11.0, cover.top() + 11.0),
            3.5,
            entry.compat.color(),
        );

        if entry.favorite {
            icons::paint(
                painter,
                Rect::from_center_size(
                    egui::pos2(cover.left() + 14.0, cover.top() + 13.0),
                    Vec2::splat(13.0),
                ),
                Icon::Star,
                Palette::GOLD,
                1.2,
            );
        }

        if hover > 0.05 {
            let play_center = cover.center();
            let tint = Color32::from_rgba_unmultiplied(
                Palette::ACCENT.r(),
                Palette::ACCENT.g(),
                Palette::ACCENT.b(),
                (220.0 * hover) as u8,
            );
            painter.circle_filled(play_center, 17.0, tint);
            icons::paint(
                painter,
                Rect::from_center_size(play_center + Vec2::new(1.0, 0.0), Vec2::splat(15.0)),
                Icon::Play,
                Color32::WHITE,
                1.2,
            );
        }

        let title_y = cover.bottom() + 9.0;
        painter.text(
            egui::pos2(rect.left() + 10.0, title_y),
            Align2::LEFT_TOP,
            truncate(&entry.title, (w / 6.2) as usize),
            FontId::proportional(FontSize::BODY - 0.5),
            Palette::TEXT_PRIMARY,
        );

        let mut meta = entry.title_id.clone();
        if show_size {
            meta.push_str("  ·  ");
            meta.push_str(&entry.size_str());
        }
        painter.text(
            egui::pos2(rect.left() + 10.0, title_y + 19.0),
            Align2::LEFT_TOP,
            truncate(&meta, (w / 5.4) as usize),
            FontId::monospace(FontSize::TINY - 0.5),
            Palette::TEXT_MUTED,
        );

        if resp.clicked() {
            actions.push(CardAction::Select(entry.title_id.clone()));
        }
        if resp.double_clicked() {
            actions.push(CardAction::Launch(entry.path.clone()));
        }

        Self::context_menu(&resp, entry, actions);
    }


    const COL_STATUS: f32 = 108.0;
    const COL_TIME: f32 = 88.0;
    const COL_ID: f32 = 104.0;
    const COL_STAR: f32 = 26.0;

    fn list_view(ui: &mut Ui, app: &mut Pc4App) {
        let games = Self::filtered_games(app);
        if games.is_empty() {
            Self::empty_state(ui, app);
            return;
        }

        Self::list_header(ui);

        let selected = app.selected_game.clone();
        let mut actions = Vec::new();

        ScrollArea::vertical()
            .auto_shrink([false, false])
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysVisible)
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                for entry in &games {
                    Self::list_row(ui, entry, selected.as_deref(), &mut actions);
                }
            });

        Self::apply_actions(app, actions);
    }

    fn list_header(ui: &mut Ui) {
        let (rect, _) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), 22.0), Sense::hover());
        let painter = ui.painter();

        let right = rect.right() - 6.0;
        let x_star = right - Self::COL_STAR;
        let x_id = x_star - Self::COL_ID;
        let x_time = x_id - Self::COL_TIME;
        let x_status = x_time - Self::COL_STATUS;

        let font = FontId::proportional(FontSize::TINY);
        painter.text(
            egui::pos2(rect.left() + 48.0, rect.center().y),
            Align2::LEFT_CENTER,
            "Title",
            font.clone(),
            Palette::TEXT_MUTED,
        );
        painter.text(
            egui::pos2(x_status + 8.0, rect.center().y),
            Align2::LEFT_CENTER,
            "Compatibility",
            font.clone(),
            Palette::TEXT_MUTED,
        );
        painter.text(
            egui::pos2(x_id - 8.0, rect.center().y),
            Align2::RIGHT_CENTER,
            "Play time",
            font.clone(),
            Palette::TEXT_MUTED,
        );
        painter.text(
            egui::pos2(x_star - 8.0, rect.center().y),
            Align2::RIGHT_CENTER,
            "Title ID",
            font,
            Palette::TEXT_MUTED,
        );

        super::theme::hairline(ui);
    }

    fn list_row(
        ui: &mut Ui,
        entry: &GameEntry,
        selected_id: Option<&str>,
        actions: &mut Vec<CardAction>,
    ) {
        let (rect, resp) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), 48.0), Sense::click());

        let selected = selected_id == Some(entry.title_id.as_str());
        let hover = ui
            .ctx()
            .animate_bool_with_time(resp.id.with("hover"), resp.hovered(), 0.12);

        let painter = ui.painter();
        if selected {
            painter.rect_filled(rect, Rounding::ZERO, Palette::BG_SELECTED);
        } else if hover > 0.0 {
            painter.rect_filled(
                rect,
                Rounding::ZERO,
                mix(Palette::BG_DARK, Palette::BG_HOVER, hover * 0.7),
            );
        }
        painter.rect_filled(
            Rect::from_min_size(
                egui::pos2(rect.left(), rect.bottom() - 1.0),
                Vec2::new(rect.width(), 1.0),
            ),
            Rounding::ZERO,
            Palette::BORDER_SUBTLE,
        );

        let right = rect.right() - 6.0;
        let x_star = right - Self::COL_STAR;
        let x_id = x_star - Self::COL_ID;
        let x_time = x_id - Self::COL_TIME;
        let x_status = x_time - Self::COL_STATUS;

        let thumb = Rect::from_center_size(
            egui::pos2(rect.left() + 22.0, rect.center().y),
            Vec2::splat(32.0),
        );
        painter.rect_filled(thumb, Radii::SM, Palette::BG_WIDGET);
        icons::paint(
            painter,
            thumb.shrink(9.0),
            Icon::Disc,
            Palette::TEXT_MUTED,
            1.2,
        );

        let title_x = rect.left() + 48.0;
        let title_chars = (((x_status - title_x - 12.0) / 6.2).max(8.0)) as usize;
        painter.text(
            egui::pos2(title_x, rect.center().y - 8.0),
            Align2::LEFT_CENTER,
            truncate(&entry.title, title_chars),
            FontId::proportional(FontSize::BODY - 0.5),
            Palette::TEXT_PRIMARY,
        );
        painter.text(
            egui::pos2(title_x, rect.center().y + 9.0),
            Align2::LEFT_CENTER,
            truncate(&entry.path, title_chars + 6),
            FontId::monospace(FontSize::TINY - 0.5),
            Palette::TEXT_MUTED,
        );

        painter.circle_filled(
            egui::pos2(x_status + 12.0, rect.center().y),
            3.5,
            entry.compat.color(),
        );
        painter.text(
            egui::pos2(x_status + 22.0, rect.center().y),
            Align2::LEFT_CENTER,
            entry.compat.label(),
            FontId::proportional(FontSize::SMALL),
            entry.compat.color(),
        );

        painter.text(
            egui::pos2(x_id - 8.0, rect.center().y),
            Align2::RIGHT_CENTER,
            entry.play_time_str(),
            FontId::proportional(FontSize::SMALL),
            Palette::TEXT_SECONDARY,
        );
        painter.text(
            egui::pos2(x_star - 8.0, rect.center().y),
            Align2::RIGHT_CENTER,
            &entry.title_id,
            FontId::monospace(FontSize::TINY),
            Palette::TEXT_MUTED,
        );

        if entry.favorite {
            icons::paint(
                painter,
                Rect::from_center_size(
                    egui::pos2(x_star + 13.0, rect.center().y),
                    Vec2::splat(12.0),
                ),
                Icon::Star,
                Palette::GOLD,
                1.1,
            );
        }

        if resp.clicked() {
            actions.push(CardAction::Select(entry.title_id.clone()));
        }
        if resp.double_clicked() {
            actions.push(CardAction::Launch(entry.path.clone()));
        }

        Self::context_menu(&resp, entry, actions);
    }

    fn context_menu(resp: &Response, entry: &GameEntry, actions: &mut Vec<CardAction>) {
        resp.context_menu(|ui| {
            ui.set_min_width(200.0);

            if ui.button("Launch").clicked() {
                actions.push(CardAction::Launch(entry.path.clone()));
                ui.close_menu();
            }
            ui.separator();
            let favorite = if entry.favorite {
                "Remove from favorites"
            } else {
                "Add to favorites"
            };
            if ui.button(favorite).clicked() {
                actions.push(CardAction::ToggleFavorite(entry.title_id.clone()));
                ui.close_menu();
            }
            if ui.button("Open file location").clicked() {
                actions.push(CardAction::OpenLocation(entry.path.clone()));
                ui.close_menu();
            }
            ui.separator();
            if ui.button("Properties…").clicked() {
                actions.push(CardAction::OpenProperties(entry.title_id.clone()));
                ui.close_menu();
            }
            if ui.button("Remove from library").clicked() {
                actions.push(CardAction::Remove(entry.title_id.clone()));
                ui.close_menu();
            }
        });
    }

    fn apply_actions(app: &mut Pc4App, actions: Vec<CardAction>) {
        for action in actions {
            match action {
                CardAction::Select(id) => app.selected_game = Some(id),
                CardAction::Launch(path) => app.action_launch_game(&path),
                CardAction::ToggleFavorite(id) => {
                    if let Some(game) = app.games.iter_mut().find(|g| g.title_id == id) {
                        game.favorite = !game.favorite;
                    }
                }
                CardAction::OpenProperties(id) => app.properties_game_id = Some(id),
                CardAction::OpenLocation(path) => app.action_open_file_location(&path),
                CardAction::Remove(id) => {
                    app.games.retain(|g| g.title_id != id);
                    if app.selected_game.as_deref() == Some(id.as_str()) {
                        app.selected_game = None;
                    }
                }
            }
        }
    }

    fn empty_state(ui: &mut Ui, app: &mut Pc4App) {
        ui.allocate_ui_with_layout(
            Vec2::new(ui.available_width(), ui.available_height()),
            egui::Layout::top_down(egui::Align::Center),
            |ui| {
                ui.add_space(ui.available_height() * 0.28);

                let (rect, _) = ui.allocate_exact_size(Vec2::splat(46.0), Sense::hover());
                icons::paint(
                    ui.painter(),
                    rect,
                    Icon::Disc,
                    Palette::TEXT_MUTED.gamma_multiply(0.7),
                    1.0,
                );

                ui.add_space(Spacing::MD);
                ui.label(
                    egui::RichText::new("Nothing in the library yet")
                        .size(FontSize::LARGE)
                        .color(Palette::TEXT_PRIMARY),
                );
                ui.add_space(Spacing::XS);
                ui.label(
                    egui::RichText::new(
                        "Add a homebrew ELF, SELF or PKG file, or scan a folder of your own dumps.",
                    )
                    .size(FontSize::BODY - 0.5)
                    .color(Palette::TEXT_SECONDARY),
                );

                ui.add_space(Spacing::XL);
                ui.horizontal(|ui| {
                    let total = 300.0;
                    ui.add_space((ui.available_width() - total).max(0.0) / 2.0);
                    if icons::button(ui, Some(Icon::Disc), "Open game", icons::BtnKind::Accent, true)
                        .clicked()
                    {
                        app.action_open_game();
                    }
                    ui.add_space(Spacing::SM);
                    if icons::button(ui, Some(Icon::Folder), "Add folder", icons::BtnKind::Normal, true)
                        .clicked()
                    {
                        app.action_add_game_folder();
                    }
                });
            },
        );
    }

    fn filtered_games(app: &Pc4App) -> Vec<GameEntry> {
        let query = app.search_query.trim().to_lowercase();
        let mut games: Vec<GameEntry> = app
            .games
            .iter()
            .filter(|game| {
                if !query.is_empty()
                    && !game.title.to_lowercase().contains(&query)
                    && !game.title_id.to_lowercase().contains(&query)
                {
                    return false;
                }
                if let Some(status) = app.compat_filter {
                    if game.compat != status {
                        return false;
                    }
                }
                match app.sidebar_filter {
                    SidebarFilter::All => true,
                    SidebarFilter::Favorites => game.favorite,
                    SidebarFilter::Recent => game.last_played.is_some(),
                }
            })
            .cloned()
            .collect();

        match app.sort_mode {
            SortMode::Title => games.sort_by(|a, b| a.title.to_lowercase().cmp(&b.title.to_lowercase())),
            SortMode::TitleId => games.sort_by(|a, b| a.title_id.cmp(&b.title_id)),
            SortMode::PlayTime => games.sort_by(|a, b| b.play_time_secs.cmp(&a.play_time_secs)),
            SortMode::Recent => games.sort_by(|a, b| b.last_played.cmp(&a.last_played)),
        }
        games
    }
}

#[derive(PartialEq, Clone, Copy, serde::Serialize, serde::Deserialize)]
pub enum SortMode {
    Title,
    TitleId,
    PlayTime,
    Recent,
}

impl SortMode {
    const ALL: [Self; 4] = [Self::Title, Self::TitleId, Self::PlayTime, Self::Recent];

    pub fn label(&self) -> &'static str {
        match self {
            Self::Title => "Title",
            Self::TitleId => "Title ID",
            Self::PlayTime => "Play time",
            Self::Recent => "Last played",
        }
    }
}

fn truncate(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_string();
    }
    let mut out: String = text.chars().take(max.saturating_sub(1)).collect();
    out.push('…');
    out
}

