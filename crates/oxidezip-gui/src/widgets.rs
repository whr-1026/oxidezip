//! Tactile interactive widget kit: smooth animated rounded-pill hover/press states,
//! vivid crimson close/danger feedback, segmented mode capsule, crisp monochrome vector icons,
//! custom draggable modal chrome, and borderless window edge resize handles.

use crate::config::AppMode;
use crate::theme::Palette;
use egui::epaint::Shadow;
use egui::{
    Align2, Color32, CornerRadius, CursorIcon, FontId, Frame, Id, Layout, Margin, Painter, Pos2,
    Rect, ResizeDirection, Response, Sense, Stroke, StrokeKind, Vec2, ViewportCommand, Window,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IconKind {
    Logo,
    Open,
    Compress,
    Extract,
    Bolt,
    Add,
    Test,
    Trash,
    Convert,
    Hash,
    Gauge,
    Settings,
    Sun,
    Moon,
    Search,
    ArrowUp,
    WinMin,
    WinMax,
    WinRestore,
    WinClose,
    Folder,
    File,
}

#[inline]
pub fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let mix = |x: u8, y: u8| -> u8 { ((x as f32) + ((y as f32) - (x as f32)) * t).round() as u8 };
    Color32::from_rgba_unmultiplied(
        mix(a.r(), b.r()),
        mix(a.g(), b.g()),
        mix(a.b(), b.b()),
        mix(a.a(), b.a()),
    )
}

