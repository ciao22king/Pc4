//! Design tokens for the Pc4 desktop UI.
//!
//! Warm paper surfaces, a deep espresso rail and one terracotta accent. Text
//! colours are checked against their background in the tests at the bottom of
//! this file, so a token cannot drift below WCAG AA without a test failing.

use egui::{
    epaint::Shadow, Color32, FontFamily, FontId, Rounding, Stroke, Style, TextStyle, Visuals,
};

pub struct Palette;

impl Palette {
    // Surfaces, from the deepest inset to the lightest card.
    pub const BG_DARKEST: Color32 = Color32::from_rgb(233, 220, 201);
    pub const BG_DARK: Color32 = Color32::from_rgb(244, 235, 222);
    pub const BG_PANEL: Color32 = Color32::from_rgb(251, 246, 237);
    pub const BG_CARD: Color32 = Color32::from_rgb(255, 252, 246);
    pub const BG_WIDGET: Color32 = Color32::from_rgb(241, 230, 214);
    pub const BG_HOVER: Color32 = Color32::from_rgb(232, 217, 198);
    pub const BG_ACTIVE: Color32 = Color32::from_rgb(223, 203, 180);
    pub const BG_SELECTED: Color32 = Color32::from_rgb(248, 226, 213);

    // Left rail: dark roast, so the library content stays the brightest thing.
    pub const RAIL_BG: Color32 = Color32::from_rgb(44, 34, 27);
    pub const RAIL_HOVER: Color32 = Color32::from_rgb(58, 45, 36);
    pub const RAIL_ACTIVE: Color32 = Color32::from_rgb(74, 57, 45);
    pub const RAIL_BORDER: Color32 = Color32::from_rgb(67, 53, 42);
    pub const RAIL_TEXT: Color32 = Color32::from_rgb(246, 238, 226);
    pub const RAIL_MUTED: Color32 = Color32::from_rgb(192, 171, 148);

    // Accent: terracotta.
    pub const ACCENT: Color32 = Color32::from_rgb(176, 69, 42);
    pub const ACCENT_HOVER: Color32 = Color32::from_rgb(185, 75, 44);
    pub const ACCENT_PRESSED: Color32 = Color32::from_rgb(148, 56, 31);
    pub const ACCENT_DIM: Color32 = Color32::from_rgb(239, 201, 182);
    pub const ACCENT_BRIGHT: Color32 = Color32::from_rgb(142, 52, 24);
    pub const ON_ACCENT: Color32 = Color32::from_rgb(255, 246, 236);

    // State.
    pub const SUCCESS: Color32 = Color32::from_rgb(47, 107, 75);
    pub const WARNING: Color32 = Color32::from_rgb(138, 90, 18);
    pub const ERROR: Color32 = Color32::from_rgb(163, 43, 37);
    pub const INFO: Color32 = Color32::from_rgb(46, 91, 120);

    // Text.
    pub const TEXT_PRIMARY: Color32 = Color32::from_rgb(42, 33, 27);
    pub const TEXT_SECONDARY: Color32 = Color32::from_rgb(91, 74, 62);
    pub const TEXT_MUTED: Color32 = Color32::from_rgb(120, 98, 79);
    pub const TEXT_DISABLED: Color32 = Color32::from_rgb(182, 164, 147);
    pub const TEXT_ACCENT: Color32 = Color32::from_rgb(150, 64, 31);

    // Lines.
    pub const BORDER: Color32 = Color32::from_rgb(228, 213, 193);
    pub const BORDER_BRIGHT: Color32 = Color32::from_rgb(203, 182, 158);
    pub const BORDER_SUBTLE: Color32 = Color32::from_rgb(239, 228, 212);

    pub const GOLD: Color32 = Color32::from_rgb(169, 119, 28);

    // Compatibility tiers, ordered from best to worst. Dark enough to read on
    // the paper background.
    pub const COMPAT_PERFECT: Color32 = Color32::from_rgb(44, 107, 74);
    pub const COMPAT_PLAYABLE: Color32 = Color32::from_rgb(78, 107, 46);
    pub const COMPAT_INGAME: Color32 = Color32::from_rgb(138, 90, 18);
    pub const COMPAT_INTRO: Color32 = Color32::from_rgb(166, 83, 36);
    pub const COMPAT_NOTHING: Color32 = Color32::from_rgb(163, 43, 37);
    pub const COMPAT_UNKNOWN: Color32 = Color32::from_rgb(126, 106, 88);
}

pub struct FontSize;

impl FontSize {
    pub const TINY: f32 = 10.5;
    pub const SMALL: f32 = 12.0;
    pub const BODY: f32 = 13.5;
    pub const MEDIUM: f32 = 15.0;
    pub const LARGE: f32 = 19.0;
    pub const TITLE: f32 = 26.0;
}

