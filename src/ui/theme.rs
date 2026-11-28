//! Design tokens and global style for the Pc4 desktop UI.
//!
//! One neutral graphite ramp, one accent, and a four-step spacing scale.
//! Everything else derives from these values so the interface stays
//! consistent as screens are added.

use egui::{
    epaint::Shadow, Color32, FontFamily, FontId, Rounding, Stroke, Style, TextStyle, Visuals,
};

pub struct Palette;

impl Palette {
    // Surfaces, darkest to lightest. Never pure black.
    pub const BG_DARKEST: Color32 = Color32::from_rgb(11, 12, 14);
    pub const BG_DARK: Color32 = Color32::from_rgb(16, 17, 20);
    pub const BG_PANEL: Color32 = Color32::from_rgb(21, 23, 27);
    pub const BG_CARD: Color32 = Color32::from_rgb(26, 28, 33);
    pub const BG_WIDGET: Color32 = Color32::from_rgb(31, 34, 40);
    pub const BG_HOVER: Color32 = Color32::from_rgb(38, 42, 49);
    pub const BG_ACTIVE: Color32 = Color32::from_rgb(45, 50, 59);
    pub const BG_SELECTED: Color32 = Color32::from_rgb(29, 42, 62);

    // Accent.
    pub const ACCENT: Color32 = Color32::from_rgb(56, 124, 232);
    pub const ACCENT_HOVER: Color32 = Color32::from_rgb(74, 140, 244);
    pub const ACCENT_PRESSED: Color32 = Color32::from_rgb(45, 106, 202);
    pub const ACCENT_DIM: Color32 = Color32::from_rgb(38, 74, 130);
    pub const ACCENT_BRIGHT: Color32 = Color32::from_rgb(126, 174, 250);

    // State.
    pub const SUCCESS: Color32 = Color32::from_rgb(70, 189, 137);
    pub const WARNING: Color32 = Color32::from_rgb(224, 170, 74);
    pub const ERROR: Color32 = Color32::from_rgb(226, 88, 88);
    pub const INFO: Color32 = Color32::from_rgb(104, 158, 234);

    // Text.
    pub const TEXT_PRIMARY: Color32 = Color32::from_rgb(228, 231, 237);
    pub const TEXT_SECONDARY: Color32 = Color32::from_rgb(154, 161, 174);
    pub const TEXT_MUTED: Color32 = Color32::from_rgb(108, 115, 128);
    pub const TEXT_DISABLED: Color32 = Color32::from_rgb(76, 82, 93);
    pub const TEXT_ACCENT: Color32 = Color32::from_rgb(122, 170, 248);

    // Lines.
    pub const BORDER: Color32 = Color32::from_rgb(38, 42, 49);
    pub const BORDER_BRIGHT: Color32 = Color32::from_rgb(58, 64, 75);
    pub const BORDER_SUBTLE: Color32 = Color32::from_rgb(28, 31, 36);

    pub const GOLD: Color32 = Color32::from_rgb(226, 186, 92);

    // Compatibility tiers, ordered from best to worst.
    pub const COMPAT_PERFECT: Color32 = Color32::from_rgb(70, 189, 137);
    pub const COMPAT_PLAYABLE: Color32 = Color32::from_rgb(139, 198, 100);
    pub const COMPAT_INGAME: Color32 = Color32::from_rgb(224, 170, 74);
    pub const COMPAT_INTRO: Color32 = Color32::from_rgb(226, 138, 84);
    pub const COMPAT_NOTHING: Color32 = Color32::from_rgb(226, 88, 88);
    pub const COMPAT_UNKNOWN: Color32 = Color32::from_rgb(120, 128, 142);
}

pub struct FontSize;

impl FontSize {
    pub const TINY: f32 = 10.5;
    pub const SMALL: f32 = 11.5;
    pub const BODY: f32 = 13.0;
    pub const MEDIUM: f32 = 14.5;
    pub const LARGE: f32 = 17.0;
    pub const TITLE: f32 = 21.0;
}

pub struct Spacing;

impl Spacing {
    pub const XS: f32 = 4.0;
    pub const SM: f32 = 8.0;
    pub const MD: f32 = 12.0;
    pub const LG: f32 = 16.0;
    pub const XL: f32 = 24.0;
}

pub struct Radii;

impl Radii {
    pub const SM: Rounding = Rounding::same(4.0);
    pub const MD: Rounding = Rounding::same(6.0);
    pub const LG: Rounding = Rounding::same(8.0);
    pub const PILL: Rounding = Rounding::same(999.0);
}

/// Heights shared by the chrome so panels line up on a common grid.
pub struct Metrics;

impl Metrics {
    pub const MENU_BAR: f32 = 38.0;
    pub const TOOLBAR: f32 = 44.0;
    pub const STATUS_BAR: f32 = 26.0;
    pub const CONTROL: f32 = 27.0;
    pub const ROW: f32 = 30.0;
}

/// Blend two colours; `t` is clamped to 0..=1.
pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let f = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgba_premultiplied(
        f(a.r(), b.r()),
        f(a.g(), b.g()),
        f(a.b(), b.b()),
        f(a.a(), b.a()),
    )
}