pub fn draw_icon(painter: &Painter, kind: IconKind, center: Pos2, size: f32, color: Color32) {
    let s = size * 0.5;
    let st = Stroke::new((size * 0.095).max(1.2), color);
    let c = center;

    match kind {
        IconKind::Logo => {
            let r = Rect::from_center_size(c, Vec2::splat(size * 0.92));
            painter.rect_filled(r, CornerRadius::same(4), color);
            let inner = Stroke::new(1.3, Color32::WHITE);
            let y_top = c.y - s * 0.42;
            let y_bot = c.y + s * 0.42;
            painter.line_segment([Pos2::new(c.x, y_top), Pos2::new(c.x, y_bot)], inner);
            for i in -1..=1 {
                let y = c.y + (i as f32) * (s * 0.28);
                let x1 = c.x - s * 0.22;
                let x2 = c.x + s * 0.22;
                painter.line_segment([Pos2::new(x1, y), Pos2::new(x2, y)], inner);
            }
        }
        IconKind::Folder => {
            let body = Rect::from_min_max(
                Pos2::new(c.x - s * 0.85, c.y - s * 0.35),
                Pos2::new(c.x + s * 0.85, c.y + s * 0.68),
            );
            painter.rect_stroke(body, CornerRadius::same(2), st, StrokeKind::Middle);
            let tab = [
                Pos2::new(c.x - s * 0.85, c.y - s * 0.35),
                Pos2::new(c.x - s * 0.85, c.y - s * 0.68),
                Pos2::new(c.x - s * 0.18, c.y - s * 0.68),
                Pos2::new(c.x + s * 0.05, c.y - s * 0.35),
            ];
            painter.line(tab.to_vec(), st);
        }
        IconKind::File => {
            let fold = s * 0.38;
            let pts = vec![
                Pos2::new(c.x - s * 0.65, c.y - s * 0.82),
                Pos2::new(c.x + s * 0.65 - fold, c.y - s * 0.82),
                Pos2::new(c.x + s * 0.65, c.y - s * 0.82 + fold),
                Pos2::new(c.x + s * 0.65, c.y + s * 0.82),
                Pos2::new(c.x - s * 0.65, c.y + s * 0.82),
                Pos2::new(c.x - s * 0.65, c.y - s * 0.82),
            ];
            painter.line(pts, st);
            painter.line(
                vec![
                    Pos2::new(c.x + s * 0.65 - fold, c.y - s * 0.82),
                    Pos2::new(c.x + s * 0.65 - fold, c.y - s * 0.82 + fold),
                    Pos2::new(c.x + s * 0.65, c.y - s * 0.82 + fold),
                ],
                st,
            );
        }
        IconKind::Open => {
            draw_icon(painter, IconKind::Folder, c, size, color);
            let arrow_y = c.y + s * 0.12;
            painter.line_segment(
                [
                    Pos2::new(c.x - s * 0.3, arrow_y),
                    Pos2::new(c.x + s * 0.3, arrow_y),
                ],
                st,
            );
        }
        IconKind::Compress => {
            let box_r = Rect::from_center_size(c, Vec2::splat(size * 0.78));
            painter.rect_stroke(box_r, CornerRadius::same(2), st, StrokeKind::Middle);
            painter.line_segment(
                [Pos2::new(c.x, box_r.top()), Pos2::new(c.x, box_r.bottom())],
                st,
            );
            painter.line_segment(
                [
                    Pos2::new(c.x - s * 0.28, c.y - s * 0.12),
                    Pos2::new(c.x, c.y + s * 0.22),
                ],
                st,
            );
            painter.line_segment(
                [
                    Pos2::new(c.x + s * 0.28, c.y - s * 0.12),
                    Pos2::new(c.x, c.y + s * 0.22),
                ],
                st,
            );
        }
        IconKind::Extract => {
            // Tray bottom + upward arrow
            painter.line(
                vec![
                    Pos2::new(c.x - s * 0.78, c.y + s * 0.25),
                    Pos2::new(c.x - s * 0.78, c.y + s * 0.76),
                    Pos2::new(c.x + s * 0.78, c.y + s * 0.76),
                    Pos2::new(c.x + s * 0.78, c.y + s * 0.25),
                ],
                st,
            );
            painter.line_segment(
                [
                    Pos2::new(c.x, c.y + s * 0.38),
                    Pos2::new(c.x, c.y - s * 0.75),
                ],
                st,
            );
            painter.line_segment(
                [
                    Pos2::new(c.x - s * 0.38, c.y - s * 0.32),
                    Pos2::new(c.x, c.y - s * 0.75),
                ],
                st,
            );
            painter.line_segment(
                [
                    Pos2::new(c.x + s * 0.38, c.y - s * 0.32),
                    Pos2::new(c.x, c.y - s * 0.75),
                ],
                st,
            );
        }
        IconKind::Bolt => {
            let pts = vec![
                Pos2::new(c.x + s * 0.16, c.y - s * 0.85),
                Pos2::new(c.x - s * 0.56, c.y + s * 0.06),
                Pos2::new(c.x + s * 0.05, c.y + s * 0.06),
                Pos2::new(c.x - s * 0.18, c.y + s * 0.85),
                Pos2::new(c.x + s * 0.56, c.y - s * 0.08),
                Pos2::new(c.x - s * 0.05, c.y - s * 0.08),
                Pos2::new(c.x + s * 0.16, c.y - s * 0.85),
            ];
            painter.line(pts, st);
        }
        IconKind::Add => {
            painter.line_segment(
                [
                    Pos2::new(c.x - s * 0.68, c.y),
                    Pos2::new(c.x + s * 0.68, c.y),
                ],
                st,
            );
            painter.line_segment(
                [
                    Pos2::new(c.x, c.y - s * 0.68),
                    Pos2::new(c.x, c.y + s * 0.68),
                ],
                st,
            );
        }
        IconKind::Test => {
            let r = Rect::from_center_size(c, Vec2::splat(size * 0.8));
            painter.circle_stroke(c, r.width() * 0.48, st);
            painter.line(
                vec![
                    Pos2::new(c.x - s * 0.36, c.y + s * 0.02),
                    Pos2::new(c.x - s * 0.08, c.y + s * 0.32),
                    Pos2::new(c.x + s * 0.4, c.y - s * 0.28),
                ],
                st,
            );
        }
        IconKind::Trash => {
            painter.line_segment(
                [
                    Pos2::new(c.x - s * 0.72, c.y - s * 0.42),
                    Pos2::new(c.x + s * 0.72, c.y - s * 0.42),
                ],
                st,
            );
            painter.line_segment(
                [
                    Pos2::new(c.x - s * 0.28, c.y - s * 0.72),
                    Pos2::new(c.x + s * 0.28, c.y - s * 0.72),
                ],
                st,
            );
            let body = Rect::from_min_max(
                Pos2::new(c.x - s * 0.54, c.y - s * 0.42),
                Pos2::new(c.x + s * 0.54, c.y + s * 0.76),
            );
            painter.rect_stroke(body, CornerRadius::same(1), st, StrokeKind::Middle);
            painter.line_segment(
                [
                    Pos2::new(c.x - s * 0.18, c.y - s * 0.12),
                    Pos2::new(c.x - s * 0.18, c.y + s * 0.46),
                ],
                st,
            );
            painter.line_segment(
                [
                    Pos2::new(c.x + s * 0.18, c.y - s * 0.12),
                    Pos2::new(c.x + s * 0.18, c.y + s * 0.46),
                ],
                st,
            );
        }
        IconKind::Convert => {
            // Left-right swap arrows
            let y1 = c.y - s * 0.28;
            let y2 = c.y + s * 0.28;
            painter.line_segment(
                [Pos2::new(c.x - s * 0.65, y1), Pos2::new(c.x + s * 0.65, y1)],
                st,
            );
            painter.line_segment(
                [
                    Pos2::new(c.x + s * 0.35, y1 - s * 0.26),
                    Pos2::new(c.x + s * 0.65, y1),
                ],
                st,
            );
            painter.line_segment(
                [Pos2::new(c.x + s * 0.65, y2), Pos2::new(c.x - s * 0.65, y2)],
                st,
            );
            painter.line_segment(
                [
                    Pos2::new(c.x - s * 0.35, y2 + s * 0.26),
                    Pos2::new(c.x - s * 0.65, y2),
                ],
                st,
            );
        }
        IconKind::Hash => {
            for off in [-s * 0.28, s * 0.28] {
                painter.line_segment(
                    [
                        Pos2::new(c.x + off, c.y - s * 0.68),
                        Pos2::new(c.x + off, c.y + s * 0.68),
                    ],
                    st,
                );
                painter.line_segment(
                    [
                        Pos2::new(c.x - s * 0.68, c.y + off),
                        Pos2::new(c.x + s * 0.68, c.y + off),
                    ],
                    st,
                );
            }
        }
        IconKind::Gauge => {
            let r = s * 0.78;
            painter.circle_stroke(c, r, st);
            painter.line_segment([c, Pos2::new(c.x + s * 0.42, c.y - s * 0.38)], st);
            painter.circle_filled(c, (size * 0.08).max(1.2), color);
        }
        IconKind::Settings => {
            // Clean 3-horizontal sliders icon (razor sharp at small DPI, zero jagged gear teeth)
            for (i, knob_x) in [c.x - s * 0.28, c.x + s * 0.32, c.x - s * 0.08]
                .into_iter()
                .enumerate()
            {
                let y = c.y + ((i as f32) - 1.0) * (s * 0.54);
                painter.line_segment(
                    [Pos2::new(c.x - s * 0.78, y), Pos2::new(c.x + s * 0.78, y)],
                    st,
                );
                painter.circle_filled(Pos2::new(knob_x, y), (s * 0.22).max(1.8), color);
            }
        }
        IconKind::Sun => {
            let inner = s * 0.36;
            painter.circle_stroke(c, inner, st);
            for k in 0..8 {
                let ang = (k as f32) * std::f32::consts::FRAC_PI_4;
                let (sn, cs) = ang.sin_cos();
                painter.line_segment(
                    [
                        Pos2::new(c.x + cs * s * 0.58, c.y + sn * s * 0.58),
                        Pos2::new(c.x + cs * s * 0.85, c.y + sn * s * 0.85),
                    ],
                    st,
                );
            }
        }
        IconKind::Moon => {
            // Crisp closed crescent moon drawn from outer + inner circular arcs
            let r_out = s * 0.78;
            let r_in = s * 0.62;
            let offset = Pos2::new(c.x + s * 0.34, c.y - s * 0.24);
            let mut pts: Vec<Pos2> = Vec::with_capacity(28);
            let a0 = 0.25f32;
            let a1 = std::f32::consts::TAU - 1.35;
            for i in 0..=14 {
                let t = i as f32 / 14.0;
                let ang = a0 + (a1 - a0) * t;
                pts.push(Pos2::new(c.x + ang.cos() * r_out, c.y + ang.sin() * r_out));
            }
            let b0 = std::f32::consts::PI + 0.55;
            let b1 = 1.65f32;
            for i in 0..=10 {
                let t = i as f32 / 10.0;
                let ang = b0 + (b1 - b0) * t;
                pts.push(Pos2::new(
                    offset.x + ang.cos() * r_in,
                    offset.y + ang.sin() * r_in,
                ));
            }
            pts.push(pts[0]);
            painter.line(pts, st);
        }
        IconKind::Search => {
            let lens_c = Pos2::new(c.x - s * 0.14, c.y - s * 0.14);
            painter.circle_stroke(lens_c, s * 0.48, st);
            painter.line_segment(
                [
                    Pos2::new(c.x + s * 0.22, c.y + s * 0.22),
                    Pos2::new(c.x + s * 0.72, c.y + s * 0.72),
                ],
                st,
            );
        }
        IconKind::ArrowUp => {
            painter.line_segment(
                [
                    Pos2::new(c.x, c.y + s * 0.68),
                    Pos2::new(c.x, c.y - s * 0.64),
                ],
                st,
            );
            painter.line_segment(
                [
                    Pos2::new(c.x - s * 0.44, c.y - s * 0.18),
                    Pos2::new(c.x, c.y - s * 0.64),
                ],
                st,
            );
            painter.line_segment(
                [
                    Pos2::new(c.x + s * 0.44, c.y - s * 0.18),
                    Pos2::new(c.x, c.y - s * 0.64),
                ],
                st,
            );
        }
        IconKind::WinMin => {
            painter.line_segment(
                [
                    Pos2::new(c.x - s * 0.62, c.y + s * 0.08),
                    Pos2::new(c.x + s * 0.62, c.y + s * 0.08),
                ],
                st,
            );
        }
        IconKind::WinMax => {
            let r = Rect::from_center_size(c, Vec2::splat(size * 0.66));
            painter.rect_stroke(r, CornerRadius::same(2), st, StrokeKind::Middle);
        }
        IconKind::WinRestore => {
            let front = Rect::from_min_max(
                Pos2::new(c.x - s * 0.62, c.y - s * 0.34),
                Pos2::new(c.x + s * 0.36, c.y + s * 0.64),
            );
            painter.rect_stroke(front, CornerRadius::same(2), st, StrokeKind::Middle);
            painter.line(
                vec![
                    Pos2::new(c.x - s * 0.28, c.y - s * 0.34),
                    Pos2::new(c.x - s * 0.28, c.y - s * 0.64),
                    Pos2::new(c.x + s * 0.64, c.y - s * 0.64),
                    Pos2::new(c.x + s * 0.64, c.y + s * 0.32),
                    Pos2::new(c.x + s * 0.36, c.y + s * 0.32),
                ],
                st,
            );
        }
        IconKind::WinClose => {
            let d = s * 0.54;
            painter.line_segment(
                [Pos2::new(c.x - d, c.y - d), Pos2::new(c.x + d, c.y + d)],
                st,
            );
            painter.line_segment(
                [Pos2::new(c.x + d, c.y - d), Pos2::new(c.x - d, c.y + d)],
                st,
            );
        }
    }
}

