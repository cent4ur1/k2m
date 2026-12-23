//! Small custom-painted widgets used throughout the K2M settings window.

use std::ops::RangeInclusive;

use egui::{
    Align2, Color32, CornerRadius, CursorIcon, FontId, Galley, Pos2, Rect, Response, Sense, Stroke,
    StrokeKind, Ui, Vec2, pos2, vec2,
};

use crate::config::Accent;
use crate::theme::{self, accent_color};

/// A compact vector icon set so K2M does not depend on platform emoji fonts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    Sliders,
    Swatches,
    Cursor,
    Shield,
    Info,
    Display,
    Keyboard,
    Check,
    ArrowRight,
    Warning,
}

/// Paint the K2M mark: a bright grid tile with one selected cell.
pub fn paint_logo(painter: &egui::Painter, rect: Rect, accent: Color32, dim: f32) {
    let radius = CornerRadius::same((rect.width() * 0.28).clamp(5.0, 16.0) as u8);
    painter.rect_filled(rect, radius, theme::fade(accent, dim));

    let inset = rect.width() * 0.22;
    let inner = rect.shrink(inset);
    let line = Stroke::new((rect.width() * 0.045).max(1.2), theme::fade(theme::ON_ACCENT, 0.26 * dim));

    for i in 1..3 {
        let t = i as f32 / 3.0;
        let x = inner.left() + inner.width() * t;
        let y = inner.top() + inner.height() * t;
        painter.line_segment([pos2(x, inner.top()), pos2(x, inner.bottom())], line);
        painter.line_segment([pos2(inner.left(), y), pos2(inner.right(), y)], line);
    }

    let cell_w = inner.width() / 3.0;
    let target = Rect::from_min_size(
        pos2(inner.left() + cell_w * 2.0, inner.top()),
        vec2(cell_w, cell_w),
    )
    .shrink(rect.width() * 0.035);
    painter.rect_filled(
        target,
        CornerRadius::same((rect.width() * 0.06).max(2.0) as u8),
        theme::fade(theme::ON_ACCENT, dim),
    );
}

/// Draw a keycap. Returns the rectangle used.
#[allow(clippy::too_many_arguments)]
pub fn paint_keycap(
    painter: &egui::Painter,
    rect: Rect,
    label: &str,
    font: FontId,
    fill: Color32,
    border: Color32,
    text_color: Color32,
) {
    let radius = CornerRadius::same((rect.height() * 0.24).clamp(4.0, 10.0) as u8);
    // A one-pixel lower lip gives the key a physical, pressable look.
    let lip = Rect::from_min_max(pos2(rect.left(), rect.top() + 1.5), rect.max);
    painter.rect_filled(lip, radius, theme::black(0.35));
    painter.rect_filled(rect, radius, fill);
    painter.rect_stroke(rect, radius, Stroke::new(1.0, border), StrokeKind::Inside);
    painter.text(rect.center(), Align2::CENTER_CENTER, label, font, text_color);
}

/// Draw a rounded status pill anchored at its left-center point. Returns its rect.
#[allow(clippy::too_many_arguments)]
pub fn paint_badge(
    painter: &egui::Painter,
    left_center: Pos2,
    text: &str,
    font: FontId,
    fill: Color32,
    text_color: Color32,
    pad_x: f32,
    height: f32,
) -> Rect {
    let galley = painter.layout_no_wrap(text.to_owned(), font, text_color);
    let width = galley.size().x + pad_x * 2.0;
    let rect = Rect::from_min_size(
        pos2(left_center.x, left_center.y - height * 0.5),
        vec2(width, height),
    );
    painter.rect_filled(rect, CornerRadius::same((height * 0.5).min(127.0) as u8), fill);
    painter.galley(
        pos2(rect.center().x - galley.size().x * 0.5, rect.center().y - galley.size().y * 0.5),
        galley,
        text_color,
    );
    rect
}

/// Paint a pulsing status dot.
pub fn paint_status_dot(painter: &egui::Painter, center: Pos2, radius: f32, color: Color32, pulse: f32) {
    if pulse > 0.0 {
        painter.circle_filled(center, radius + 4.0 + pulse * 2.5, theme::with_alpha(color, 0.16 * (1.0 - pulse)));
    }
    painter.circle_filled(center, radius, color);
}

// ---------------------------------------------------------------------------
// Vector icons
// ---------------------------------------------------------------------------