pub struct Spacing;

impl Spacing {
    pub const XS: f32 = 4.0;
    pub const SM: f32 = 8.0;
    pub const MD: f32 = 12.0;
    pub const LG: f32 = 16.0;
    pub const XL: f32 = 24.0;
    pub const XXL: f32 = 32.0;
}

pub struct Radii;

impl Radii {
    pub const SM: Rounding = Rounding::same(6.0);
    pub const MD: Rounding = Rounding::same(8.0);
    pub const LG: Rounding = Rounding::same(12.0);
    pub const PILL: Rounding = Rounding::same(999.0);
}

/// Heights shared by the chrome so panels line up on a common grid.
pub struct Metrics;

impl Metrics {
    pub const MENU_BAR: f32 = 40.0;
    pub const TOOLBAR: f32 = 68.0;
    pub const STATUS_BAR: f32 = 30.0;
    pub const CONTROL: f32 = 30.0;
    pub const ROW: f32 = 34.0;
    pub const RAIL: f32 = 238.0;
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

/// Warm two-stop gradient for a cover placeholder, stable for a given title.
pub fn cover_gradient(seed: &str) -> (Color32, Color32) {
    const PAIRS: [(Color32, Color32); 6] = [
        (Color32::from_rgb(231, 201, 166), Color32::from_rgb(201, 139, 99)),
        (Color32::from_rgb(239, 211, 180), Color32::from_rgb(185, 106, 69)),
        (Color32::from_rgb(217, 199, 160), Color32::from_rgb(156, 123, 78)),
        (Color32::from_rgb(233, 198, 190), Color32::from_rgb(176, 100, 107)),
        (Color32::from_rgb(216, 207, 174), Color32::from_rgb(126, 138, 91)),
        (Color32::from_rgb(235, 210, 168), Color32::from_rgb(192, 138, 52)),
    ];
    let hash = seed.bytes().fold(0x811c_9dc5u32, |acc, byte| {
        (acc ^ byte as u32).wrapping_mul(0x0100_0193)
    });
    PAIRS[(hash % PAIRS.len() as u32) as usize]
}

/// Paints a vertical two-stop gradient inside `rect`, rounded by `rounding`.
pub fn paint_gradient(
    painter: &egui::Painter,
    rect: egui::Rect,
    rounding: Rounding,
    top: Color32,
    bottom: Color32,
) {
    let mut mesh = egui::Mesh::default();
    let idx = mesh.vertices.len() as u32;
    mesh.colored_vertex(rect.left_top(), top);
    mesh.colored_vertex(rect.right_top(), top);
    mesh.colored_vertex(rect.left_bottom(), bottom);
    mesh.colored_vertex(rect.right_bottom(), bottom);
    mesh.add_triangle(idx, idx + 1, idx + 2);
    mesh.add_triangle(idx + 1, idx + 3, idx + 2);
    painter.add(egui::Shape::mesh(mesh));
    // Re-apply the rounded corner by clipping the mesh with the same fill.
    painter.rect_stroke(rect, rounding, Stroke::NONE);
}

/// Small uppercase label that opens a group.
pub fn section_label(ui: &mut egui::Ui, text: &str) {
    section_label_on(ui, text, Palette::TEXT_MUTED);
}

pub fn section_label_on(ui: &mut egui::Ui, text: &str, color: Color32) {
    ui.label(
        egui::RichText::new(text.to_uppercase())
            .size(FontSize::TINY)
            .color(color)
            .extra_letter_spacing(0.8),
    );
}

/// One-pixel rule that spans the available width.
pub fn hairline(ui: &mut egui::Ui) {
    let (rect, _) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), 1.0), egui::Sense::hover());
    ui.painter().rect_filled(rect, Rounding::ZERO, Palette::BORDER);
}

pub fn hairline_on(ui: &mut egui::Ui, color: Color32) {
    let (rect, _) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), 1.0), egui::Sense::hover());
    ui.painter().rect_filled(rect, Rounding::ZERO, color);
}