/// Frameless icon button with smooth animated rounded-pill hover feedback.
/// When `danger_hover` is true, hover morphs smoothly into a vivid crimson pill with white icon.
pub fn icon_button(
    ui: &mut egui::Ui,
    id: impl egui::AsIdSalt,
    palette: Palette,
    icon: IconKind,
    size: Vec2,
    danger_hover: bool,
    tooltip: &str,
) -> Response {
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let hovered = resp.hovered();
    let down = resp.is_pointer_button_down_on();
    if hovered {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }

    let anim_id = ui.make_persistent_id(id);
    let hover_t = ui.ctx().animate_bool_responsive(anim_id, hovered);
    let press_t = ui
        .ctx()
        .animate_bool_responsive(anim_id.with("press"), down);

    let (bg, fg) = if danger_hover {
        let base_fg = lerp_color(palette.text_muted, palette.text_primary, 0.55);
        let fill = lerp_color(
            Color32::TRANSPARENT,
            lerp_color(palette.danger, palette.danger_active, press_t),
            hover_t,
        );
        let icon_col = lerp_color(base_fg, Color32::WHITE, hover_t);
        (fill, icon_col)
    } else {
        let fill = lerp_color(
            Color32::TRANSPARENT,
            lerp_color(palette.bg_hover, palette.bg_active, press_t),
            hover_t,
        );
        let icon_col = lerp_color(palette.text_muted, palette.text_primary, hover_t);
        (fill, icon_col)
    };

    if hover_t > 0.01 {
        let rad = if danger_hover { 8 } else { 7 };
        ui.painter().rect_filled(rect, CornerRadius::same(rad), bg);
        if !danger_hover && !palette.is_dark {
            ui.painter().rect_stroke(
                rect,
                CornerRadius::same(rad),
                Stroke::new(
                    1.0,
                    lerp_color(Color32::TRANSPARENT, palette.border_hover, hover_t * 0.7),
                ),
                StrokeKind::Inside,
            );
        }
    }

    let icon_sz = size.y.min(size.x) * 0.48;
    draw_icon(ui.painter(), icon, rect.center(), icon_sz, fg);

    if tooltip.is_empty() {
        resp
    } else {
        resp.on_hover_text(tooltip)
    }
}