/// Draw an icon inside `rect` using `color`.
pub fn paint_icon(painter: &egui::Painter, rect: Rect, icon: Icon, color: Color32, width: f32) {
    let stroke = Stroke::new(width, color);
    let p = |x: f32, y: f32| pos2(rect.left() + rect.width() * x, rect.top() + rect.height() * y);
    let line = |a: Pos2, b: Pos2| {
        painter.line_segment([a, b], stroke);
    };

    match icon {
        Icon::Sliders => {
            for (y, knob) in [(0.24, 0.36), (0.5, 0.68), (0.76, 0.46)] {
                line(p(0.12, y), p(0.88, y));
                painter.circle_filled(p(knob, y), rect.width() * 0.11, theme::BG);
                painter.circle_stroke(p(knob, y), rect.width() * 0.11, stroke);
            }
        }
        Icon::Swatches => {
            let r = CornerRadius::same((rect.width() * 0.12) as u8);
            for (x, y) in [(0.12, 0.12), (0.55, 0.12), (0.12, 0.55)] {
                let cell = Rect::from_min_size(p(x, y), Vec2::splat(rect.width() * 0.33));
                painter.rect_filled(cell, r, color);
            }
            let cell = Rect::from_min_size(p(0.55, 0.55), Vec2::splat(rect.width() * 0.33));
            painter.rect_stroke(cell, r, stroke, StrokeKind::Inside);
        }
        Icon::Cursor => {
            let points = vec![
                p(0.22, 0.10),
                p(0.78, 0.54),
                p(0.53, 0.57),
                p(0.66, 0.88),
                p(0.54, 0.92),
                p(0.42, 0.62),
                p(0.24, 0.80),
                p(0.22, 0.10),
            ];
            painter.add(egui::Shape::line(points, stroke));
        }
        Icon::Shield => {
            let points = vec![
                p(0.5, 0.08),
                p(0.86, 0.22),
                p(0.84, 0.58),
                p(0.68, 0.82),
                p(0.5, 0.93),
                p(0.32, 0.82),
                p(0.16, 0.58),
                p(0.14, 0.22),
                p(0.5, 0.08),
            ];
            painter.add(egui::Shape::line(points, stroke));
            painter.add(egui::Shape::line(
                vec![p(0.33, 0.50), p(0.46, 0.64), p(0.69, 0.38)],
                stroke,
            ));
        }
        Icon::Info => {
            painter.circle_stroke(rect.center(), rect.width() * 0.40, stroke);
            painter.circle_filled(p(0.5, 0.31), rect.width() * 0.06, color);
            line(p(0.5, 0.46), p(0.5, 0.72));
        }
        Icon::Display => {
            let screen = Rect::from_min_max(p(0.08, 0.14), p(0.92, 0.68));
            painter.rect_stroke(screen, CornerRadius::same(3), stroke, StrokeKind::Inside);
            line(p(0.5, 0.68), p(0.5, 0.86));
            line(p(0.30, 0.88), p(0.70, 0.88));
        }
        Icon::Keyboard => {
            let body = Rect::from_min_max(p(0.06, 0.24), p(0.94, 0.78));
            painter.rect_stroke(body, CornerRadius::same(4), stroke, StrokeKind::Inside);
            for x in [0.24, 0.40, 0.56, 0.72] {
                painter.circle_filled(p(x, 0.42), rect.width() * 0.045, color);
            }
            line(p(0.30, 0.64), p(0.70, 0.64));
        }
        Icon::Check => {
            painter.add(egui::Shape::line(
                vec![p(0.16, 0.53), p(0.40, 0.76), p(0.84, 0.25)],
                stroke,
            ));
        }
        Icon::ArrowRight => {
            line(p(0.14, 0.5), p(0.84, 0.5));
            painter.add(egui::Shape::line(
                vec![p(0.58, 0.24), p(0.85, 0.5), p(0.58, 0.76)],
                stroke,
            ));
        }
        Icon::Warning => {
            painter.add(egui::Shape::line(
                vec![p(0.5, 0.10), p(0.94, 0.86), p(0.06, 0.86), p(0.5, 0.10)],
                stroke,
            ));
            line(p(0.5, 0.38), p(0.5, 0.62));
            painter.circle_filled(p(0.5, 0.75), rect.width() * 0.045, color);
        }
    }
}

// ---------------------------------------------------------------------------
// Interactive widgets
// ---------------------------------------------------------------------------

/// An iOS-style switch. Returns the response; clicking flips `on`.
pub fn toggle(ui: &mut Ui, on: &mut bool, accent: Color32) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(46.0, 26.0), Sense::click());
    let response = response.on_hover_cursor(CursorIcon::PointingHand);
    let t = ui.ctx().animate_bool_with_time(response.id.with("k2m-toggle"), *on, 0.14);
    let painter = ui.painter();
    let track = theme::mix(theme::SURFACE_HOVER, accent, t);
    painter.rect_filled(rect, CornerRadius::same(13), track);
    let knob_radius = 9.0;
    let knob_x = egui::lerp((rect.left() + 13.0)..=(rect.right() - 13.0), t);
    painter.circle_filled(pos2(knob_x, rect.center().y + 1.2), knob_radius, theme::black(0.28));
    painter.circle_filled(pos2(knob_x, rect.center().y), knob_radius, Color32::WHITE);
    if response.clicked() {
        *on = !*on;
    }
    response
}

