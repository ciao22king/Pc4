//! Visual theme for Pc4.
//! Cohesive dark slate palette, crisp 1px borders, and PlayStation blue accents.

use egui::{
    epaint::Shadow, Color32, FontFamily, FontId, Rounding, Stroke, Style, Visuals,
};

pub struct Palette;
impl Palette {
    // Background layers (cool slate-charcoal, never pure #000)
    pub const BG_DARKEST:    Color32 = Color32::from_rgb(13, 15, 20);
    pub const BG_DARK:       Color32 = Color32::from_rgb(19, 22, 29);
    pub const BG_PANEL:      Color32 = Color32::from_rgb(24, 28, 37);
    pub const BG_CARD:       Color32 = Color32::from_rgb(30, 35, 46);
    pub const BG_HOVER:      Color32 = Color32::from_rgb(38, 44, 58);
    pub const BG_SELECTED:   Color32 = Color32::from_rgb(32, 52, 84);
    pub const BG_WIDGET:     Color32 = Color32::from_rgb(34, 39, 51);

    // Accent — PS4 Blue
    pub const ACCENT:        Color32 = Color32::from_rgb(0, 112, 209);
    pub const ACCENT_BRIGHT: Color32 = Color32::from_rgb(46, 149, 255);
    pub const ACCENT_DIM:    Color32 = Color32::from_rgb(0, 74, 142);

    // Semantic status
    pub const SUCCESS:       Color32 = Color32::from_rgb(72, 199, 142);
    pub const WARNING:       Color32 = Color32::from_rgb(245, 185, 66);
    pub const ERROR:         Color32 = Color32::from_rgb(235, 87, 87);
    pub const INFO:          Color32 = Color32::from_rgb(96, 172, 248);

    // Typography
    pub const TEXT_PRIMARY:   Color32 = Color32::from_rgb(232, 235, 242);
    pub const TEXT_SECONDARY: Color32 = Color32::from_rgb(152, 160, 180);
    pub const TEXT_MUTED:     Color32 = Color32::from_rgb(94, 103, 126);
    pub const TEXT_ACCENT:    Color32 = Color32::from_rgb(88, 166, 255);

    // Borders
    pub const BORDER:        Color32 = Color32::from_rgb(44, 50, 68);
    pub const BORDER_BRIGHT: Color32 = Color32::from_rgb(68, 79, 108);

    // Special
    pub const GOLD:          Color32 = Color32::from_rgb(245, 198, 68);

    // Compatibility rating
    pub const COMPAT_PERFECT:  Color32 = Color32::from_rgb(72, 199, 142);
    pub const COMPAT_PLAYABLE: Color32 = Color32::from_rgb(122, 209, 105);
    pub const COMPAT_INGAME:   Color32 = Color32::from_rgb(245, 185, 66);
    pub const COMPAT_INTRO:    Color32 = Color32::from_rgb(242, 132, 68);
    pub const COMPAT_NOTHING:  Color32 = Color32::from_rgb(235, 87, 87);
    pub const COMPAT_UNKNOWN:  Color32 = Color32::from_rgb(112, 120, 142);
}

pub struct FontSize;
impl FontSize {
    pub const TINY:    f32 = 10.5;
    pub const SMALL:   f32 = 12.0;
    pub const BODY:    f32 = 13.5;
    pub const MEDIUM:  f32 = 15.0;
    pub const LARGE:   f32 = 18.0;
    pub const TITLE:   f32 = 22.0;
}

pub struct Spacing;
impl Spacing {
    pub const XS:  f32 = 4.0;
    pub const SM:  f32 = 8.0;
    pub const MD:  f32 = 12.0;
    pub const LG:  f32 = 16.0;
    pub const XL:  f32 = 24.0;
}

pub struct Radii;
impl Radii {
    pub const SM:   Rounding = Rounding::same(4.0);
    pub const MD:   Rounding = Rounding::same(6.0);
    pub const LG:   Rounding = Rounding::same(10.0);
    pub const PILL: Rounding = Rounding::same(999.0);
}