/// Frameless toolbar button: transparent at rest, fades smoothly into a rounded hover pill.
pub fn ghost_button(
    ui: &mut egui::Ui,
    id: impl egui::AsIdSalt,
    palette: Palette,
    icon: Option<IconKind>,
    label: &str,
    enabled: bool,
) -> Response {
    let font = FontId::proportional(12.5);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_string(), font, Color32::WHITE);
    let icon_w = if icon.is_some() { 18.0 } else { 0.0 };
    let pad_x = 10.0;
    let width = pad_x * 2.0 + icon_w + galley.size().x;
    let height = 28.0;

    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, height), sense);
    let hovered = enabled && resp.hovered();
    let down = enabled && resp.is_pointer_button_down_on();
    if hovered {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }

    let anim_id = ui.make_persistent_id(id);
    let hover_t = ui.ctx().animate_bool_responsive(anim_id, hovered);
    let press_t = ui
        .ctx()
        .animate_bool_responsive(anim_id.with("press"), down);

    if hover_t > 0.01 {
        let fill = lerp_color(
            Color32::TRANSPARENT,
            lerp_color(palette.bg_hover, palette.bg_active, press_t),
            hover_t,
        );
        ui.painter().rect_filled(rect, CornerRadius::same(7), fill);
        let bcol = lerp_color(Color32::TRANSPARENT, palette.border_hover, hover_t * 0.75);
        ui.painter().rect_stroke(
            rect,
            CornerRadius::same(7),
            Stroke::new(1.0, bcol),
            StrokeKind::Inside,
        );
    }

    let fg = if enabled {
        lerp_color(palette.text_primary, palette.accent, hover_t * 0.15)
    } else {
        palette.text_muted.gamma_multiply(0.55)
    };

    let mut x = rect.left() + pad_x;
    if let Some(kind) = icon {
        let ic = Pos2::new(x + 6.5, rect.center().y);
        draw_icon(ui.painter(), kind, ic, 13.5, fg);
        x += icon_w;
    }
    let text_pos = Pos2::new(x, rect.center().y - galley.size().y * 0.5);
    ui.painter()
        .galley_with_override_text_color(text_pos, galley, fg);
    resp
}

