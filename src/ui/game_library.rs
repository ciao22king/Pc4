//! Game library panel — grid and list views with sidebar filtering.

use egui::{Color32, Context, Rect, Rounding, ScrollArea, Sense, SidePanel, Ui, Vec2};
use crate::ui::{
    icons,
    menu_bar::ViewMode,
    theme::{FontSize, Palette, Radii, Spacing},
};
use super::app::Pc4App;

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
    pub fn label(&self) -> &'static str {
        match self {
            Self::Perfect  => "Perfect",
            Self::Playable => "Playable",
            Self::Ingame   => "In-Game",
            Self::Intro    => "Intro",
            Self::Nothing  => "Nothing",
            Self::Unknown  => "Unknown",
        }
    }

    pub fn color(&self) -> Color32 {
        match self {
            Self::Perfect  => Palette::COMPAT_PERFECT,
            Self::Playable => Palette::COMPAT_PLAYABLE,
            Self::Ingame   => Palette::COMPAT_INGAME,
            Self::Intro    => Palette::COMPAT_INTRO,
            Self::Nothing  => Palette::COMPAT_NOTHING,
            Self::Unknown  => Palette::COMPAT_UNKNOWN,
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
            .min_width(195.0)
            .max_width(270.0)
            .default_width(215.0)
            .frame(
                egui::Frame::none()
                    .fill(Palette::BG_DARK)
                    .stroke(egui::Stroke::new(1.0_f32, Palette::BORDER))
                    .inner_margin(egui::Margin::same(Spacing::MD)),
            )
            .show(ctx, |ui| Self::sidebar(ui, app));

        egui::CentralPanel::default()
            .frame(
                egui::Frame::none()
                    .fill(Palette::BG_DARKEST)
                    .inner_margin(egui::Margin::same(Spacing::LG)),
            )
            .show(ctx, |ui| {
                Self::toolbar(ui, app);
                ui.add_space(Spacing::MD);
                match app.view_mode {
                    ViewMode::Grid => Self::grid_view(ui, app),
                    ViewMode::List => Self::list_view(ui, app),
                }
            });
    }

    fn sidebar(ui: &mut Ui, app: &mut Pc4App) {
        ui.label(
            egui::RichText::new("LIBRARY")
                .color(Palette::TEXT_MUTED)
                .size(FontSize::TINY)
                .strong(),
        );
        ui.add_space(Spacing::SM);

        // Search input
        egui::Frame::none()
            .fill(Palette::BG_WIDGET)
            .stroke(egui::Stroke::new(1.0_f32, Palette::BORDER))
            .rounding(Radii::SM)
            .inner_margin(egui::Margin { left: 8.0, right: 8.0, top: 4.0, bottom: 4.0 })
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new(icons::SEARCH).size(13.0).color(Palette::TEXT_MUTED));
                    ui.add(
                        egui::TextEdit::singleline(&mut app.search_query)
                            .hint_text("Filter titles…")
                            .desired_width(f32::INFINITY)
                            .frame(false),
                    );
                });
            });

        ui.add_space(Spacing::LG);
        ui.label(egui::RichText::new("COLLECTIONS").size(FontSize::TINY).color(Palette::TEXT_MUTED));
        ui.add_space(Spacing::XS);

        let all_count = app.games.len();
        let fav_count = app.games.iter().filter(|g| g.favorite).count();
        let rec_count = app.games.iter().filter(|g| g.last_played.is_some()).count();

        Self::sidebar_btn(ui, app, SidebarFilter::All,       &format!("{}  All Games",       icons::GAME),  all_count);
        Self::sidebar_btn(ui, app, SidebarFilter::Favorites, &format!("{}  Favorites",       icons::STAR),  fav_count);
        Self::sidebar_btn(ui, app, SidebarFilter::Recent,    &format!("{}  Recently Played", icons::CLOCK), rec_count);

        ui.add_space(Spacing::LG);
        ui.label(egui::RichText::new("COMPATIBILITY").size(FontSize::TINY).color(Palette::TEXT_MUTED));
        ui.add_space(Spacing::XS);

        for status in [
            CompatStatus::Perfect,
            CompatStatus::Playable,
            CompatStatus::Ingame,
            CompatStatus::Intro,
            CompatStatus::Nothing,
            CompatStatus::Unknown,
        ] {
            let count = app.games.iter().filter(|g| g.compat == status).count();
            let active = app.compat_filter == Some(status);
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new(icons::COMPAT_OK).color(status.color()).size(10.0));
                if ui
                    .selectable_label(active, format!("{} ({})", status.label(), count))
                    .clicked()
                {
                    app.compat_filter = if active { None } else { Some(status) };
                }
            });
        }

        ui.add_space(Spacing::LG);
        ui.separator();
        ui.add_space(Spacing::SM);

        if ui
            .add_sized(
                [ui.available_width(), 30.0],
                egui::Button::new(format!("{}  Add Folder…", icons::FOLDER_OPEN))
                    .fill(Palette::BG_WIDGET)
                    .rounding(Radii::SM),
            )
            .clicked()
        {
            app.action_add_game_folder();
        }
    }

    fn sidebar_btn(ui: &mut Ui, app: &mut Pc4App, filter: SidebarFilter, label: &str, count: usize) {
        let selected = app.sidebar_filter == filter;
        let bg = if selected { Palette::BG_SELECTED } else { Color32::TRANSPARENT };
        let text_color = if selected { Palette::TEXT_PRIMARY } else { Palette::TEXT_SECONDARY };

        ui.horizontal(|ui| {
            let btn = egui::Button::new(egui::RichText::new(label).color(text_color).size(FontSize::SMALL))
                .fill(bg)
                .stroke(if selected {
                    egui::Stroke::new(1.0_f32, Palette::ACCENT_DIM)
                } else {
                    egui::Stroke::NONE
                })
                .rounding(Radii::SM);

            if ui.add_sized([ui.available_width() - 30.0, 26.0], btn).clicked() {
                app.sidebar_filter = filter;
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(
                    egui::RichText::new(count.to_string())
                        .color(Palette::TEXT_MUTED)
                        .size(FontSize::TINY),
                );
            });
        });
    }

    fn toolbar(ui: &mut Ui, app: &mut Pc4App) {
        ui.horizontal(|ui| {
            let visible = Self::filtered_games(app).len();
            ui.label(
                egui::RichText::new(format!(
                    "{} {}",
                    visible,
                    if visible == 1 { "title" } else { "titles" }
                ))
                .color(Palette::TEXT_MUTED)
                .size(FontSize::SMALL),
            );

            if app.compat_filter.is_some() {
                if ui.small_button("Clear Filter ✕").clicked() {
                    app.compat_filter = None;
                }
            }

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                egui::ComboBox::from_id_salt("sort_combo")
                    .selected_text(format!("Sort: {}", app.sort_mode.label()))
                    .width(135.0)
                    .show_ui(ui, |ui| {
                        for mode in SortMode::ALL {
                            ui.selectable_value(&mut app.sort_mode, mode, mode.label());
                        }
                    });

                ui.add_space(Spacing::SM);

                let grid_active = app.view_mode == ViewMode::Grid;
                if ui.selectable_label(grid_active, icons::GRID).on_hover_text("Grid View").clicked() {
                    app.view_mode = ViewMode::Grid;
                }
                if ui.selectable_label(!grid_active, icons::LIST).on_hover_text("List View").clicked() {
                    app.view_mode = ViewMode::List;
                }
            });
        });
    }

    fn grid_view(ui: &mut Ui, app: &mut Pc4App) {
        let card_w = app.card_size;
        let card_h = card_w * 1.38;
        let cols = ((ui.available_width() + Spacing::MD) / (card_w + Spacing::MD)).max(1.0) as usize;
        let games = Self::filtered_games(app);

        if games.is_empty() {
            Self::empty_state(ui, app);
            return;
        }

        let mut actions = Vec::new();
        let selected_id = app.selected_game.clone();

        ScrollArea::vertical().auto_shrink([false; 2]).show(ui, |ui| {
            egui::Grid::new("game_grid")
                .num_columns(cols)
                .spacing([Spacing::MD, Spacing::MD])
                .show(ui, |ui| {
                    for (i, entry) in games.iter().enumerate() {
                        Self::game_card_grid(ui, entry, card_w, card_h, selected_id.as_deref(), &mut actions);
                        if (i + 1) % cols == 0 {
                            ui.end_row();
                        }
                    }
                });
        });

        Self::apply_actions(app, actions);
    }

    fn game_card_grid(
        ui: &mut Ui,
        entry: &GameEntry,
        w: f32,
        h: f32,
        selected_id: Option<&str>,
        actions: &mut Vec<CardAction>,
    ) {
        let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, h), Sense::click());

        if ui.is_rect_visible(rect) {
            let painter = ui.painter();
            let hovered = resp.hovered();
            let selected = selected_id == Some(entry.title_id.as_str());

            let bg = if selected {
                Palette::BG_SELECTED
            } else if hovered {
                Palette::BG_HOVER
            } else {
                Palette::BG_CARD
            };

            painter.rect_filled(rect, Radii::MD, bg);

            let border_col = if selected {
                Palette::ACCENT_BRIGHT
            } else if hovered {
                Palette::BORDER_BRIGHT
            } else {
                Palette::BORDER
            };
            painter.rect_stroke(rect, Radii::MD, egui::Stroke::new(if selected { 1.5_f32 } else { 1.0_f32 }, border_col));

            // Cover area
            let cover_h = h * 0.70;
            let cover_rect = Rect::from_min_size(rect.min, Vec2::new(w, cover_h));
            painter.rect_filled(
                cover_rect,
                Rounding { nw: 6.0, ne: 6.0, sw: 0.0, se: 0.0 },
                Palette::BG_WIDGET,
            );

            // Subtle monogram in cover art
            let initials: String = entry
                .title
                .split_whitespace()
                .take(2)
                .filter_map(|w| w.chars().next())
                .collect::<String>()
                .to_uppercase();
            painter.text(
                cover_rect.center(),
                egui::Align2::CENTER_CENTER,
                if initials.is_empty() { "P4" } else { &initials },
                egui::FontId::proportional((w * 0.22).clamp(18.0, 32.0)),
                Palette::TEXT_MUTED,
            );

            // Format pill (bottom-left of cover)
            let fmt_pos = cover_rect.left_bottom() + Vec2::new(8.0, -8.0);
            painter.text(
                fmt_pos,
                egui::Align2::LEFT_BOTTOM,
                &entry.format,
                egui::FontId::monospace(FontSize::TINY),
                Palette::TEXT_MUTED,
            );

            // Compatibility status dot (top-right)
            painter.circle_filled(rect.min + Vec2::new(w - 11.0, 11.0), 4.5, entry.compat.color());

            // Favorite star (top-left)
            if entry.favorite {
                painter.text(
                    rect.min + Vec2::new(8.0, 6.0),
                    egui::Align2::LEFT_TOP,
                    icons::STAR,
                    egui::FontId::proportional(12.0),
                    Palette::GOLD,
                );
            }

            // Metadata footer
            let info_top = rect.min + Vec2::new(0.0, cover_h);
            let title_pos = info_top + Vec2::new(Spacing::SM, Spacing::SM);
            painter.text(
                title_pos,
                egui::Align2::LEFT_TOP,
                truncate(&entry.title, (w / 7.2) as usize),
                egui::FontId::proportional(FontSize::SMALL),
                Palette::TEXT_PRIMARY,
            );

            painter.text(
                title_pos + Vec2::new(0.0, 17.0),
                egui::Align2::LEFT_TOP,
                &entry.title_id,
                egui::FontId::monospace(FontSize::TINY),
                Palette::TEXT_MUTED,
            );

            // Hover play indicator
            if hovered {
                let play_rect = Rect::from_center_size(cover_rect.center(), Vec2::splat(40.0));
                painter.rect_filled(play_rect, Radii::PILL, Color32::from_rgba_unmultiplied(0, 112, 209, 220));
                painter.text(
                    cover_rect.center() + Vec2::new(1.5, 0.0),
                    egui::Align2::CENTER_CENTER,
                    icons::PLAY,
                    egui::FontId::proportional(18.0),
                    Color32::WHITE,
                );
            }
        }

        if resp.clicked() {
            actions.push(CardAction::Select(entry.title_id.clone()));
        }
        if resp.double_clicked() {
            actions.push(CardAction::Launch(entry.path.clone()));
        }

        Self::context_menu(&resp, entry, actions);
    }

    fn list_view(ui: &mut Ui, app: &mut Pc4App) {
        let games = Self::filtered_games(app);
        if games.is_empty() {
            Self::empty_state(ui, app);
            return;
        }

        ui.horizontal(|ui| {
            ui.add_space(46.0);
            ui.label(egui::RichText::new("Title").color(Palette::TEXT_MUTED).size(FontSize::SMALL).strong());
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add_space(28.0);
                ui.label(egui::RichText::new("Status").color(Palette::TEXT_MUTED).size(FontSize::SMALL).strong());
                ui.add_space(54.0);
                ui.label(egui::RichText::new("Play Time").color(Palette::TEXT_MUTED).size(FontSize::SMALL).strong());
                ui.add_space(48.0);
                ui.label(egui::RichText::new("Title ID").color(Palette::TEXT_MUTED).size(FontSize::SMALL).strong());
            });
        });
        ui.add(egui::Separator::default().horizontal());

        let mut actions = Vec::new();
        let selected_id = app.selected_game.clone();

        ScrollArea::vertical().auto_shrink([false; 2]).show(ui, |ui| {
            for entry in &games {
                Self::list_row(ui, entry, selected_id.as_deref(), &mut actions);
                ui.add(egui::Separator::default().horizontal().spacing(0.0));
            }
        });

        Self::apply_actions(app, actions);
    }

    fn list_row(
        ui: &mut Ui,
        entry: &GameEntry,
        selected_id: Option<&str>,
        actions: &mut Vec<CardAction>,
    ) {
        let selected = selected_id == Some(entry.title_id.as_str());
        let row_color = if selected { Palette::BG_SELECTED } else { Color32::TRANSPARENT };

        let resp = egui::Frame::none()
            .fill(row_color)
            .rounding(Radii::SM)
            .inner_margin(egui::Margin { left: 6.0, right: 6.0, top: 4.0, bottom: 4.0 })
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.set_min_height(42.0);

                    let (cover_rect, _) = ui.allocate_exact_size(Vec2::new(34.0, 42.0), Sense::hover());
                    ui.painter().rect_filled(cover_rect, Radii::SM, Palette::BG_WIDGET);
                    ui.painter().text(
                        cover_rect.center(),
                        egui::Align2::CENTER_CENTER,
                        &entry.format,
                        egui::FontId::monospace(9.0),
                        Palette::TEXT_MUTED,
                    );

                    ui.add_space(Spacing::SM);

                    ui.vertical(|ui| {
                        ui.add_space(3.0);
                        ui.label(egui::RichText::new(&entry.title).color(Palette::TEXT_PRIMARY).size(FontSize::BODY));
                        ui.label(egui::RichText::new(truncate(&entry.path, 64)).color(Palette::TEXT_MUTED).size(FontSize::TINY));
                    });

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let badge_color = entry.compat.color();
                        egui::Frame::none()
                            .fill(Color32::from_rgba_premultiplied(
                                badge_color.r() / 5,
                                badge_color.g() / 5,
                                badge_color.b() / 5,
                                255,
                            ))
                            .rounding(Radii::PILL)
                            .inner_margin(egui::Margin { left: 8.0, right: 8.0, top: 2.0, bottom: 2.0 })
                            .show(ui, |ui| {
                                ui.label(egui::RichText::new(entry.compat.label()).color(badge_color).size(FontSize::SMALL));
                            });

                        ui.add_space(Spacing::LG);
                        ui.label(egui::RichText::new(entry.play_time_str()).color(Palette::TEXT_SECONDARY).size(FontSize::SMALL));
                        ui.add_space(Spacing::LG);
                        ui.label(egui::RichText::new(&entry.title_id).color(Palette::TEXT_MUTED).size(FontSize::SMALL).monospace());

                        if entry.favorite {
                            ui.label(egui::RichText::new(icons::STAR).color(Palette::GOLD).size(FontSize::SMALL));
                        }
                    });
                });
            })
            .response
            .interact(Sense::click());

        if resp.clicked() {
            actions.push(CardAction::Select(entry.title_id.clone()));
        }
        if resp.double_clicked() {
            actions.push(CardAction::Launch(entry.path.clone()));
        }

        Self::context_menu(&resp, entry, actions);
    }

    fn context_menu(resp: &egui::Response, entry: &GameEntry, actions: &mut Vec<CardAction>) {
        resp.context_menu(|ui| {
            ui.set_min_width(185.0);
            if ui.button(format!("{}  Launch", icons::PLAY)).clicked() {
                actions.push(CardAction::Launch(entry.path.clone()));
                ui.close_menu();
            }
            ui.separator();
            let fav_label = if entry.favorite { "Remove Favorite" } else { "Add to Favorites" };
            if ui.button(format!("{}  {}", icons::STAR, fav_label)).clicked() {
                actions.push(CardAction::ToggleFavorite(entry.title_id.clone()));
                ui.close_menu();
            }
            if ui.button(format!("{}  Open File Location", icons::FOLDER)).clicked() {
                actions.push(CardAction::OpenLocation(entry.path.clone()));
                ui.close_menu();
            }
            ui.separator();
            if ui.button(format!("{}  Properties…", icons::INFO)).clicked() {
                actions.push(CardAction::OpenProperties(entry.title_id.clone()));
                ui.close_menu();
            }
            if ui.button(format!("{}  Remove from Library", icons::REMOVE)).clicked() {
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
                    if let Some(g) = app.games.iter_mut().find(|g| g.title_id == id) {
                        g.favorite = !g.favorite;
                    }
                }
                CardAction::OpenProperties(id) => {
                    app.properties_game_id = Some(id);
                }
                CardAction::OpenLocation(path) => {
                    app.action_open_file_location(&path);
                }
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
        ui.centered_and_justified(|ui| {
            ui.vertical_centered(|ui| {
                ui.add_space(70.0);
                ui.label(egui::RichText::new(icons::DISC).size(48.0).color(Palette::TEXT_MUTED));
                ui.add_space(Spacing::MD);
                ui.label(
                    egui::RichText::new("No PS4 titles found")
                        .size(FontSize::TITLE)
                        .color(Palette::TEXT_PRIMARY),
                );
                ui.add_space(Spacing::XS);
                ui.label(
                    egui::RichText::new("Open an ELF / SELF / PKG homebrew or scan a local folder of personal dumps.")
                        .color(Palette::TEXT_SECONDARY)
                        .size(FontSize::BODY),
                );
                ui.add_space(Spacing::XL);

                ui.horizontal(|ui| {
                    let total_w = 340.0;
                    ui.add_space((ui.available_width() - total_w).max(0.0) / 2.0);
                    if ui
                        .add(
                            egui::Button::new(format!("  {}  Open Game…  ", icons::DISC))
                                .fill(Palette::ACCENT)
                                .rounding(Radii::MD)
                                .min_size(Vec2::new(160.0, 36.0)),
                        )
                        .clicked()
                    {
                        app.action_open_game();
                    }
                    ui.add_space(Spacing::SM);
                    if ui
                        .add(
                            egui::Button::new(format!("  {}  Add Folder…  ", icons::FOLDER_OPEN))
                                .fill(Palette::BG_WIDGET)
                                .rounding(Radii::MD)
                                .min_size(Vec2::new(160.0, 36.0)),
                        )
                        .clicked()
                    {
                        app.action_add_game_folder();
                    }
                });
            });
        });
    }

    fn filtered_games(app: &Pc4App) -> Vec<GameEntry> {
        let mut games: Vec<GameEntry> = app
            .games
            .iter()
            .filter(|g| {
                if !app.search_query.is_empty() {
                    let q = app.search_query.to_lowercase();
                    if !g.title.to_lowercase().contains(&q) && !g.title_id.to_lowercase().contains(&q) {
                        return false;
                    }
                }
                if let Some(compat) = app.compat_filter {
                    if g.compat != compat {
                        return false;
                    }
                }
                match app.sidebar_filter {
                    SidebarFilter::All       => true,
                    SidebarFilter::Favorites => g.favorite,
                    SidebarFilter::Recent    => g.last_played.is_some(),
                }
            })
            .cloned()
            .collect();

        match app.sort_mode {
            SortMode::Title    => games.sort_by(|a, b| a.title.cmp(&b.title)),
            SortMode::TitleId  => games.sort_by(|a, b| a.title_id.cmp(&b.title_id)),
            SortMode::PlayTime => games.sort_by(|b, a| a.play_time_secs.cmp(&b.play_time_secs)),
            SortMode::Recent   => games.sort_by(|b, a| a.last_played.cmp(&b.last_played)),
        }
        games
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
            Self::Title    => "Title",
            Self::TitleId  => "Title ID",
            Self::PlayTime => "Play Time",
            Self::Recent   => "Last Played",
        }
    }
}

fn truncate(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        let mut out: String = s.chars().take(max.saturating_sub(1)).collect();
        out.push('…');
        out
    }
}