/// A pill-shaped segmented selector. Returns true if the selection changed.
pub fn segmented(ui: &mut Ui, id_salt: &str, options: &[&str], selected: &mut usize, accent: Color32) -> bool {
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(vec2(width, 44.0), Sense::hover());
    let painter = ui.painter().clone();
    painter.rect_filled(rect, CornerRadius::same(12), theme::SURFACE_RAISED);
    painter.rect_stroke(
        rect,
        CornerRadius::same(12),
        Stroke::new(1.0, theme::BORDER_SOFT),
        StrokeKind::Inside,
    );

    let count = options.len().max(1) as f32;
    let gap = 4.0;
    let seg_w = (width - gap * 2.0) / count;
    let mut changed = false;

    for (index, label) in options.iter().enumerate() {
        let seg_rect = Rect::from_min_size(
            pos2(rect.left() + gap + index as f32 * seg_w, rect.top() + gap),
            vec2(seg_w, rect.height() - gap * 2.0),
        )
        .shrink2(vec2(1.0, 0.0));
        let response = ui.interact(
            seg_rect,
            ui.id().with((id_salt, "segment", index)),
            Sense::click(),
        );
        let response = response.on_hover_cursor(CursorIcon::PointingHand);
        let is_selected = *selected == index;
        let hover = response.hovered();

        let fill = if is_selected {
            accent
        } else if hover {
            theme::white(0.06)
        } else {
            Color32::TRANSPARENT
        };
        painter.rect_filled(seg_rect, CornerRadius::same(9), fill);
        let text_color = if is_selected {
            theme::ON_ACCENT
        } else if hover {
            theme::TEXT
        } else {
            theme::TEXT_SECONDARY
        };
        painter.text(
            seg_rect.center(),
            Align2::CENTER_CENTER,
            label,
            theme::font_semibold(13.5),
            text_color,
        );

        if response.clicked() && !is_selected {
            *selected = index;
            changed = true;
        }
    }

    changed
}

/// Five accent swatches. Returns true if the selection changed.
pub fn swatches(ui: &mut Ui, selected: &mut Accent, accent: Color32) -> bool {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 40.0), Sense::hover());
    let painter = ui.painter().clone();
    let mut changed = false;
    let mut x = rect.left() + 4.0;
    let center_y = rect.center().y;

    for option in Accent::ALL {
        let color = accent_color(option);
        let center = pos2(x + 15.0, center_y);
        let hit = Rect::from_center_size(center, Vec2::splat(38.0));
        let response = ui.interact(
            hit,
            ui.id().with(("swatch", option.label())),
            Sense::click(),
        );
        let response = response.on_hover_cursor(CursorIcon::PointingHand);
        let is_selected = *selected == option;

        if is_selected {
            painter.circle_stroke(center, 17.0, Stroke::new(2.0, color));
        } else if response.hovered() {
            painter.circle_stroke(center, 17.0, Stroke::new(1.5, theme::white(0.22)));
        }
        painter.circle_filled(center, 12.0, color);
        if is_selected {
            paint_icon(
                &painter,
                Rect::from_center_size(center, Vec2::splat(13.0)),
                Icon::Check,
                theme::ON_ACCENT,
                2.0,
            );
        }
        if response.clicked() && !is_selected {
            *selected = option;
            changed = true;
        }
        x += 42.0;
    }

    // The accent parameter keeps the layout stable even when the selected
    // colour is not the one being hovered; actual colours come from `option`.
    let _ = accent;
    changed
}