pub fn apply(ctx: &egui::Context) {
    let mut style = Style::default();

    style.spacing.item_spacing = egui::vec2(Spacing::SM, 6.0);
    style.spacing.button_padding = egui::vec2(10.0, 5.0);
    style.spacing.window_margin = egui::Margin::same(Spacing::LG);
    style.spacing.menu_margin = egui::Margin::same(6.0);
    style.spacing.indent = Spacing::LG;
    style.spacing.interact_size = egui::vec2(40.0, Metrics::CONTROL);
    style.spacing.scroll.bar_width = 8.0;

    let mut vis = Visuals::dark();

    vis.window_fill = Palette::BG_PANEL;
    vis.panel_fill = Palette::BG_DARK;
    vis.faint_bg_color = Palette::BG_PANEL;
    vis.extreme_bg_color = Palette::BG_DARKEST;
    vis.code_bg_color = Palette::BG_CARD;

    vis.window_rounding = Radii::LG;
    vis.window_stroke = Stroke::new(1.0_f32, Palette::BORDER);
    vis.window_shadow = Shadow {
        offset: egui::vec2(0.0, 10.0),
        blur: 28.0,
        spread: 0.0,
        color: Color32::from_black_alpha(140),
    };
    vis.popup_shadow = Shadow {
        offset: egui::vec2(0.0, 6.0),
        blur: 18.0,
        spread: 0.0,
        color: Color32::from_black_alpha(120),
    };
    vis.window_highlight_topmost = false;
    vis.striped = false;

    vis.widgets.noninteractive.bg_fill = Palette::BG_PANEL;
    vis.widgets.noninteractive.weak_bg_fill = Palette::BG_PANEL;
    vis.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, Palette::BORDER_SUBTLE);
    vis.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, Palette::TEXT_SECONDARY);
    vis.widgets.noninteractive.rounding = Radii::SM;

    vis.widgets.inactive.bg_fill = Palette::BG_WIDGET;
    vis.widgets.inactive.weak_bg_fill = Palette::BG_WIDGET;
    vis.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, Palette::BORDER);
    vis.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, Palette::TEXT_PRIMARY);
    vis.widgets.inactive.rounding = Radii::SM;

    vis.widgets.hovered.bg_fill = Palette::BG_HOVER;
    vis.widgets.hovered.weak_bg_fill = Palette::BG_HOVER;
    vis.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, Palette::BORDER_BRIGHT);
    vis.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, Palette::TEXT_PRIMARY);
    vis.widgets.hovered.rounding = Radii::SM;

    vis.widgets.active.bg_fill = Palette::BG_ACTIVE;
    vis.widgets.active.weak_bg_fill = Palette::BG_ACTIVE;
    vis.widgets.active.bg_stroke = Stroke::new(1.0_f32, Palette::ACCENT_DIM);
    vis.widgets.active.fg_stroke = Stroke::new(1.0_f32, Palette::TEXT_PRIMARY);
    vis.widgets.active.rounding = Radii::SM;

    vis.widgets.open.bg_fill = Palette::BG_SELECTED;
    vis.widgets.open.weak_bg_fill = Palette::BG_SELECTED;
    vis.widgets.open.bg_stroke = Stroke::new(1.0_f32, Palette::ACCENT_DIM);
    vis.widgets.open.fg_stroke = Stroke::new(1.0_f32, Palette::TEXT_PRIMARY);
    vis.widgets.open.rounding = Radii::SM;

    vis.selection.bg_fill = Palette::ACCENT_DIM;
    vis.selection.stroke = Stroke::new(1.0_f32, Palette::ACCENT_BRIGHT);
    vis.hyperlink_color = Palette::TEXT_ACCENT;
    vis.override_text_color = Some(Palette::TEXT_PRIMARY);
    vis.clip_rect_margin = 4.0;

    style.visuals = vis;

    style.text_styles = [
        (TextStyle::Small, FontId::new(FontSize::SMALL, FontFamily::Proportional)),
        (TextStyle::Body, FontId::new(FontSize::BODY, FontFamily::Proportional)),
        (TextStyle::Button, FontId::new(FontSize::BODY, FontFamily::Proportional)),
        (TextStyle::Heading, FontId::new(FontSize::LARGE, FontFamily::Proportional)),
        (TextStyle::Monospace, FontId::new(FontSize::SMALL, FontFamily::Monospace)),
        (TextStyle::Name("title".into()), FontId::new(FontSize::TITLE, FontFamily::Proportional)),
        (TextStyle::Name("tiny".into()), FontId::new(FontSize::TINY, FontFamily::Proportional)),
    ]
    .into();

    ctx.set_style(style);
}

/// Small uppercase section caption used to group controls.
pub fn section_label(ui: &mut egui::Ui, text: &str) {
    ui.label(
        egui::RichText::new(text.to_uppercase())
            .color(Palette::TEXT_MUTED)
            .size(FontSize::TINY)
            .strong(),
    );
}

/// One pixel horizontal rule that works on every surface.
pub fn hairline(ui: &mut egui::Ui) {
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, 1.0), egui::Sense::hover());
    ui.painter()
        .rect_filled(rect, Rounding::ZERO, Palette::BORDER_SUBTLE);
}

/// Rounded status chip with a tinted background derived from `color`.
pub fn chip(ui: &mut egui::Ui, text: &str, color: Color32) {
    egui::Frame::none()
        .fill(color.gamma_multiply(0.14))
        .stroke(Stroke::new(1.0_f32, color.gamma_multiply(0.35)))
        .rounding(Radii::PILL)
        .inner_margin(egui::Margin {
            left: 8.0,
            right: 8.0,
            top: 2.0,
            bottom: 2.0,
        })
        .show(ui, |ui| {
            ui.label(egui::RichText::new(text).color(color).size(FontSize::TINY).strong());
        });
}
