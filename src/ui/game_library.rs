//! Game library: an espresso rail for navigation and a warm paper canvas with
//! cover cards or a dense list. One primary action per screen.

use egui::{Align2, Color32, Context, FontId, Rect, Response, Rounding, ScrollArea, Sense,
           SidePanel, Stroke, Ui, Vec2};

use super::app::Pc4App;
use super::icons::{self, Icon};
use super::menu_bar::ViewMode;
use super::theme::{self, mix, FontSize, Metrics, Palette, Radii, Spacing};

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

/// Card widths offered by the size control.
const CARD_SIZES: [(f32, &str); 3] = [(132.0, "S"), (168.0, "M"), (210.0, "L")];

pub struct GameLibrary;

impl GameLibrary {
    pub fn show(ctx: &Context, app: &mut Pc4App) {
        SidePanel::left("library_rail")
            .resizable(false)
            .exact_width(Metrics::RAIL)
            .frame(
                egui::Frame::none()
                    .fill(Palette::RAIL_BG)
                    .inner_margin(egui::Margin {
                        left: 14.0,
                        right: 14.0,
                        top: 16.0,
                        bottom: 14.0,
                    }),
            )
            .show(ctx, |ui| Self::rail(ui, app));

        let central = egui::CentralPanel::default()
            .frame(
                egui::Frame::none()
                    .fill(Palette::BG_DARK)
                    .inner_margin(egui::Margin {
                        left: 28.0,
                        right: 28.0,
                        top: 22.0,
                        bottom: 16.0,
                    }),
            )
            .show(ctx, |ui| {
                Self::page_header(ui, app);
                ui.add_space(Spacing::LG);
                match app.view_mode {
                    ViewMode::Grid => Self::grid_view(ui, app),
                    ViewMode::List => Self::list_view(ui, app),
                }
            });
        app.central_rect = central.response.rect;
    }

    fn rail(ui: &mut Ui, app: &mut Pc4App) {
        Self::search_field(ui, app);
        ui.add_space(Spacing::LG);

        let footer = 64.0;
        let list_height = (ui.available_height() - footer).max(140.0);

        ScrollArea::vertical()
            .auto_shrink([false, false])
            .max_height(list_height)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());

                theme::section_label_on(ui, "Library", Palette::RAIL_MUTED);
                ui.add_space(Spacing::XS);

                let all = app.games.len();
                let favorites = app.games.iter().filter(|g| g.favorite).count();
                let recent = app.games.iter().filter(|g| g.last_played.is_some()).count();

                for (icon, label, count, filter) in [
                    (Icon::Grid, "All games", all, SidebarFilter::All),
                    (Icon::Star, "Favorites", favorites, SidebarFilter::Favorites),
                    (Icon::Clock, "Recently played", recent, SidebarFilter::Recent),
                ] {
                    let selected = app.sidebar_filter == filter;
                    if rail_item(ui, icon, label, count, selected).clicked() {
                        app.sidebar_filter = filter;
                    }
                }

                ui.add_space(Spacing::LG);
                theme::section_label_on(ui, "Compatibility", Palette::RAIL_MUTED);
                ui.add_space(Spacing::XS);