/// Danger toolbar / modal button: morphs smoothly into a vivid crimson rounded pill on hover.
pub fn danger_button(
    ui: &mut egui::Ui,
    id: impl egui::AsIdSalt,
    palette: Palette,
    icon: Option<IconKind>,
    label: &str,
    enabled: bool,
    solid_at_rest: bool,
) -> Response {
    let font = FontId::proportional(12.5);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_string(), font, Color32::WHITE);
    let icon_w = if icon.is_some() { 18.0 } else { 0.0 };
    let pad_x = 12.0;
    let width =
        (pad_x * 2.0 + icon_w + galley.size().x).max(if solid_at_rest { 76.0 } else { 0.0 });
    let height = 28.0;

    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, height), sense);
    let hovered = enabled && resp.hovered();
    let down = enabled && resp.is_pointer_button_down_on();
    if hovered {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }

    let anim_id = ui.make_persistent_id(id);
    let hover_t = ui.ctx().animate_bool_responsive(anim_id, hovered);
    let press_t = ui
        .ctx()
        .animate_bool_responsive(anim_id.with("press"), down);

    let (fill, fg) = if !enabled {
        (Color32::TRANSPARENT, palette.text_muted.gamma_multiply(0.5))
    } else if solid_at_rest {
        (
            lerp_color(
                palette.danger,
                palette.danger_active,
                press_t.max(hover_t * 0.25),
            ),
            Color32::WHITE,
        )
    } else {
        (
            lerp_color(
                Color32::TRANSPARENT,
                lerp_color(palette.danger, palette.danger_active, press_t),
                hover_t,
            ),
            lerp_color(palette.text_primary, Color32::WHITE, hover_t),
        )
    };

    if fill.a() > 0 {
        ui.painter().rect_filled(rect, CornerRadius::same(7), fill);
    }

    let content_w = icon_w + galley.size().x;
    let mut x = rect.center().x - content_w * 0.5;
    if let Some(kind) = icon {
        draw_icon(
            ui.painter(),
            kind,
            Pos2::new(x + 6.5, rect.center().y),
            13.5,
            fg,
        );
        x += icon_w;
    }
    let text_pos = Pos2::new(x, rect.center().y - galley.size().y * 0.5);
    ui.painter()
        .galley_with_override_text_color(text_pos, galley, fg);
    resp
}