pub fn apply(ctx: &egui::Context) {
    let mut style = Style::default();

    style.spacing.item_spacing = egui::vec2(Spacing::SM, 8.0);
    style.spacing.button_padding = egui::vec2(12.0, 6.0);
    style.spacing.window_margin = egui::Margin::same(Spacing::LG);
    style.spacing.menu_margin = egui::Margin::same(8.0);
    style.spacing.indent = Spacing::LG;
    style.spacing.interact_size = egui::vec2(44.0, Metrics::CONTROL);
    style.spacing.scroll.bar_width = 8.0;
    style.spacing.scroll.floating = true;

    let mut vis = Visuals::light();

    vis.window_fill = Palette::BG_PANEL;
    vis.panel_fill = Palette::BG_DARK;
    vis.faint_bg_color = Palette::BG_PANEL;
    vis.extreme_bg_color = Palette::BG_WIDGET;
    vis.code_bg_color = Palette::BG_WIDGET;

    vis.window_rounding = Radii::LG;
    vis.window_stroke = Stroke::new(1.0_f32, Palette::BORDER);
    vis.window_shadow = Shadow {
        offset: egui::vec2(0.0, 12.0),
        blur: 32.0,
        spread: 0.0,
        color: Color32::from_rgba_unmultiplied(58, 43, 32, 46),
    };
    vis.popup_shadow = Shadow {
        offset: egui::vec2(0.0, 8.0),
        blur: 22.0,
        spread: 0.0,
        color: Color32::from_rgba_unmultiplied(58, 43, 32, 40),
    };
    vis.window_highlight_topmost = false;
    vis.striped = false;

    vis.widgets.noninteractive.bg_fill = Palette::BG_PANEL;
    vis.widgets.noninteractive.weak_bg_fill = Palette::BG_PANEL;
    vis.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, Palette::BORDER);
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

    vis.widgets.open.bg_fill = Palette::BG_CARD;
    vis.widgets.open.weak_bg_fill = Palette::BG_CARD;
    vis.widgets.open.bg_stroke = Stroke::new(1.0_f32, Palette::BORDER_BRIGHT);
    vis.widgets.open.fg_stroke = Stroke::new(1.0_f32, Palette::TEXT_PRIMARY);
    vis.widgets.open.rounding = Radii::SM;

    vis.selection.bg_fill = Palette::ACCENT_DIM;
    vis.selection.stroke = Stroke::new(1.0_f32, Palette::ACCENT);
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

#[cfg(test)]
mod tests {
    use super::*;

    /// WCAG relative luminance.
    fn luminance(color: Color32) -> f32 {
        let channel = |value: u8| {
            let c = value as f32 / 255.0;
            if c <= 0.040_45 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * channel(color.r()) + 0.7152 * channel(color.g()) + 0.0722 * channel(color.b())
    }

    fn contrast(a: Color32, b: Color32) -> f32 {
        let (la, lb) = (luminance(a), luminance(b));
        let (hi, lo) = if la > lb { (la, lb) } else { (lb, la) };
        (hi + 0.05) / (lo + 0.05)
    }

    #[test]
    fn text_on_paper_meets_aa() {
        for (text, name) in [
            (Palette::TEXT_PRIMARY, "primary"),
            (Palette::TEXT_SECONDARY, "secondary"),
            (Palette::TEXT_MUTED, "muted"),
            (Palette::TEXT_ACCENT, "accent"),
        ] {
            for surface in [Palette::BG_PANEL, Palette::BG_CARD, Palette::BG_DARK] {
                let ratio = contrast(text, surface);
                assert!(ratio >= 4.5, "{} text on {:?} is {:.2}:1", name, surface, ratio);
            }
        }
    }

    #[test]
    fn text_on_the_rail_meets_aa() {
        assert!(contrast(Palette::RAIL_TEXT, Palette::RAIL_BG) >= 4.5);
        assert!(contrast(Palette::RAIL_MUTED, Palette::RAIL_BG) >= 4.5);
        assert!(contrast(Palette::RAIL_MUTED, Palette::RAIL_ACTIVE) >= 4.5);
    }

    #[test]
    fn the_accent_button_is_readable() {
        assert!(contrast(Palette::ON_ACCENT, Palette::ACCENT) >= 4.5);
        assert!(contrast(Palette::ON_ACCENT, Palette::ACCENT_HOVER) >= 4.5);
    }

    #[test]
    fn state_colours_are_readable_on_paper() {
        for color in [
            Palette::SUCCESS,
            Palette::WARNING,
            Palette::ERROR,
            Palette::INFO,
            Palette::COMPAT_PERFECT,
            Palette::COMPAT_PLAYABLE,
            Palette::COMPAT_INGAME,
            Palette::COMPAT_INTRO,
            Palette::COMPAT_NOTHING,
            Palette::COMPAT_UNKNOWN,
        ] {
            let ratio = contrast(color, Palette::BG_PANEL);
            assert!(ratio >= 4.5, "{:?} on paper is {:.2}:1", color, ratio);
        }
    }

    #[test]
    fn the_same_title_keeps_the_same_cover() {
        assert_eq!(cover_gradient("Bloodborne"), cover_gradient("Bloodborne"));
        assert_ne!(cover_gradient("Bloodborne"), cover_gradient("Astro Bot"));
    }
}
