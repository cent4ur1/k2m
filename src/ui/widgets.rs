//! Small custom-painted widgets used throughout the K2M settings window.

use std::ops::RangeInclusive;

use egui::{
    Align2, Color32, CornerRadius, CursorIcon, FontId, Pos2, Rect, Response, Sense, Stroke,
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
    Check,
    Warning,
}

/// Paint the K2M mark: a bright grid tile with one selected cell.
pub fn paint_logo(painter: &egui::Painter, rect: Rect, accent: Color32, dim: f32) {
    painter.rect_filled(rect, CornerRadius::ZERO, theme::fade(accent, dim));

    let inset = rect.width() * 0.22;
    let inner = rect.shrink(inset);
    let line = Stroke::new(
        (rect.width() * 0.045).max(1.2),
        theme::fade(theme::ON_ACCENT, 0.26 * dim),
    );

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
        CornerRadius::ZERO,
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
    // A one-pixel lower lip gives the key a physical, pressable look.
    let lip = Rect::from_min_max(pos2(rect.left(), rect.top() + 1.5), rect.max);
    painter.rect_filled(lip, CornerRadius::ZERO, theme::black(0.35));
    painter.rect_filled(rect, CornerRadius::ZERO, fill);
    painter.rect_stroke(
        rect,
        CornerRadius::ZERO,
        Stroke::new(1.0, border),
        StrokeKind::Inside,
    );
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        font,
        text_color,
    );
}

// ---------------------------------------------------------------------------
// Vector icons
// ---------------------------------------------------------------------------

/// Draw an icon inside `rect` using `color`.
pub fn paint_icon(painter: &egui::Painter, rect: Rect, icon: Icon, color: Color32, width: f32) {
    let stroke = Stroke::new(width, color);
    let p = |x: f32, y: f32| {
        pos2(
            rect.left() + rect.width() * x,
            rect.top() + rect.height() * y,
        )
    };
    let line = |a: Pos2, b: Pos2| {
        painter.line_segment([a, b], stroke);
    };

    match icon {
        Icon::Sliders => {
            for (y, knob) in [(0.24, 0.36), (0.5, 0.68), (0.76, 0.46)] {
                line(p(0.12, y), p(0.88, y));
                let handle = Rect::from_center_size(p(knob, y), Vec2::splat(rect.width() * 0.22));
                painter.rect_filled(handle, CornerRadius::ZERO, theme::BG);
                painter.rect_stroke(handle, CornerRadius::ZERO, stroke, StrokeKind::Inside);
            }
        }
        Icon::Swatches => {
            for (x, y) in [(0.12, 0.12), (0.55, 0.12), (0.12, 0.55)] {
                let cell = Rect::from_min_size(p(x, y), Vec2::splat(rect.width() * 0.33));
                painter.rect_filled(cell, CornerRadius::ZERO, color);
            }
            let cell = Rect::from_min_size(p(0.55, 0.55), Vec2::splat(rect.width() * 0.33));
            painter.rect_stroke(cell, CornerRadius::ZERO, stroke, StrokeKind::Inside);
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
            let ring = Rect::from_center_size(rect.center(), Vec2::splat(rect.width() * 0.80));
            painter.rect_stroke(ring, CornerRadius::ZERO, stroke, StrokeKind::Inside);
            painter.rect_filled(
                Rect::from_center_size(p(0.5, 0.31), Vec2::splat(rect.width() * 0.12)),
                CornerRadius::ZERO,
                color,
            );
            line(p(0.5, 0.46), p(0.5, 0.72));
        }
        Icon::Display => {
            let screen = Rect::from_min_max(p(0.08, 0.14), p(0.92, 0.68));
            painter.rect_stroke(screen, CornerRadius::ZERO, stroke, StrokeKind::Inside);
            line(p(0.5, 0.68), p(0.5, 0.86));
            line(p(0.30, 0.88), p(0.70, 0.88));
        }
        Icon::Check => {
            painter.add(egui::Shape::line(
                vec![p(0.16, 0.53), p(0.40, 0.76), p(0.84, 0.25)],
                stroke,
            ));
        }
        Icon::Warning => {
            painter.add(egui::Shape::line(
                vec![p(0.5, 0.10), p(0.94, 0.86), p(0.06, 0.86), p(0.5, 0.10)],
                stroke,
            ));
            line(p(0.5, 0.38), p(0.5, 0.62));
            painter.rect_filled(
                Rect::from_center_size(p(0.5, 0.75), Vec2::splat(rect.width() * 0.09)),
                CornerRadius::ZERO,
                color,
            );
        }
    }
}

// ---------------------------------------------------------------------------
// Interactive widgets
// ---------------------------------------------------------------------------

/// A square switch. Returns the response; clicking flips `on`.
pub fn toggle(ui: &mut Ui, on: &mut bool, accent: Color32) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(46.0, 26.0), Sense::click());
    let response = response.on_hover_cursor(CursorIcon::PointingHand);
    let t = ui
        .ctx()
        .animate_bool_with_time(response.id.with("k2m-toggle"), *on, 0.14);
    let painter = ui.painter();
    let track = theme::mix(theme::SURFACE_HOVER, accent, t);
    painter.rect_filled(rect, CornerRadius::ZERO, track);
    let knob_radius = 9.0;
    let knob_x = egui::lerp((rect.left() + 13.0)..=(rect.right() - 13.0), t);
    let knob = Rect::from_center_size(
        pos2(knob_x, rect.center().y),
        Vec2::splat(knob_radius * 2.0),
    );
    painter.rect_filled(
        knob.translate(vec2(0.0, 1.2)),
        CornerRadius::ZERO,
        theme::black(0.28),
    );
    painter.rect_filled(knob, CornerRadius::ZERO, Color32::WHITE);
    if response.clicked() {
        *on = !*on;
    }
    response
}