pub fn apply(ctx: &egui::Context) {
    let mut style = Style::default();

    style.spacing.item_spacing   = egui::vec2(Spacing::SM, Spacing::SM);
    style.spacing.window_margin  = egui::Margin::same(Spacing::LG);
    style.spacing.button_padding = egui::vec2(Spacing::MD, 6.0);
    style.spacing.menu_margin    = egui::Margin::same(6.0);
    style.spacing.indent         = Spacing::LG;
    style.spacing.scroll.bar_width = 6.0;

    let mut vis = Visuals::dark();

    vis.window_fill      = Palette::BG_PANEL;
    vis.panel_fill       = Palette::BG_DARK;
    vis.faint_bg_color   = Palette::BG_DARKEST;
    vis.extreme_bg_color = Palette::BG_DARKEST;
    vis.code_bg_color    = Palette::BG_CARD;

    vis.window_rounding = Radii::LG;
    vis.window_stroke   = Stroke::new(1.0_f32, Palette::BORDER);
    vis.window_shadow   = Shadow {
        offset: egui::vec2(0.0, 8.0),
        blur: 24.0,
        spread: 0.0,
        color: Color32::from_black_alpha(128),
    };

    vis.widgets.noninteractive.bg_fill      = Palette::BG_WIDGET;
    vis.widgets.noninteractive.weak_bg_fill = Palette::BG_CARD;
    vis.widgets.noninteractive.bg_stroke    = Stroke::new(1.0_f32, Palette::BORDER);
    vis.widgets.noninteractive.rounding     = Radii::SM;
    vis.widgets.noninteractive.fg_stroke    = Stroke::new(1.0_f32, Palette::TEXT_SECONDARY);

    vis.widgets.inactive.bg_fill      = Palette::BG_WIDGET;
    vis.widgets.inactive.weak_bg_fill = Palette::BG_CARD;
    vis.widgets.inactive.bg_stroke    = Stroke::new(1.0_f32, Palette::BORDER);
    vis.widgets.inactive.rounding     = Radii::SM;
    vis.widgets.inactive.fg_stroke    = Stroke::new(1.0_f32, Palette::TEXT_PRIMARY);

    vis.widgets.hovered.bg_fill      = Palette::BG_HOVER;
    vis.widgets.hovered.weak_bg_fill = Palette::BG_HOVER;
    vis.widgets.hovered.bg_stroke    = Stroke::new(1.0_f32, Palette::ACCENT);
    vis.widgets.hovered.rounding     = Radii::SM;
    vis.widgets.hovered.fg_stroke    = Stroke::new(1.5_f32, Palette::TEXT_PRIMARY);

    vis.widgets.active.bg_fill      = Palette::ACCENT_DIM;
    vis.widgets.active.weak_bg_fill = Palette::ACCENT_DIM;
    vis.widgets.active.bg_stroke    = Stroke::new(1.5_f32, Palette::ACCENT_BRIGHT);
    vis.widgets.active.rounding     = Radii::SM;
    vis.widgets.active.fg_stroke    = Stroke::new(1.5_f32, Palette::TEXT_PRIMARY);

    vis.widgets.open.bg_fill   = Palette::BG_SELECTED;
    vis.widgets.open.bg_stroke = Stroke::new(1.0_f32, Palette::ACCENT);
    vis.widgets.open.rounding  = Radii::SM;

    vis.selection.bg_fill = Palette::ACCENT;
    vis.selection.stroke  = Stroke::new(1.0_f32, Palette::ACCENT_BRIGHT);
    vis.hyperlink_color   = Palette::TEXT_ACCENT;
    vis.window_highlight_topmost = false;
    vis.override_text_color = Some(Palette::TEXT_PRIMARY);
    vis.clip_rect_margin    = 3.0;

    style.visuals = vis;

    use egui::TextStyle;
    style.text_styles = [
        (TextStyle::Small,     FontId::new(FontSize::SMALL,  FontFamily::Proportional)),
        (TextStyle::Body,      FontId::new(FontSize::BODY,   FontFamily::Proportional)),
        (TextStyle::Button,    FontId::new(FontSize::BODY,   FontFamily::Proportional)),
        (TextStyle::Heading,   FontId::new(FontSize::LARGE,  FontFamily::Proportional)),
        (TextStyle::Monospace, FontId::new(FontSize::SMALL,  FontFamily::Monospace)),
        (TextStyle::Name("title".into()), FontId::new(FontSize::TITLE, FontFamily::Proportional)),
        (TextStyle::Name("tiny".into()),  FontId::new(FontSize::TINY,  FontFamily::Proportional)),
    ].into();

    ctx.set_style(style);
}