/// Primary accent button with smooth hover lift & active press deepening.
pub fn primary_button(
    ui: &mut egui::Ui,
    id: impl egui::AsIdSalt,
    palette: Palette,
    icon: Option<IconKind>,
    label: &str,
    min_size: Vec2,
    enabled: bool,
) -> Response {
    let font = FontId::proportional(12.8);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_string(), font, Color32::WHITE);
    let icon_w = if icon.is_some() { 18.0 } else { 0.0 };
    let pad_x = 13.0;
    let width = (pad_x * 2.0 + icon_w + galley.size().x).max(min_size.x);
    let height = min_size.y.max(28.0);

    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, height), sense);
    let hovered = enabled && resp.hovered();
    let down = enabled && resp.is_pointer_button_down_on();
    if hovered {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }

    let anim_id = ui.make_persistent_id(id);
    let hover_t = ui.ctx().animate_bool_responsive(anim_id, hovered);
    let press_t = ui
        .ctx()
        .animate_bool_responsive(anim_id.with("press"), down);

    let (fill, fg, border) = if enabled {
        let base = lerp_color(palette.accent, palette.accent_hover, hover_t);
        let bg = lerp_color(base, palette.accent_active, press_t);
        let text_c = if palette.is_dark {
            Color32::from_rgb(16, 20, 24)
        } else {
            Color32::WHITE
        };
        let b = lerp_color(Color32::TRANSPARENT, palette.accent_hover, hover_t * 0.5);
        (bg, text_c, b)
    } else {
        (
            palette.bg_capsule,
            palette.text_muted.gamma_multiply(0.65),
            palette.border,
        )
    };

    ui.painter().rect_filled(rect, CornerRadius::same(7), fill);
    if border.a() > 0 {
        ui.painter().rect_stroke(
            rect,
            CornerRadius::same(7),
            Stroke::new(1.0, border),
            StrokeKind::Inside,
        );
    }

    let content_w = icon_w + galley.size().x;
    let mut x = rect.center().x - content_w * 0.5;
    if let Some(kind) = icon {
        draw_icon(
            ui.painter(),
            kind,
            Pos2::new(x + 6.5, rect.center().y),
            13.5,
            fg,
        );
        x += icon_w;
    }
    let text_pos = Pos2::new(x, rect.center().y - galley.size().y * 0.5);
    ui.painter()
        .galley_with_override_text_color(text_pos, galley, fg);
    resp
}