/// A square segmented selector. Returns true if the selection changed.
pub fn segmented(
    ui: &mut Ui,
    id_salt: &str,
    options: &[&str],
    selected: &mut usize,
    accent: Color32,
) -> bool {
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(vec2(width, 44.0), Sense::hover());
    let painter = ui.painter().clone();
    painter.rect_filled(rect, CornerRadius::ZERO, theme::SURFACE_RAISED);
    painter.rect_stroke(
        rect,
        CornerRadius::ZERO,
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
            ui.scope_id().with((id_salt, "segment", index)),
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
        painter.rect_filled(seg_rect, CornerRadius::ZERO, fill);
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
            ui.scope_id().with(("swatch", option.label())),
            Sense::click(),
        );
        let response = response.on_hover_cursor(CursorIcon::PointingHand);
        let is_selected = *selected == option;

        if is_selected {
            painter.rect_stroke(
                Rect::from_center_size(center, Vec2::splat(34.0)),
                CornerRadius::ZERO,
                Stroke::new(2.0, color),
                StrokeKind::Inside,
            );
        } else if response.hovered() {
            painter.rect_stroke(
                Rect::from_center_size(center, Vec2::splat(34.0)),
                CornerRadius::ZERO,
                Stroke::new(1.5, theme::white(0.22)),
                StrokeKind::Inside,
            );
        }
        painter.rect_filled(
            Rect::from_center_size(center, Vec2::splat(24.0)),
            CornerRadius::ZERO,
            color,
        );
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
        visuals.handle_shape = egui::style::HandleShape::Rect { aspect_ratio: 1.0 };
        for widget in [
            &mut visuals.widgets.noninteractive,
            &mut visuals.widgets.inactive,
            &mut visuals.widgets.hovered,
            &mut visuals.widgets.active,
            &mut visuals.widgets.open,
        ] {
            widget.corner_radius = CornerRadius::ZERO;
        }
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
}

/// A custom-painted button with consistent height and hover feedback.
pub fn button(
    ui: &mut Ui,
    label: &str,
    kind: ButtonKind,
    accent: Color32,
    enabled: bool,
) -> Response {
    let font = theme::font_semibold(13.5);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font.clone(), theme::TEXT);
    let height = 38.0;
    let width = (galley.size().x + 34.0).max(84.0);
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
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
            (
                fill,
                Stroke::new(1.0, border),
                if enabled {
                    theme::ON_ACCENT
                } else {
                    theme::TEXT_MUTED
                },
            )
        }
        ButtonKind::Secondary => (
            if hovered {
                theme::SURFACE_HOVER
            } else {
                theme::SURFACE_RAISED
            },
            Stroke::new(
                1.0,
                if hovered {
                    theme::mix(theme::BORDER, accent, 0.55)
                } else {
                    theme::BORDER
                },
            ),
            if enabled {
                theme::TEXT
            } else {
                theme::TEXT_MUTED
            },
        ),
        ButtonKind::Ghost => (
            if hovered {
                theme::white(0.06)
            } else {
                Color32::TRANSPARENT
            },
            Stroke::new(
                1.0,
                if hovered {
                    theme::BORDER
                } else {
                    Color32::TRANSPARENT
                },
            ),
            if enabled {
                theme::TEXT_SECONDARY
            } else {
                theme::TEXT_MUTED
            },
        ),
    };

    painter.rect_filled(rect, CornerRadius::ZERO, fill);
    painter.rect_stroke(rect, CornerRadius::ZERO, stroke, StrokeKind::Inside);
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        font,
        text_color,
    );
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
        painter.rect_filled(rect, CornerRadius::ZERO, theme::with_alpha(accent, 0.13));
        painter.rect_stroke(
            rect,
            CornerRadius::ZERO,
            Stroke::new(1.0, theme::with_alpha(accent, 0.25)),
            StrokeKind::Inside,
        );
        let bar = Rect::from_min_size(
            pos2(rect.left(), rect.top() + 10.0),
            vec2(3.0, rect.height() - 20.0),
        );
        painter.rect_filled(bar, CornerRadius::ZERO, accent);
    } else if response.hovered() {
        painter.rect_filled(rect, CornerRadius::ZERO, theme::white(0.045));
    }

    let icon_color = if selected { accent } else { theme::TEXT_MUTED };
    let icon_rect =
        Rect::from_center_size(pos2(rect.left() + 24.0, rect.center().y), Vec2::splat(17.0));
    paint_icon(painter, icon_rect, icon, icon_color, 1.7);

    let text_color = if selected || response.hovered() {
        theme::TEXT
    } else {
        theme::TEXT_SECONDARY
    };
    painter.text(
        pos2(rect.left() + 44.0, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        if selected {
            theme::font_semibold(13.5)
        } else {
            theme::font_medium(13.5)
        },
        text_color,
    );

    if let Some(color) = trailing_dot {
        painter.rect_filled(
            Rect::from_center_size(pos2(rect.right() - 16.0, rect.center().y), Vec2::splat(7.0)),
            CornerRadius::ZERO,
            color,
        );
    }

    response
}
