//! Vector icon set drawn with the egui painter.
//!
//! Icons are geometric primitives on a 16x16 grid instead of font glyphs, so
//! they stay crisp at every size and never depend on platform emoji fonts.

use egui::{
    Color32, CursorIcon, FontId, Painter, Pos2, Rect, Response, Rounding, Sense, Shape, Stroke, Ui,
    Vec2,
};

use super::theme::{mix, FontSize, Metrics, Palette, Radii, Spacing};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Icon {
    Play,
    Pause,
    Stop,
    Restart,
    Disc,
    Folder,
    Search,
    Grid,
    List,
    Star,
    StarOutline,
    Info,
    Gear,
    Terminal,
    Cpu,
    Gpu,
    Memory,
    Activity,
    Gamepad,
    Volume,
    Fullscreen,
    Close,
    Plus,
    Minus,
    Refresh,
    Camera,
    Clock,
    ChevronDown,
    ChevronRight,
    Trash,
    Sliders,
    Save,
    Load,
    Shield,
}

/// Paint `icon` inside `rect`, keeping a square aspect ratio.
pub fn paint(painter: &Painter, rect: Rect, icon: Icon, color: Color32, width: f32) {
    let s = rect.width().min(rect.height());
    let box_rect = Rect::from_center_size(rect.center(), Vec2::splat(s));
    let p = |x: f32, y: f32| {
        Pos2::new(
            box_rect.min.x + x * s / 16.0,
            box_rect.min.y + y * s / 16.0,
        )
    };
    let w = (width * s / 16.0).max(1.0);
    let stroke = Stroke::new(w, color);
    let thin = Stroke::new((w * 0.85).max(1.0), color);

    match icon {
        Icon::Play => {
            painter.add(Shape::convex_polygon(
                vec![p(5.0, 3.2), p(13.2, 8.0), p(5.0, 12.8)],
                color,
                Stroke::NONE,
            ));
        }
        Icon::Pause => {
            painter.rect_filled(
                Rect::from_min_max(p(4.2, 3.2), p(6.9, 12.8)),
                Rounding::same(1.0),
                color,
            );
            painter.rect_filled(
                Rect::from_min_max(p(9.1, 3.2), p(11.8, 12.8)),
                Rounding::same(1.0),
                color,
            );
        }
        Icon::Stop => {
            painter.rect_filled(
                Rect::from_min_max(p(4.0, 4.0), p(12.0, 12.0)),
                Rounding::same(1.5),
                color,
            );
        }
        Icon::Restart | Icon::Refresh => {
            let c = p(8.0, 8.0);
            let r = 4.8 * s / 16.0;
            let mut pts = Vec::new();
            for i in 0..=28 {
                let a = -0.55 + (i as f32 / 28.0) * 5.6;
                pts.push(Pos2::new(c.x + r * a.cos(), c.y + r * a.sin()));
            }
            painter.add(Shape::line(pts, stroke));
            let tip = Pos2::new(c.x + r * (-0.55f32).cos(), c.y + r * (-0.55f32).sin());
            painter.add(Shape::convex_polygon(
                vec![
                    Pos2::new(tip.x + 1.2 * s / 16.0, tip.y - 2.6 * s / 16.0),
                    Pos2::new(tip.x - 2.4 * s / 16.0, tip.y - 1.2 * s / 16.0),
                    Pos2::new(tip.x + 0.4 * s / 16.0, tip.y + 1.6 * s / 16.0),
                ],
                color,
                Stroke::NONE,
            ));
        }
        Icon::Disc => {
            painter.circle_stroke(p(8.0, 8.0), 4.9 * s / 16.0, stroke);
            painter.circle_stroke(p(8.0, 8.0), 2.6 * s / 16.0, thin);
            painter.circle_filled(p(8.0, 8.0), 0.9 * s / 16.0, color);
        }
        Icon::Folder => {
            painter.add(Shape::closed_line(
                vec![
                    p(2.2, 4.6),
                    p(6.2, 4.6),
                    p(7.6, 6.4),
                    p(13.8, 6.4),
                    p(13.8, 12.4),
                    p(2.2, 12.4),
                ],
                stroke,
            ));
        }
        Icon::Search => {
            painter.circle_stroke(p(7.2, 7.2), 3.8 * s / 16.0, stroke);
            painter.line_segment([p(10.2, 10.2), p(13.6, 13.6)], stroke);
        }
        Icon::Grid => {
            for (x, y) in [(2.6, 2.6), (8.8, 2.6), (2.6, 8.8), (8.8, 8.8)] {
                painter.rect_filled(
                    Rect::from_min_max(p(x, y), p(x + 4.6, y + 4.6)),
                    Rounding::same(1.2),
                    color,
                );
            }
        }
        Icon::List => {
            for y in [4.4, 8.0, 11.6] {
                painter.circle_filled(p(3.2, y), 1.0 * s / 16.0, color);
                painter.line_segment([p(6.2, y), p(13.4, y)], thin);
            }
        }
        Icon::Star | Icon::StarOutline => {
            let mut pts = Vec::with_capacity(10);
            for i in 0..10 {
                let a = -std::f32::consts::FRAC_PI_2 + i as f32 * std::f32::consts::PI / 5.0;
                let r = if i % 2 == 0 { 5.5 } else { 2.4 };
                pts.push(p(8.0 + r * a.cos(), 8.3 + r * a.sin()));
            }
            if icon == Icon::Star {
                painter.add(Shape::convex_polygon(pts, color, Stroke::NONE));
            } else {
                painter.add(Shape::closed_line(pts, thin));
            }
        }
        Icon::Info => {
            painter.circle_stroke(p(8.0, 8.0), 5.0 * s / 16.0, stroke);
            painter.circle_filled(p(8.0, 5.2), 0.85 * s / 16.0, color);
            painter.line_segment([p(8.0, 7.6), p(8.0, 11.2)], stroke);
        }
        Icon::Gear => {
            let c = p(8.0, 8.0);
            painter.circle_stroke(c, 2.6 * s / 16.0, stroke);
            for i in 0..8 {
                let a = i as f32 * std::f32::consts::TAU / 8.0;
                painter.line_segment(
                    [
                        Pos2::new(c.x + 3.9 * s / 16.0 * a.cos(), c.y + 3.9 * s / 16.0 * a.sin()),
                        Pos2::new(c.x + 5.9 * s / 16.0 * a.cos(), c.y + 5.9 * s / 16.0 * a.sin()),
                    ],
                    stroke,
                );
            }
        }
        Icon::Terminal => {
            painter.rect_stroke(
                Rect::from_min_max(p(2.0, 3.2), p(14.0, 12.8)),
                Rounding::same(1.5),
                stroke,
            );
            painter.add(Shape::line(vec![p(5.0, 6.4), p(7.4, 8.0), p(5.0, 9.6)], thin));
            painter.line_segment([p(8.8, 9.8), p(11.4, 9.8)], thin);
        }
        Icon::Cpu => {
            painter.rect_stroke(
                Rect::from_min_max(p(4.0, 4.0), p(12.0, 12.0)),
                Rounding::same(1.2),
                stroke,
            );
            painter.rect_filled(
                Rect::from_min_max(p(6.6, 6.6), p(9.4, 9.4)),
                Rounding::same(0.8),
                color,
            );
            for v in [6.4, 9.6] {
                painter.line_segment([p(v, 1.6), p(v, 4.0)], thin);
                painter.line_segment([p(v, 12.0), p(v, 14.4)], thin);
                painter.line_segment([p(1.6, v), p(4.0, v)], thin);
                painter.line_segment([p(12.0, v), p(14.4, v)], thin);
            }
        }
        Icon::Gpu => {
            painter.rect_stroke(
                Rect::from_min_max(p(2.2, 4.4), p(13.8, 11.6)),
                Rounding::same(1.2),
                stroke,
            );
            painter.circle_stroke(p(8.0, 8.0), 2.0 * s / 16.0, thin);
            painter.line_segment([p(5.2, 13.4), p(10.8, 13.4)], thin);
        }
        Icon::Memory => {
            painter.rect_stroke(
                Rect::from_min_max(p(1.8, 5.2), p(14.2, 10.8)),
                Rounding::same(1.0),
                stroke,
            );
            for x in [5.0, 8.0, 11.0] {
                painter.line_segment([p(x, 5.2), p(x, 10.8)], thin);
            }
        }
        Icon::Activity => {
            painter.add(Shape::line(
                vec![
                    p(1.8, 9.2),
                    p(5.0, 9.2),
                    p(6.6, 4.6),
                    p(9.0, 11.8),
                    p(10.8, 7.0),
                    p(14.2, 7.0),
                ],
                stroke,
            ));
        }
        Icon::Gamepad => {
            painter.rect_stroke(
                Rect::from_min_max(p(1.4, 5.0), p(14.6, 11.6)),
                Rounding::same(3.0),
                stroke,
            );
            painter.line_segment([p(4.6, 7.2), p(4.6, 9.8)], thin);
            painter.line_segment([p(3.3, 8.5), p(5.9, 8.5)], thin);
            painter.circle_filled(p(10.6, 7.6), 0.9 * s / 16.0, color);
            painter.circle_filled(p(12.2, 9.4), 0.9 * s / 16.0, color);
        }
        Icon::Volume => {
            painter.add(Shape::convex_polygon(
                vec![
                    p(2.4, 6.2),
                    p(5.0, 6.2),
                    p(8.2, 3.4),
                    p(8.2, 12.6),
                    p(5.0, 9.8),
                    p(2.4, 9.8),
                ],
                color,
                Stroke::NONE,
            ));
            painter.circle_stroke(p(8.2, 8.0), 2.6 * s / 16.0, thin);
            painter.circle_stroke(p(8.2, 8.0), 4.6 * s / 16.0, thin);
        }
        Icon::Fullscreen => {
            let corners = [
                [(2.4, 6.2), (2.4, 2.4), (6.2, 2.4)],
                [(9.8, 2.4), (13.6, 2.4), (13.6, 6.2)],
                [(2.4, 9.8), (2.4, 13.6), (6.2, 13.6)],
                [(9.8, 13.6), (13.6, 13.6), (13.6, 9.8)],
            ];
            for corner in corners {
                painter.add(Shape::line(
                    corner.iter().map(|(x, y)| p(*x, *y)).collect(),
                    stroke,
                ));
            }
        }
        Icon::Close => {
            painter.line_segment([p(4.4, 4.4), p(11.6, 11.6)], stroke);
            painter.line_segment([p(11.6, 4.4), p(4.4, 11.6)], stroke);
        }
        Icon::Plus => {
            painter.line_segment([p(8.0, 4.0), p(8.0, 12.0)], stroke);
            painter.line_segment([p(4.0, 8.0), p(12.0, 8.0)], stroke);
        }
        Icon::Minus => {
            painter.line_segment([p(4.0, 8.0), p(12.0, 8.0)], stroke);
        }
        Icon::Camera => {
            painter.rect_stroke(
                Rect::from_min_max(p(2.0, 5.6), p(14.0, 12.6)),
                Rounding::same(1.5),
                stroke,
            );
            painter.circle_stroke(p(8.0, 9.1), 2.1 * s / 16.0, thin);
            painter.add(Shape::line(
                vec![p(5.8, 5.6), p(6.8, 3.6), p(9.2, 3.6), p(10.2, 5.6)],
                thin,
            ));
        }
        Icon::Clock => {
            painter.circle_stroke(p(8.0, 8.0), 5.0 * s / 16.0, stroke);
            painter.add(Shape::line(vec![p(8.0, 4.8), p(8.0, 8.2), p(10.4, 9.6)], thin));
        }
        Icon::ChevronDown => {
            painter.add(Shape::line(vec![p(4.6, 6.6), p(8.0, 10.0), p(11.4, 6.6)], stroke));
        }
        Icon::ChevronRight => {
            painter.add(Shape::line(vec![p(6.6, 4.6), p(10.0, 8.0), p(6.6, 11.4)], stroke));
        }
        Icon::Trash => {
            painter.rect_stroke(
                Rect::from_min_max(p(4.2, 5.0), p(11.8, 13.0)),
                Rounding::same(1.2),
                stroke,
            );
            painter.line_segment([p(2.8, 5.0), p(13.2, 5.0)], stroke);
            painter.line_segment([p(6.4, 3.0), p(9.6, 3.0)], thin);
            painter.line_segment([p(7.0, 7.4), p(7.0, 10.8)], thin);
            painter.line_segment([p(9.0, 7.4), p(9.0, 10.8)], thin);
        }
        Icon::Sliders => {
            for (y, knob) in [(4.6, 10.4), (8.0, 6.2), (11.4, 9.0)] {
                painter.line_segment([p(2.4, y), p(13.6, y)], thin);
                painter.circle_filled(p(knob, y), 1.7 * s / 16.0, color);
            }
        }
        Icon::Save => {
            painter.line_segment([p(8.0, 3.2), p(8.0, 9.6)], stroke);
            painter.add(Shape::line(vec![p(5.0, 6.8), p(8.0, 9.9), p(11.0, 6.8)], stroke));
            painter.line_segment([p(3.4, 12.6), p(12.6, 12.6)], thin);
        }
        Icon::Load => {
            painter.line_segment([p(8.0, 9.9), p(8.0, 3.4)], stroke);
            painter.add(Shape::line(vec![p(5.0, 6.4), p(8.0, 3.2), p(11.0, 6.4)], stroke));
            painter.line_segment([p(3.4, 12.6), p(12.6, 12.6)], thin);
        }
        Icon::Shield => {
            painter.add(Shape::closed_line(
                vec![
                    p(8.0, 2.4),
                    p(13.6, 4.6),
                    p(13.6, 8.6),
                    p(8.0, 13.6),
                    p(2.4, 8.6),
                    p(2.4, 4.6),
                ],
                stroke,
            ));
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum BtnKind {
    Normal,
    Accent,
    Ghost,
    Danger,
}

/// Text button with an optional leading icon, painted from the design tokens
/// instead of the stock egui widget style.
pub fn button(
    ui: &mut Ui,
    icon: Option<Icon>,
    label: &str,
    kind: BtnKind,
    enabled: bool,
) -> Response {
    let text_color = if enabled {
        match kind {
            BtnKind::Accent => Palette::ON_ACCENT,
            BtnKind::Danger => Palette::ERROR,
            _ => Palette::TEXT_PRIMARY,
        }
    } else {
        Palette::TEXT_DISABLED
    };

    let font = FontId::proportional(FontSize::BODY - 0.5);
    let galley = ui.painter().layout_no_wrap(label.to_owned(), font, text_color);

    let icon_size = 14.0;
    let icon_w = if icon.is_some() { icon_size } else { 0.0 };
    let gap = if icon.is_some() && !label.is_empty() { 6.0 } else { 0.0 };
    let pad = if label.is_empty() { 8.0 } else { 14.0 };
    let width = (pad * 2.0 + icon_w + gap + galley.size().x).max(Metrics::CONTROL);
    let height = Metrics::CONTROL;

    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, height), sense);

    let hover = if enabled {
        ui.ctx()
            .animate_bool_with_time(resp.id.with("hover"), resp.hovered(), 0.12)
    } else {
        0.0
    };
    let pressed = enabled && resp.is_pointer_button_down_on();

    let (mut fill, mut border) = match kind {
        BtnKind::Normal => (
            mix(Palette::BG_CARD, Palette::BG_HOVER, hover),
            mix(Palette::BORDER, Palette::BORDER_BRIGHT, hover),
        ),
        BtnKind::Ghost => (
            mix(Color32::TRANSPARENT, Palette::BG_HOVER, hover),
            Color32::TRANSPARENT,
        ),
        BtnKind::Accent => (
            mix(Palette::ACCENT, Palette::ACCENT_HOVER, hover),
            Color32::TRANSPARENT,
        ),
        BtnKind::Danger => (
            mix(Palette::BG_CARD, Palette::ERROR.gamma_multiply(0.14), hover),
            mix(Palette::BORDER, Palette::ERROR.gamma_multiply(0.45), hover),
        ),
    };
    if pressed {
        fill = match kind {
            BtnKind::Accent => Palette::ACCENT_PRESSED,
            _ => Palette::BG_ACTIVE,
        };
    }
    if !enabled {
        fill = Palette::BG_WIDGET.gamma_multiply(0.55);
        border = Palette::BORDER_SUBTLE;
    }

    let painter = ui.painter();
    painter.rect_filled(rect, Radii::MD, fill);
    if border != Color32::TRANSPARENT {
        painter.rect_stroke(rect, Radii::MD, Stroke::new(1.0_f32, border));
    }

    let content_w = icon_w + gap + galley.size().x;
    let x0 = rect.center().x - content_w / 2.0;
    if let Some(ic) = icon {
        let ir = Rect::from_center_size(
            Pos2::new(x0 + icon_size / 2.0, rect.center().y),
            Vec2::splat(icon_size),
        );
        paint(painter, ir, ic, text_color, 1.4);
    }
    painter.galley(
        Pos2::new(x0 + icon_w + gap, rect.center().y - galley.size().y / 2.0),
        galley,
        text_color,
    );

    if enabled {
        resp.on_hover_cursor(CursorIcon::PointingHand)
    } else {
        resp
    }
}

/// Square icon-only button, used for compact chrome controls.
pub fn icon_button(ui: &mut Ui, icon: Icon, active: bool, tooltip: &str) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(Metrics::CONTROL), Sense::click());
    let hover = ui
        .ctx()
        .animate_bool_with_time(resp.id.with("hover"), resp.hovered(), 0.12);

    let fill = if active {
        Palette::ACCENT_DIM
    } else {
        mix(Color32::TRANSPARENT, Palette::BG_HOVER, hover)
    };
    let color = if active {
        Palette::ACCENT_BRIGHT
    } else {
        Palette::TEXT_SECONDARY
    };

    let painter = ui.painter();
    if fill != Color32::TRANSPARENT {
        painter.rect_filled(rect, Radii::MD, fill);
    }
    if active {
        painter.rect_stroke(rect, Radii::MD, Stroke::new(1.0_f32, Palette::ACCENT));
    }
    paint(painter, rect.shrink(6.0), icon, color, 1.4);

    resp.on_hover_text(tooltip)
        .on_hover_cursor(CursorIcon::PointingHand)
}

/// Vertical rule that separates groups of toolbar buttons.
pub fn separator(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(1.0, 18.0), Sense::hover());
    ui.painter()
        .rect_filled(rect, Rounding::ZERO, Palette::BORDER);
    ui.add_space(Spacing::XS);
}