/// Outlined secondary button with smooth rounded-pill hover feedback.
pub fn secondary_button(
    ui: &mut egui::Ui,
    id: impl egui::AsIdSalt,
    palette: Palette,
    label: &str,
    min_size: Vec2,
    enabled: bool,
) -> Response {
    let font = FontId::proportional(12.5);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_string(), font, Color32::WHITE);
    let width = (galley.size().x + 24.0).max(min_size.x);
    let height = min_size.y.max(28.0);
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, height), sense);
    let hovered = enabled && resp.hovered();
    let down = enabled && resp.is_pointer_button_down_on();
    if hovered {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }

    let anim_id = ui.make_persistent_id(id);
    let hover_t = ui.ctx().animate_bool_responsive(anim_id, hovered);
    let press_t = ui
        .ctx()
        .animate_bool_responsive(anim_id.with("press"), down);

    let bg = lerp_color(
        palette.bg_surface,
        lerp_color(palette.bg_hover, palette.bg_active, press_t),
        hover_t,
    );
    let border = lerp_color(palette.border, palette.border_hover, hover_t);
    let fg = if enabled {
        palette.text_primary
    } else {
        palette.text_muted.gamma_multiply(0.55)
    };

    ui.painter().rect_filled(rect, CornerRadius::same(7), bg);
    ui.painter().rect_stroke(
        rect,
        CornerRadius::same(7),
        Stroke::new(1.0, border),
        StrokeKind::Inside,
    );
    let text_pos = rect.center() - galley.size() * 0.5;
    ui.painter()
        .galley_with_override_text_color(text_pos, galley, fg);
    resp
}

/// Recessed segmented pill capsule (`客户 | 开发`) inspired directly by Image 2's `5H | 7D` capsule.
pub fn segmented_mode_pill(
    ui: &mut egui::Ui,
    palette: Palette,
    current: AppMode,
) -> Option<AppMode> {
    let seg_w = 42.0;
    let total_w = seg_w * 2.0 + 4.0;
    let height = 24.0;
    let (outer, _) = ui.allocate_exact_size(Vec2::new(total_w, height), Sense::hover());

    ui.painter()
        .rect_filled(outer, CornerRadius::same(12), palette.bg_capsule);
    ui.painter().rect_stroke(
        outer,
        CornerRadius::same(12),
        Stroke::new(1.0, palette.border),
        StrokeKind::Inside,
    );

    let mut chosen = None;
    for (idx, (mode, label)) in [(AppMode::Customer, "客户"), (AppMode::Developer, "开发")]
        .into_iter()
        .enumerate()
    {
        let seg_rect = Rect::from_min_size(
            Pos2::new(outer.left() + 2.0 + (idx as f32) * seg_w, outer.top() + 2.0),
            Vec2::new(seg_w, height - 4.0),
        );
        let resp = ui.interact(
            seg_rect,
            ui.make_persistent_id(("mode_seg", idx)),
            Sense::click(),
        );
        let is_active = current == mode;
        let hovered = resp.hovered();
        if hovered {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }

        let hover_t = ui.ctx().animate_bool_responsive(
            ui.make_persistent_id(("mode_seg_hov", idx)),
            hovered && !is_active,
        );
        let active_t = ui
            .ctx()
            .animate_bool_responsive(ui.make_persistent_id(("mode_seg_act", idx)), is_active);

        if active_t > 0.01 {
            let bg = lerp_color(Color32::TRANSPARENT, palette.bg_capsule_active, active_t);
            ui.painter()
                .rect_filled(seg_rect, CornerRadius::same(10), bg);
        } else if hover_t > 0.01 {
            let bg = lerp_color(Color32::TRANSPARENT, palette.bg_hover, hover_t);
            ui.painter()
                .rect_filled(seg_rect, CornerRadius::same(10), bg);
        }

        let fg = if is_active {
            palette.text_primary
        } else {
            lerp_color(palette.text_muted, palette.text_primary, hover_t)
        };
        let font = FontId::proportional(11.5);
        let galley = ui.painter().layout_no_wrap(label.to_string(), font, fg);
        ui.painter().galley_with_override_text_color(
            seg_rect.center() - galley.size() * 0.5,
            galley,
            fg,
        );

        if resp
            .on_hover_text(if mode == AppMode::Customer {
                "切换到客户模式（简洁易用）"
            } else {
                "切换到开发模式（全部专业工具）"
            })
            .clicked()
            && !is_active
        {
            chosen = Some(mode);
        }
    }
    chosen
}