                for status in CompatStatus::ALL {
                    let count = app.games.iter().filter(|g| g.compat == status).count();
                    let active = app.compat_filter == Some(status);
                    if rail_compat(ui, status, count, active).clicked() {
                        app.compat_filter = if active { None } else { Some(status) };
                    }
                }
            });

        ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
            if let Some(dir) = non_empty(&app.settings.game_dir) {
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(truncate(dir, 30))
                            .size(FontSize::TINY)
                            .color(Palette::RAIL_MUTED),
                    )
                    .truncate(),
                )
                .on_hover_text(dir);
                ui.add_space(Spacing::SM);
            }
            if rail_button(ui, Icon::Folder, "Add folder").clicked() {
                app.action_add_game_folder();
            }
        });
    }

    fn search_field(ui: &mut Ui, app: &mut Pc4App) {
        egui::Frame::none()
            .fill(Palette::RAIL_HOVER)
            .rounding(Radii::MD)
            .inner_margin(egui::Margin {
                left: 10.0,
                right: 8.0,
                top: 6.0,
                bottom: 6.0,
            })
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let (rect, _) = ui.allocate_exact_size(Vec2::splat(14.0), Sense::hover());
                    icons::paint(ui.painter(), rect, Icon::Search, Palette::RAIL_MUTED, 1.3);
                    ui.add(
                        egui::TextEdit::singleline(&mut app.search_query)
                            .hint_text(
                                egui::RichText::new("Search titles").color(Palette::RAIL_MUTED),
                            )
                            .text_color(Palette::RAIL_TEXT)
                            .desired_width(f32::INFINITY)
                            .frame(false)
                            .font(FontId::proportional(FontSize::SMALL)),
                    );
                    if !app.search_query.is_empty() {
                        let (rect, resp) =
                            ui.allocate_exact_size(Vec2::splat(16.0), Sense::click());
                        icons::paint(
                            ui.painter(),
                            rect.shrink(3.0),
                            Icon::Close,
                            Palette::RAIL_MUTED,
                            1.6,
                        );
                        if resp.clicked() {
                            app.search_query.clear();
                        }
                    }
                });
            });
    }

    fn page_header(ui: &mut Ui, app: &mut Pc4App) {
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                ui.label(
                    egui::RichText::new(match app.sidebar_filter {
                        SidebarFilter::All => "All games",
                        SidebarFilter::Favorites => "Favorites",
                        SidebarFilter::Recent => "Recently played",
                    })
                    .size(FontSize::TITLE)
                    .strong()
                    .color(Palette::TEXT_PRIMARY),
                );

                let visible = Self::filtered_games(app);
                let total_mb: u64 = visible.iter().map(|g| g.size_mb).sum();
                let mut summary = format!(
                    "{} {}",
                    visible.len(),
                    if visible.len() == 1 { "title" } else { "titles" }
                );
                if total_mb > 0 {
                    summary.push_str(&format!("  ·  {:.0} GB on disk", total_mb as f64 / 1024.0));
                }
                if !app.search_query.trim().is_empty() {
                    summary.push_str(&format!("  ·  matching “{}”", app.search_query.trim()));
                }
                ui.label(
                    egui::RichText::new(summary)
                        .size(FontSize::SMALL)
                        .color(Palette::TEXT_MUTED),
                );
            });

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if let Some(status) = app.compat_filter {
                    if chip(ui, status.label(), true).on_hover_text("Clear filter").clicked() {
                        app.compat_filter = None;
                    }
                    ui.add_space(Spacing::SM);
                }

                for (size, label) in CARD_SIZES.iter().rev() {
                    let active = (app.card_size - size).abs() < 1.0;
                    if chip(ui, label, active).on_hover_text("Cover size").clicked() {
                        app.card_size = *size;
                    }
                }
                ui.add_space(Spacing::MD);

                if icons::icon_button(ui, Icon::List, app.view_mode == ViewMode::List, "List")
                    .clicked()
                {
                    app.view_mode = ViewMode::List;
                }
                if icons::icon_button(ui, Icon::Grid, app.view_mode == ViewMode::Grid, "Grid")
                    .clicked()
                {
                    app.view_mode = ViewMode::Grid;
                }

                ui.add_space(Spacing::MD);
                egui::ComboBox::from_id_salt("sort_mode")
                    .selected_text(app.sort_mode.label())
                    .width(124.0)
                    .show_ui(ui, |ui| {
                        for mode in SortMode::ALL {
                            ui.selectable_value(&mut app.sort_mode, mode, mode.label());
                        }
                    });
                ui.label(
                    egui::RichText::new("Sort")
                        .size(FontSize::TINY)
                        .color(Palette::TEXT_MUTED),
                );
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
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded)
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing = Vec2::new(Spacing::LG, Spacing::LG);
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
        let cover_h = (w * 0.72).round();
        let footer_h = 58.0;
        let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, cover_h + footer_h), Sense::click());

        if !ui.is_rect_visible(rect) {
            return;
        }

        let selected = selected_id == Some(entry.title_id.as_str());
        let hover = ui
            .ctx()
            .animate_bool_with_time(resp.id.with("hover"), resp.hovered(), 0.12);

        let painter = ui.painter();
        painter.rect_filled(rect, Radii::LG, mix(Palette::BG_CARD, Palette::BG_PANEL, hover));

        let cover = Rect::from_min_size(rect.min, Vec2::new(w, cover_h));
        if show_cover {
            paint_cover(painter, cover, &entry.title);
        } else {
            painter.rect_filled(
                cover,
                Rounding { nw: 12.0, ne: 12.0, sw: 0.0, se: 0.0 },
                Palette::BG_WIDGET,
            );
        }

        // Format chip, top left.
        let chip_galley = painter.layout_no_wrap(
            entry.format.to_uppercase(),
            FontId::monospace(FontSize::TINY),
            Palette::TEXT_SECONDARY,
        );
        let chip_rect = Rect::from_min_size(
            egui::pos2(cover.left() + 10.0, cover.top() + 10.0),
            Vec2::new(chip_galley.size().x + 12.0, 18.0),
        );
        painter.rect_filled(
            chip_rect,
            Radii::PILL,
            Color32::from_rgba_unmultiplied(255, 250, 242, 214),
        );
        painter.galley(
            egui::pos2(chip_rect.left() + 6.0, chip_rect.center().y - chip_galley.size().y / 2.0),
            chip_galley,
            Palette::TEXT_SECONDARY,
        );

        // Compatibility marker, top right.
        painter.circle_filled(
            egui::pos2(cover.right() - 16.0, cover.top() + 19.0),
            7.0,
            Color32::from_rgba_unmultiplied(255, 250, 242, 214),
        );
        painter.circle_filled(
            egui::pos2(cover.right() - 16.0, cover.top() + 19.0),
            3.6,
            entry.compat.color(),
        );

        if entry.favorite {
            icons::paint(
                painter,
                Rect::from_center_size(
                    egui::pos2(cover.right() - 16.0, cover.bottom() - 16.0),
                    Vec2::splat(14.0),
                ),
                Icon::Star,
                Palette::GOLD,
                1.2,
            );
        }

        if hover > 0.05 {
            let center = cover.center();
            painter.circle_filled(
                center,
                20.0 * (0.85 + 0.15 * hover),
                Palette::ACCENT.gamma_multiply(0.92 * hover),
            );
            icons::paint(
                painter,
                Rect::from_center_size(center + Vec2::new(1.0, 0.0), Vec2::splat(16.0)),
                Icon::Play,
                Palette::ON_ACCENT.gamma_multiply(hover),
                1.2,
            );
        }

        // Footer: title, metadata, play button.
        let title_x = rect.left() + 12.0;
        painter.text(
            egui::pos2(title_x, cover.bottom() + 12.0),
            Align2::LEFT_TOP,
            truncate(&entry.title, ((w - 44.0) / 6.6).max(8.0) as usize),
            FontId::proportional(FontSize::BODY),
            Palette::TEXT_PRIMARY,
        );

        let mut meta = entry.format.clone();
        if show_size {
            meta.push_str("  ·  ");
            meta.push_str(&entry.size_str());
        }
        painter.text(
            egui::pos2(title_x, cover.bottom() + 32.0),
            Align2::LEFT_TOP,
            truncate(&meta, ((w - 24.0) / 5.6).max(8.0) as usize),
            FontId::monospace(FontSize::TINY),
            Palette::TEXT_MUTED,
        );

        let play_center = egui::pos2(rect.right() - 22.0, cover.bottom() + 29.0);
        let play_rect = Rect::from_center_size(play_center, Vec2::splat(28.0));
        let play_hover = ui
            .ctx()
            .animate_bool_with_time(resp.id.with("play"), hover > 0.5, 0.1);
        painter.circle_filled(
            play_center,
            14.0,
            mix(Palette::BG_WIDGET, Palette::ACCENT, play_hover),
        );
        icons::paint(
            painter,
            Rect::from_center_size(play_center + Vec2::new(1.0, 0.0), Vec2::splat(12.0)),
            Icon::Play,
            mix(Palette::TEXT_SECONDARY, Palette::ON_ACCENT, play_hover),
            1.1,
        );

        let border = if selected {
            Stroke::new(2.0_f32, Palette::ACCENT)
        } else {
            Stroke::new(1.0_f32, mix(Palette::BORDER, Palette::BORDER_BRIGHT, hover))
        };
        painter.rect_stroke(rect, Radii::LG, border);

        let play_resp = ui.interact(play_rect, resp.id.with("play_button"), Sense::click());
        let play_clicked = play_resp.on_hover_text("Play").clicked();
        if play_clicked || resp.double_clicked() {
            actions.push(CardAction::Launch(entry.path.clone()));
        } else if resp.clicked() {
            actions.push(CardAction::Select(entry.title_id.clone()));
        }

        Self::context_menu(&resp, entry, actions);
    }

    const COL_STATUS: f32 = 120.0;
    const COL_TIME: f32 = 92.0;
    const COL_ID: f32 = 104.0;
    const COL_PLAY: f32 = 40.0;
    const COL_STAR: f32 = 28.0;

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
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded)
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                for entry in &games {
                    Self::list_row(ui, entry, selected.as_deref(), &mut actions);
                }
            });

        Self::apply_actions(app, actions);
    }

    /// Right-to-left column edges, shared by the header and the rows.
    fn list_columns(rect: Rect) -> (f32, f32, f32, f32, f32) {
        let right = rect.right() - 4.0;
        let star = right - Self::COL_STAR;
        let play = star - Self::COL_PLAY;
        let id = play - Self::COL_ID;
        let time = id - Self::COL_TIME;
        let status = time - Self::COL_STATUS;
        (status, time, id, play, star)
    }

    fn list_header(ui: &mut Ui) {
        let (rect, _) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), 26.0), Sense::hover());
        let (x_status, x_time, x_id, _, _) = Self::list_columns(rect);
        let font = FontId::proportional(FontSize::TINY);
        let painter = ui.painter();

        for (x, align, text) in [
            (rect.left() + 60.0, Align2::LEFT_CENTER, "TITLE"),
            (x_status, Align2::LEFT_CENTER, "COMPAT."),
            (x_id - 10.0, Align2::RIGHT_CENTER, "PLAY TIME"),
            (x_time - 10.0, Align2::RIGHT_CENTER, "TITLE ID"),
        ] {
            painter.text(
                egui::pos2(x, rect.center().y),
                align,
                text,
                font.clone(),
                Palette::TEXT_MUTED,
            );
        }

        theme::hairline(ui);
    }

    fn list_row(
        ui: &mut Ui,
        entry: &GameEntry,
        selected_id: Option<&str>,
        actions: &mut Vec<CardAction>,
    ) {
        let (rect, resp) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), 56.0), Sense::click());

        let selected = selected_id == Some(entry.title_id.as_str());
        let hover = ui
            .ctx()
            .animate_bool_with_time(resp.id.with("hover"), resp.hovered(), 0.12);

        let painter = ui.painter();
        if selected {
            painter.rect_filled(rect, Radii::SM, Palette::BG_SELECTED);
            painter.rect_filled(
                Rect::from_min_size(rect.min, Vec2::new(3.0, rect.height())),
                Rounding::ZERO,
                Palette::ACCENT,
            );
        } else if hover > 0.0 {
            painter.rect_filled(rect, Radii::SM, mix(Palette::BG_DARK, Palette::BG_PANEL, hover));
        }
        painter.rect_filled(
            Rect::from_min_size(
                egui::pos2(rect.left(), rect.bottom() - 1.0),
                Vec2::new(rect.width(), 1.0),
            ),
            Rounding::ZERO,
            Palette::BORDER_SUBTLE,
        );

        let (x_status, x_time, x_id, x_play, x_star) = Self::list_columns(rect);

        let thumb = Rect::from_min_size(
            egui::pos2(rect.left() + 12.0, rect.center().y - 18.0),
            Vec2::splat(36.0),
        );
        paint_cover(painter, thumb, &entry.title);

        let title_x = rect.left() + 60.0;
        let title_chars = (((x_status - title_x - 16.0) / 6.6).max(8.0)) as usize;
        painter.text(
            egui::pos2(title_x, rect.center().y - 8.0),
            Align2::LEFT_CENTER,
            truncate(&entry.title, title_chars),
            FontId::proportional(FontSize::BODY),
            Palette::TEXT_PRIMARY,
        );
        painter.text(
            egui::pos2(title_x, rect.center().y + 10.0),
            Align2::LEFT_CENTER,
            truncate(&entry.path, title_chars + 8),
            FontId::monospace(FontSize::TINY),
            Palette::TEXT_MUTED,
        );

        // Compatibility as a soft pill: readable without shouting.
        let galley = painter.layout_no_wrap(
            entry.compat.label().to_string(),
            FontId::proportional(FontSize::TINY),
            entry.compat.color(),
        );
        let pill = Rect::from_min_size(
            egui::pos2(x_status, rect.center().y - 9.0),
            Vec2::new(galley.size().x + 16.0, 18.0),
        );
        painter.rect_filled(pill, Radii::PILL, entry.compat.color().gamma_multiply(0.10));
        painter.circle_filled(
            egui::pos2(pill.left() + 8.0, pill.center().y),
            3.0,
            entry.compat.color(),
        );
        painter.galley(
            egui::pos2(pill.left() + 15.0, pill.center().y - galley.size().y / 2.0),
            galley,
            entry.compat.color(),
        );

        painter.text(
            egui::pos2(x_id - 10.0, rect.center().y),
            Align2::RIGHT_CENTER,
            entry.play_time_str(),
            FontId::proportional(FontSize::SMALL),
            Palette::TEXT_SECONDARY,
        );
        painter.text(
            egui::pos2(x_time - 10.0, rect.center().y),
            Align2::RIGHT_CENTER,
            &entry.title_id,
            FontId::monospace(FontSize::TINY),
            Palette::TEXT_MUTED,
        );

        let play_center = egui::pos2(x_play + 12.0, rect.center().y);
        painter.circle_filled(play_center, 13.0, Palette::BG_WIDGET);
        icons::paint(
            painter,
            Rect::from_center_size(play_center + Vec2::new(1.0, 0.0), Vec2::splat(11.0)),
            Icon::Play,
            Palette::TEXT_SECONDARY,
            1.1,
        );

        if entry.favorite {
            icons::paint(
                painter,
                Rect::from_center_size(
                    egui::pos2(x_star + 12.0, rect.center().y),
                    Vec2::splat(13.0),
                ),
                Icon::Star,
                Palette::GOLD,
                1.1,
            );
        }

        let play_resp = ui.interact(
            Rect::from_center_size(play_center, Vec2::splat(28.0)),
            resp.id.with("play_button"),
            Sense::click(),
        );
        let play_clicked = play_resp.on_hover_text("Play").clicked();
        if play_clicked || resp.double_clicked() {
            actions.push(CardAction::Launch(entry.path.clone()));
        } else if resp.clicked() {
            actions.push(CardAction::Select(entry.title_id.clone()));
        }

        Self::context_menu(&resp, entry, actions);
    }

    fn context_menu(resp: &Response, entry: &GameEntry, actions: &mut Vec<CardAction>) {
        resp.context_menu(|ui| {
            ui.set_min_width(210.0);

            if ui.button("Play").clicked() {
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
            if ui.button("Show in folder").clicked() {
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
                ui.add_space((ui.available_height() * 0.22).max(24.0));

                let (rect, _) = ui.allocate_exact_size(Vec2::splat(104.0), Sense::hover());
                ui.painter().circle_filled(rect.center(), 52.0, Palette::ACCENT_DIM);
                ui.painter().circle_stroke(
                    rect.center(),
                    52.0,
                    Stroke::new(1.0_f32, Palette::ACCENT.gamma_multiply(0.35)),
                );
                icons::paint(
                    ui.painter(),
                    Rect::from_center_size(rect.center(), Vec2::splat(44.0)),
                    Icon::Disc,
                    Palette::ACCENT,
                    1.2,
                );

                ui.add_space(Spacing::XL);
                ui.label(
                    egui::RichText::new("Your library is empty")
                        .size(FontSize::TITLE - 4.0)
                        .strong()
                        .color(Palette::TEXT_PRIMARY),
                );
                ui.add_space(Spacing::XS);
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(
                            "Add a homebrew ELF, SELF or PKG, or point Pc4 at the folder \
                             where your dumps live.",
                        )
                        .size(FontSize::BODY)
                        .color(Palette::TEXT_SECONDARY),
                    )
                    .wrap(),
                );

                ui.add_space(Spacing::XL);
                ui.horizontal(|ui| {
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

                ui.add_space(Spacing::LG);
                ui.label(
                    egui::RichText::new("Homebrew only. Pc4 never needs Sony firmware.")
                        .size(FontSize::TINY)
                        .color(Palette::TEXT_MUTED),
                );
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
            SortMode::Title => games.sort_by_key(|game| game.title.to_lowercase()),
            SortMode::TitleId => games.sort_by(|a, b| a.title_id.cmp(&b.title_id)),
            SortMode::PlayTime => games.sort_by_key(|game| std::cmp::Reverse(game.play_time_secs)),
            SortMode::Recent => games.sort_by(|a, b| b.last_played.cmp(&a.last_played)),
        }
        games
    }
}

// ── Rail widgets ────────────────────────────────────────────────────────────

fn rail_item(ui: &mut Ui, icon: Icon, label: &str, count: usize, selected: bool) -> Response {
    let (rect, resp) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), 34.0), Sense::click());
    let hover = ui
        .ctx()
        .animate_bool_with_time(resp.id.with("hover"), resp.hovered(), 0.12);

    let painter = ui.painter();
    let bg = if selected {
        Palette::RAIL_ACTIVE
    } else {
        mix(Color32::TRANSPARENT, Palette::RAIL_HOVER, hover)
    };
    if bg != Color32::TRANSPARENT {
        painter.rect_filled(rect, Radii::SM, bg);
    }
    if selected {
        painter.rect_filled(
            Rect::from_min_size(
                egui::pos2(rect.left(), rect.top() + 8.0),
                Vec2::new(3.0, rect.height() - 16.0),
            ),
            Radii::PILL,
            Palette::ACCENT_HOVER,
        );
    }

    icons::paint(
        painter,
        Rect::from_center_size(
            egui::pos2(rect.left() + 20.0, rect.center().y),
            Vec2::splat(15.0),
        ),
        icon,
        if selected { Palette::RAIL_TEXT } else { Palette::RAIL_MUTED },
        1.4,
    );
    painter.text(
        egui::pos2(rect.left() + 38.0, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        FontId::proportional(FontSize::BODY),
        if selected { Palette::RAIL_TEXT } else { Palette::RAIL_MUTED },
    );
    painter.text(
        egui::pos2(rect.right() - 8.0, rect.center().y),
        Align2::RIGHT_CENTER,
        count.to_string(),
        FontId::proportional(FontSize::TINY),
        Palette::RAIL_MUTED,
    );

    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn rail_compat(ui: &mut Ui, status: CompatStatus, count: usize, selected: bool) -> Response {
    let (rect, resp) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), 28.0), Sense::click());
    let hover = ui
        .ctx()
        .animate_bool_with_time(resp.id.with("hover"), resp.hovered(), 0.12);

    let painter = ui.painter();
    let bg = if selected {
        Palette::RAIL_ACTIVE
    } else {
        mix(Color32::TRANSPARENT, Palette::RAIL_HOVER, hover)
    };
    if bg != Color32::TRANSPARENT {
        painter.rect_filled(rect, Radii::SM, bg);
    }

    painter.circle_filled(
        egui::pos2(rect.left() + 20.0, rect.center().y),
        3.6,
        status.color().gamma_multiply(1.6),
    );
    painter.text(
        egui::pos2(rect.left() + 38.0, rect.center().y),
        Align2::LEFT_CENTER,
        status.label(),
        FontId::proportional(FontSize::BODY - 1.0),
        if selected { Palette::RAIL_TEXT } else { Palette::RAIL_MUTED },
    );
    painter.text(
        egui::pos2(rect.right() - 8.0, rect.center().y),
        Align2::RIGHT_CENTER,
        count.to_string(),
        FontId::proportional(FontSize::TINY),
        Palette::RAIL_MUTED,
    );

    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn rail_button(ui: &mut Ui, icon: Icon, label: &str) -> Response {
    let (rect, resp) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), 36.0), Sense::click());
    let hover = ui
        .ctx()
        .animate_bool_with_time(resp.id.with("hover"), resp.hovered(), 0.12);

    let painter = ui.painter();
    painter.rect_filled(rect, Radii::SM, mix(Palette::RAIL_HOVER, Palette::RAIL_ACTIVE, hover));
    painter.rect_stroke(rect, Radii::SM, Stroke::new(1.0_f32, Palette::RAIL_BORDER));

    let galley = painter.layout_no_wrap(
        label.to_owned(),
        FontId::proportional(FontSize::SMALL),
        Palette::RAIL_TEXT,
    );
    let content = 14.0 + 8.0 + galley.size().x;
    let x0 = rect.center().x - content / 2.0;
    icons::paint(
        painter,
        Rect::from_center_size(egui::pos2(x0 + 7.0, rect.center().y), Vec2::splat(14.0)),
        icon,
        Palette::RAIL_TEXT,
        1.3,
    );
    painter.galley(
        egui::pos2(x0 + 22.0, rect.center().y - galley.size().y / 2.0),
        galley,
        Palette::RAIL_TEXT,
    );

    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Small pill used for filters and card sizes.