/// A horizontal slider styled with K2M colours. Returns true while dragging.
pub fn slider(ui: &mut Ui, value: &mut f32, range: RangeInclusive<f32>, accent: Color32) -> bool {
    let mut changed = false;
    ui.scope(|ui| {
        let mut visuals = ui.visuals().clone();
        visuals.selection.bg_fill = accent;
        visuals.widgets.inactive.bg_fill = theme::SURFACE_HOVER;
        visuals.widgets.hovered.bg_fill = theme::white(0.22);
        visuals.widgets.active.bg_fill = accent;
        visuals.widgets.inactive.fg_stroke = Stroke::new(1.5, theme::TEXT_SECONDARY);
        visuals.widgets.hovered.fg_stroke = Stroke::new(1.5, theme::TEXT);
        visuals.widgets.active.fg_stroke = Stroke::new(1.5, theme::TEXT);
        ui.set_visuals(visuals);
        let response = ui.add(
            egui::Slider::new(value, range)
                .show_value(false)
                .trailing_fill(true),
        );
        changed = response.changed();
    });
    changed
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ButtonKind {
    Primary,
    Secondary,
    Ghost,
    Danger,
}

/// A custom-painted button with consistent height and hover feedback.
pub fn button(ui: &mut Ui, label: &str, kind: ButtonKind, accent: Color32, enabled: bool) -> Response {
    let font = theme::font_semibold(13.5);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font.clone(), theme::TEXT);
    let height = 38.0;
    let width = (galley.size().x + 34.0).max(84.0);
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, response) = ui.allocate_exact_size(vec2(width, height), sense);
    let response = if enabled {
        response.on_hover_cursor(CursorIcon::PointingHand)
    } else {
        response
    };
    let hovered = enabled && response.hovered();
    let painter = ui.painter();

    let (fill, stroke, text_color) = match kind {
        ButtonKind::Primary => {
            let fill = if !enabled {
                theme::SURFACE_RAISED
            } else if hovered {
                theme::mix(accent, Color32::WHITE, 0.14)
            } else {
                accent
            };
            let border = if enabled {
                theme::with_alpha(Color32::WHITE, 0.22)
            } else {
                theme::BORDER_SOFT
            };
            (fill, Stroke::new(1.0, border), if enabled { theme::ON_ACCENT } else { theme::TEXT_MUTED })
        }
        ButtonKind::Secondary => (
            if hovered { theme::SURFACE_HOVER } else { theme::SURFACE_RAISED },
            Stroke::new(1.0, if hovered { theme::mix(theme::BORDER, accent, 0.55) } else { theme::BORDER }),
            if enabled { theme::TEXT } else { theme::TEXT_MUTED },
        ),
        ButtonKind::Ghost => (
            if hovered { theme::white(0.06) } else { Color32::TRANSPARENT },
            Stroke::new(1.0, if hovered { theme::BORDER } else { Color32::TRANSPARENT }),
            if enabled { theme::TEXT_SECONDARY } else { theme::TEXT_MUTED },
        ),
        ButtonKind::Danger => (
            if hovered { theme::with_alpha(theme::DANGER, 0.14) } else { Color32::TRANSPARENT },
            Stroke::new(1.0, theme::with_alpha(theme::DANGER, 0.45)),
            theme::DANGER,
        ),
    };

    painter.rect_filled(rect, CornerRadius::same(10), fill);
    painter.rect_stroke(rect, CornerRadius::same(10), stroke, StrokeKind::Inside);
    painter.text(rect.center(), Align2::CENTER_CENTER, label, font, text_color);
    response
}

/// A sidebar navigation row. Returns the click response.
pub fn nav_item(
    ui: &mut Ui,
    icon: Icon,
    label: &str,
    selected: bool,
    accent: Color32,
    trailing_dot: Option<Color32>,
) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 40.0), Sense::click());
    let response = response.on_hover_cursor(CursorIcon::PointingHand);
    let painter = ui.painter();

    if selected {
        painter.rect_filled(rect, CornerRadius::same(10), theme::with_alpha(accent, 0.13));
        painter.rect_stroke(
            rect,
            CornerRadius::same(10),
            Stroke::new(1.0, theme::with_alpha(accent, 0.25)),
            StrokeKind::Inside,
        );
        let bar = Rect::from_min_size(pos2(rect.left(), rect.top() + 10.0), vec2(3.0, rect.height() - 20.0));
        painter.rect_filled(bar, CornerRadius::same(2), accent);
    } else if response.hovered() {
        painter.rect_filled(rect, CornerRadius::same(10), theme::white(0.045));
    }

    let icon_color = if selected { accent } else { theme::TEXT_MUTED };
    let icon_rect = Rect::from_center_size(pos2(rect.left() + 24.0, rect.center().y), Vec2::splat(17.0));
    paint_icon(painter, icon_rect, icon, icon_color, 1.7);

    let text_color = if selected {
        theme::TEXT
    } else if response.hovered() {
        theme::TEXT
    } else {
        theme::TEXT_SECONDARY
    };
    painter.text(
        pos2(rect.left() + 44.0, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        if selected { theme::font_semibold(13.5) } else { theme::font_medium(13.5) },
        text_color,
    );

    if let Some(color) = trailing_dot {
        painter.circle_filled(pos2(rect.right() - 16.0, rect.center().y), 3.5, color);
    }

    response
}

/// Layout helper: a measured galley for wrapping body copy.
pub fn wrap_text(painter: &egui::Painter, text: &str, font: FontId, color: Color32, width: f32) -> std::sync::Arc<Galley> {
    painter.layout(text.to_owned(), font, color, width)
}