/// Custom tactile modal window with rounded frame, soft elevation shadow,
/// and vivid crimson rounded-pill `×` close button matching Image 2.
#[allow(clippy::too_many_arguments)]
pub fn show_modal(
    ctx: &egui::Context,
    id: &'static str,
    title: &str,
    palette: Palette,
    width: f32,
    resizable: bool,
    open: &mut bool,
    add_contents: impl FnOnce(&mut egui::Ui),
) {
    if !*open {
        return;
    }
    let mut keep_open = *open;
    let frame = Frame::new()
        .fill(palette.bg_chrome)
        .stroke(Stroke::new(1.0, palette.border))
        .corner_radius(CornerRadius::same(10))
        .shadow(Shadow {
            offset: [0, 10],
            blur: 28,
            spread: 0,
            color: palette.modal_shadow,
        })
        .inner_margin(Margin::ZERO);

    Window::new(title)
        .id(Id::unique(id))
        .title_bar(false)
        .collapsible(false)
        .resizable(resizable)
        .default_width(width)
        .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
        .frame(frame)
        .show(ctx, |ui| {
            // Custom 38px header bar with bold title and red-pill animated close button
            Frame::new()
                .fill(palette.bg_chrome)
                .inner_margin(Margin::symmetric(14, 6))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            egui::RichText::new(title)
                                .size(13.5)
                                .strong()
                                .color(palette.text_primary),
                        );
                        ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                            if icon_button(
                                ui,
                                ("modal_close", id),
                                palette,
                                IconKind::WinClose,
                                Vec2::new(30.0, 26.0),
                                true,
                                "关闭 (Esc)",
                            )
                            .clicked()
                            {
                                keep_open = false;
                            }
                        });
                    });
                });
            let line_y = ui.cursor().top();
            let full = ui.max_rect();
            ui.painter().line_segment(
                [
                    Pos2::new(full.left(), line_y),
                    Pos2::new(full.right(), line_y),
                ],
                Stroke::new(1.0, palette.border),
            );
            Frame::new()
                .inner_margin(Margin::symmetric(14, 12))
                .show(ui, add_contents);
        });
    *open = keep_open;
}

/// Invisible 5px edge/corner resize handles for borderless desktop windows.
pub fn handle_window_resize(ctx: &egui::Context) {
    let is_max = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
    if is_max {
        return;
    }
    let Some(pos) = ctx.input(|i| i.pointer.hover_pos()) else {
        return;
    };
    let rect = ctx.content_rect();
    let b = 5.0;
    let on_left = pos.x - rect.left() < b;
    let on_right = rect.right() - pos.x < b;
    let on_top = pos.y - rect.top() < b;
    let on_bottom = rect.bottom() - pos.y < b;

    let hit = match (on_left, on_right, on_top, on_bottom) {
        (true, _, true, _) => Some((ResizeDirection::NorthWest, CursorIcon::ResizeNwSe)),
        (_, true, true, _) => Some((ResizeDirection::NorthEast, CursorIcon::ResizeNeSw)),
        (true, _, _, true) => Some((ResizeDirection::SouthWest, CursorIcon::ResizeNeSw)),
        (_, true, _, true) => Some((ResizeDirection::SouthEast, CursorIcon::ResizeNwSe)),
        (true, _, _, _) => Some((ResizeDirection::West, CursorIcon::ResizeHorizontal)),
        (_, true, _, _) => Some((ResizeDirection::East, CursorIcon::ResizeHorizontal)),
        (_, _, true, _) => Some((ResizeDirection::North, CursorIcon::ResizeVertical)),
        (_, _, _, true) => Some((ResizeDirection::South, CursorIcon::ResizeVertical)),
        _ => None,
    };

    if let Some((dir, icon)) = hit {
        ctx.set_cursor_icon(icon);
        if ctx.input(|i| i.pointer.primary_pressed()) {
            ctx.send_viewport_cmd(ViewportCommand::BeginResize(dir));
        }
    }
}