fn chip(ui: &mut Ui, label: &str, active: bool) -> Response {
    let galley = ui.painter().layout_no_wrap(
        label.to_owned(),
        FontId::proportional(FontSize::SMALL),
        Palette::TEXT_PRIMARY,
    );
    let (rect, resp) = ui.allocate_exact_size(
        Vec2::new((galley.size().x + 22.0).max(30.0), 26.0),
        Sense::click(),
    );
    let hover = ui
        .ctx()
        .animate_bool_with_time(resp.id.with("hover"), resp.hovered(), 0.12);

    let painter = ui.painter();
    painter.rect_filled(
        rect,
        Radii::PILL,
        if active {
            Palette::ACCENT_DIM
        } else {
            mix(Palette::BG_CARD, Palette::BG_HOVER, hover)
        },
    );
    painter.rect_stroke(
        rect,
        Radii::PILL,
        Stroke::new(1.0_f32, if active { Palette::ACCENT } else { Palette::BORDER }),
    );
    painter.galley(
        egui::pos2(rect.center().x - galley.size().x / 2.0, rect.center().y - galley.size().y / 2.0),
        galley,
        if active { Palette::ACCENT_BRIGHT } else { Palette::TEXT_SECONDARY },
    );

    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Warm abstract cover: a solid wash, two soft light pools and the disc glyph.
/// Circles stay clear of the corners, so the rounded card never shows a seam.
fn paint_cover(painter: &egui::Painter, rect: Rect, seed: &str) {
    let (top, bottom) = theme::cover_gradient(seed);
    let small = rect.height() < 50.0;
    let rounding = Rounding {
        nw: 12.0,
        ne: 12.0,
        sw: if small { 12.0 } else { 0.0 },
        se: if small { 12.0 } else { 0.0 },
    };
    painter.rect_filled(rect, rounding, mix(top, bottom, 0.45));

    let clip = painter.with_clip_rect(rect.shrink(1.0));
    clip.circle_filled(
        egui::pos2(rect.right() - rect.width() * 0.12, rect.bottom() + rect.height() * 0.2),
        rect.width() * 0.8,
        bottom.gamma_multiply(0.6),
    );

    icons::paint(
        painter,
        Rect::from_center_size(
            egui::pos2(rect.center().x, rect.center().y - 2.0),
            Vec2::splat((rect.width() * 0.3).min(rect.height() * 0.44)),
        ),
        Icon::Disc,
        Color32::from_rgba_unmultiplied(42, 33, 27, 70),
        1.0,
    );
}

fn non_empty(value: &str) -> Option<&str> {
    if value.trim().is_empty() {
        None
    } else {
        Some(value)
    }
}

#[derive(PartialEq, Clone, Copy)]
pub enum SidebarFilter {
    All,
    Favorites,
    Recent,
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
