//! The fullscreen K2M grid overlay.
//!
//! Everything is drawn directly with the painter in overlay-local points, so
//! the geometry matches [`crate::grid::overlay_layout`] exactly — the same
//! layout the input backend uses to compute the click target.

use std::time::Instant;

use egui::{
    Align2, Color32, CornerRadius, Painter, Pos2, Rect, Stroke, StrokeKind, Ui, pos2, vec2,
};

use crate::action::Action;
use crate::config::{Config, Hotkey};
use crate::grid::{DisplayRect, OverlayLayout, overlay_layout};
use crate::input::{GRID_SIZE, Sequence, letter_for_index};
use crate::state::Feedback;
use crate::theme;
use crate::ui::widgets;

/// Snapshot of everything the overlay needs to draw one frame.
pub struct OverlayFrame {
    pub display: DisplayRect,
    pub opened_at: Instant,
    pub preview: bool,
    pub config: Config,
    pub hotkey: Hotkey,
    pub sequence: Sequence,
    pub feedback: Option<Feedback>,
}

const FADE_SECONDS: f32 = 0.18;

/// Paint the overlay. Returns `true` while an animation still wants another
/// frame.
pub fn show(ui: &mut Ui, frame: &OverlayFrame) -> bool {
    let accent = theme::accent_color(frame.config.accent);
    let size = vec2(frame.display.width as f32, frame.display.height as f32);
    let full = Rect::from_min_size(Pos2::ZERO, size);
    let painter = ui.painter().with_clip_rect(full);

    let elapsed = frame.opened_at.elapsed().as_secs_f32();
    let raw = if frame.config.animate {
        (elapsed / FADE_SECONDS).clamp(0.0, 1.0)
    } else {
        1.0
    };
    // Ease-out cubic.
    let ease = 1.0 - (1.0 - raw).powi(3);
    let animating = raw < 1.0;
    let fade = |color: Color32| theme::fade(color, ease);

    let layout = overlay_layout(size.x, size.y, frame.config.show_sidebar);
    let g = Rect::from_min_size(
        pos2(layout.grid.x, layout.grid.y),
        vec2(layout.grid.w, layout.grid.h),
    );
    let seq = frame.sequence;
    let progress = seq.progress();

    // 1. Scrim -----------------------------------------------------------------
    painter.rect_filled(
        full,
        CornerRadius::ZERO,
        theme::with_alpha(theme::SCRIM, frame.config.scrim_opacity * ease),
    );

    // A faint accent wash behind the grid keeps the surface from feeling flat.
    widgets::radial_glow(
        &painter,
        g.center(),
        g.width() * 0.78,
        fade(theme::with_alpha(accent, 0.055)),
        fade(theme::with_alpha(accent, 0.0)),
        64,
    );

    // 2. Bloom behind the selected cell ---------------------------------------
    let active_cell = match (seq.column, seq.row) {
        (Some(col), Some(row)) => Some((col, row)),
        _ => None,
    };
    if frame.config.bloom
        && let Some((col, row)) = active_cell
    {
        let (cx, cy) = crate::grid::cell_center(&layout, col, row);
        let center = pos2(cx, cy);
        let pulse = 0.86 + 0.14 * (elapsed * 2.2).sin().abs();
        widgets::radial_glow(
            &painter,
            center,
            layout.cell * 3.6,
            fade(theme::with_alpha(accent, 0.30 * pulse)),
            fade(theme::with_alpha(accent, 0.0)),
            56,
        );
        widgets::radial_glow(
            &painter,
            center,
            layout.cell * 1.5,
            fade(theme::with_alpha(accent, 0.34)),
            fade(theme::with_alpha(accent, 0.0)),
            40,
        );
    }

    // 3. Column / row bands ----------------------------------------------------
    let band_radius = CornerRadius::same((layout.cell * 0.7).clamp(4.0, 18.0) as u8);
    if let Some(col) = seq.column {
        let x = g.left() + col as f32 * layout.cell;
        let band = Rect::from_min_size(pos2(x, g.top()), vec2(layout.cell, g.height()));
        painter.rect_filled(band, band_radius, fade(theme::with_alpha(accent, 0.10)));
    }
    if let Some(row) = seq.row {
        let y = g.top() + row as f32 * layout.cell;
        let band = Rect::from_min_size(pos2(g.left(), y), vec2(g.width(), layout.cell));
        painter.rect_filled(band, band_radius, fade(theme::with_alpha(accent, 0.10)));
    }

    // 4. Grid cells ------------------------------------------------------------
    let gap = (layout.cell * 0.075).clamp(1.1, 2.6);
    let cell_radius = CornerRadius::same((layout.cell * 0.17).clamp(3.0, 8.0) as u8);
    let cell_fill = fade(theme::white(0.032));
    let cell_stroke = fade(theme::white(0.055));

    for row in 0..GRID_SIZE {
        for col in 0..GRID_SIZE {
            if active_cell == Some((col, row)) {
                continue;
            }
            let x = g.left() + col as f32 * layout.cell;
            let y = g.top() + row as f32 * layout.cell;
            let rect = Rect::from_min_size(pos2(x, y), vec2(layout.cell, layout.cell)).shrink(gap);

            let in_column = seq.column == Some(col);
            let in_row = seq.row == Some(row);
            let (fill, stroke) = match (in_column, in_row) {
                (true, true) => (
                    fade(theme::with_alpha(accent, 0.20)),
                    fade(theme::with_alpha(accent, 0.46)),
                ),
                (true, false) | (false, true) => (
                    fade(theme::with_alpha(accent, 0.14)),
                    fade(theme::with_alpha(accent, 0.30)),
                ),
                (false, false) => (cell_fill, cell_stroke),
            };

            painter.rect_filled(rect, cell_radius, fill);
            painter.rect_stroke(
                rect,
                cell_radius,
                Stroke::new(1.0, stroke),
                StrokeKind::Inside,
            );
        }
    }

    // 5. Crosshair through the active cell -------------------------------------
    if let Some((col, row)) = active_cell {
        let (cx, cy) = crate::grid::cell_center(&layout, col, row);
        let line = Stroke::new(1.0, fade(theme::with_alpha(accent, 0.22)));
        painter.line_segment([pos2(cx, g.top()), pos2(cx, g.bottom())], line);
        painter.line_segment([pos2(g.left(), cy), pos2(g.right(), cy)], line);
    }

    // 6. Selected cell ---------------------------------------------------------
    if let Some((col, row)) = active_cell {
        let (cx, cy) = crate::grid::cell_center(&layout, col, row);
        let rect = Rect::from_center_size(pos2(cx, cy), vec2(layout.cell, layout.cell)).shrink(gap);
        let radius = CornerRadius::same((layout.cell * 0.22).clamp(4.0, 10.0) as u8);

        // Outer halo ring
        painter.rect_stroke(
            rect.expand(2.5),
            radius,
            Stroke::new(1.5, fade(theme::with_alpha(accent, 0.38))),
            StrokeKind::Middle,
        );
        // A subtle lift under the bright tile.
        let lip = Rect::from_min_max(pos2(rect.left(), rect.top() + 2.0), rect.max);
        painter.rect_filled(lip, radius, fade(theme::black(0.30)));
        painter.rect_filled(rect, radius, fade(accent));
        painter.rect_stroke(
            rect,
            radius,
            Stroke::new(1.2, fade(theme::with_alpha(Color32::WHITE, 0.40))),
            StrokeKind::Inside,
        );

        let label = format!(
            "{}{}",
            seq.column_letter().unwrap_or('·'),
            seq.row_letter().unwrap_or('·')
        );
        let font = theme::font_mono_bold((layout.cell * 0.33).clamp(9.0, 15.0));
        painter.text(
            rect.center() + vec2(0.0, -0.5),
            Align2::CENTER_CENTER,
            label,
            font,
            fade(theme::ON_ACCENT),
        );
    }

    // 7. Column / row labels ---------------------------------------------------
    let label_offset = (layout.cell * 0.62).min(g.left() - 10.0).max(8.0);
    let label_size = (layout.cell * 0.42).clamp(9.5, 15.0);
    let header_font = theme::font_mono_bold(label_size);

    for i in 0..GRID_SIZE {
        let letter = letter_for_index(i).to_string();
        let col_center = pos2(
            g.left() + (i as f32 + 0.5) * layout.cell,
            g.top() - label_offset,
        );
        let col_selected = seq.column == Some(i);
        let col_color = if col_selected {
            fade(accent)
        } else {
            fade(theme::TEXT_MUTED)
        };
        painter.text(
            col_center,
            Align2::CENTER_CENTER,
            &letter,
            if col_selected {
                header_font.clone()
            } else {
                theme::font_mono(label_size)
            },
            col_color,
        );

        // Small tick under the chosen column letter.
        if col_selected {
            painter.rect_filled(
                Rect::from_center_size(
                    pos2(col_center.x, g.top() - label_offset * 0.36),
                    vec2(layout.cell * 0.30, 2.0),
                ),
                CornerRadius::same(1),
                fade(theme::with_alpha(accent, 0.85)),
            );
        }

        let row_center = pos2(
            g.left() - label_offset,
            g.top() + (i as f32 + 0.5) * layout.cell,
        );
        let row_selected = seq.row == Some(i);
        let row_color = if row_selected {
            fade(accent)
        } else {
            fade(theme::TEXT_MUTED)
        };
        painter.text(
            row_center,
            Align2::CENTER_CENTER,
            &letter,
            if row_selected {
                header_font.clone()
            } else {
                theme::font_mono(label_size)
            },
            row_color,
        );

        if row_selected {
            painter.rect_filled(
                Rect::from_center_size(
                    pos2(g.left() - label_offset * 0.40, row_center.y),
                    vec2(2.0, layout.cell * 0.30),
                ),
                CornerRadius::same(1),
                fade(theme::with_alpha(accent, 0.85)),
            );
        }
    }

    // Tiny corner ticks framing the grid so it reads as one card.
    draw_corner_ticks(&painter, g, fade(theme::with_alpha(accent, 0.55)));

    // 8. Sidebar ---------------------------------------------------------------
    if let Some(sidebar) = layout.sidebar {
        let sidebar_rect =
            Rect::from_min_size(pos2(sidebar.x, sidebar.y), vec2(sidebar.w, sidebar.h));
        draw_sidebar(&painter, sidebar_rect, frame, accent, ease, seq);
    }

    // 9. Bottom guidance pill --------------------------------------------------
    draw_bottom_pill(&painter, size, &layout, frame, accent, ease, progress);

    animating
}

/// Faint corner brackets framing the grid so it reads as one card.
fn draw_corner_ticks(painter: &Painter, grid: Rect, color: Color32) {
    let g = grid.expand(5.0);
    let len = (grid.width() / 26.0 * 0.55).max(10.0);
    let stroke = Stroke::new(2.0, color);
    for (corner, dx, dy) in [
        (pos2(g.left(), g.top()), 1.0, 1.0),
        (pos2(g.right(), g.top()), -1.0, 1.0),
        (pos2(g.left(), g.bottom()), 1.0, -1.0),
        (pos2(g.right(), g.bottom()), -1.0, -1.0),
    ] {
        painter.line_segment([corner, corner + vec2(len * dx, 0.0)], stroke);
        painter.line_segment([corner, corner + vec2(0.0, len * dy)], stroke);
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_sidebar(
    painter: &Painter,
    sidebar: Rect,
    frame: &OverlayFrame,
    accent: Color32,
    ease: f32,
    seq: Sequence,
) {
    let fade = |color: Color32| theme::fade(color, ease);
    let progress = seq.progress();
    let complete = seq.is_complete();
    let compact = sidebar.height() < 540.0;
    let pad = if compact { 18.0 } else { 22.0 };
    let radius = CornerRadius::same(22);

    painter.add(theme::card_shadow().as_shape(sidebar, radius));
    painter.rect_filled(
        sidebar,
        radius,
        fade(theme::with_alpha(theme::SURFACE, 0.955)),
    );
    painter.rect_stroke(
        sidebar,
        radius,
        Stroke::new(1.0, fade(theme::white(0.085))),
        StrokeKind::Inside,
    );

    let inner_x = sidebar.left() + pad;
    let inner_w = sidebar.width() - pad * 2.0;
    let inner_right = inner_x + inner_w;
    let mut y = sidebar.top() + pad;

    // Header ------------------------------------------------------------------
    let header_h = 26.0;
    let mark = Rect::from_min_size(pos2(inner_x, y + 1.0), vec2(24.0, 24.0));
    widgets::paint_logo(painter, mark, fade(accent), ease);
    painter.text(
        pos2(inner_x + 33.0, y + header_h * 0.5),
        Align2::LEFT_CENTER,
        "K2M",
        theme::font_bold(15.5),
        fade(theme::TEXT),
    );

    // Live / preview badge on the right.
    let (badge_text, dot_color) = if frame.preview {
        ("PREVIEW", accent)
    } else {
        ("LIVE", theme::SUCCESS)
    };
    let badge_font = theme::font_semibold(9.5);
    let badge_galley = painter.layout_no_wrap(
        badge_text.to_owned(),
        badge_font,
        fade(theme::TEXT_SECONDARY),
    );
    let badge_w = badge_galley.size().x + 30.0;
    let badge_rect = Rect::from_min_size(
        pos2(inner_right - badge_w, y + (header_h - 22.0) * 0.5),
        vec2(badge_w, 22.0),
    );
    painter.rect_filled(badge_rect, CornerRadius::same(11), fade(theme::white(0.05)));
    painter.rect_stroke(
        badge_rect,
        CornerRadius::same(11),
        Stroke::new(1.0, fade(theme::with_alpha(dot_color, 0.35))),
        StrokeKind::Inside,
    );
    let dot = pos2(badge_rect.left() + 12.0, badge_rect.center().y);
    painter.circle_filled(dot, 5.5, fade(theme::with_alpha(dot_color, 0.22)));
    painter.circle_filled(dot, 2.6, fade(dot_color));
    painter.galley(
        pos2(
            badge_rect.left() + 21.0,
            badge_rect.center().y - badge_galley.size().y * 0.5,
        ),
        badge_galley,
        fade(theme::TEXT),
    );

    y += header_h + if compact { 12.0 } else { 18.0 };

    // Coordinate tiles ----------------------------------------------------------
    painter.text(
        pos2(inner_x, y),
        Align2::LEFT_CENTER,
        "COORDINATE",
        theme::font_semibold(10.0),
        fade(theme::TEXT_MUTED),
    );
    y += 14.0;

    let tile_h = if compact { 64.0 } else { 78.0 };
    let tile_gap = 10.0;
    let tile_w = (inner_w - tile_gap) * 0.5;
    let col_tile = Rect::from_min_size(pos2(inner_x, y), vec2(tile_w, tile_h));
    let row_tile = Rect::from_min_size(pos2(inner_x + tile_w + tile_gap, y), vec2(tile_w, tile_h));

    draw_coordinate_tile(
        painter, col_tile, seq.column, "COLUMN", accent, ease, compact,
    );
    draw_coordinate_tile(painter, row_tile, seq.row, "ROW", accent, ease, compact);

    y += tile_h + if compact { 10.0 } else { 14.0 };

    // Hint line with progress pips ----------------------------------------------
    let hint = match progress {
        0 => "Type a column letter, A\u{2013}Z",
        1 => "Now type a row letter, A\u{2013}Z",
        _ => "Both letters set \u{2014} pick an action",
    };
    let hint_font = theme::font_medium(if compact { 12.0 } else { 12.5 });
    painter.text(
        pos2(inner_x, y + 8.0),
        Align2::LEFT_CENTER,
        hint,
        hint_font,
        fade(if complete {
            accent
        } else {
            theme::TEXT_SECONDARY
        }),
    );

    // Three step pips, right aligned.
    let pip_r = 3.0;
    for step in 0..3u8 {
        let x = inner_right - 4.0 - (2 - step) as f32 * 13.0;
        let filled = step < progress || (step == 2 && complete);
        let color = if filled {
            fade(accent)
        } else {
            fade(theme::white(0.14))
        };
        painter.circle_filled(pos2(x, y + 8.0), pip_r, color);
    }

    y += 17.0 + if compact { 8.0 } else { 12.0 };
    painter.line_segment(
        [pos2(inner_x, y), pos2(inner_right, y)],
        Stroke::new(1.0, fade(theme::white(0.07))),
    );
    y += if compact { 8.0 } else { 12.0 };

    // Actions -------------------------------------------------------------------
    painter.text(
        pos2(inner_x, y),
        Align2::LEFT_CENTER,
        "ACTIONS",
        theme::font_semibold(10.0),
        fade(theme::TEXT_MUTED),
    );
    // Right aligned micro copy.
    painter.text(
        pos2(inner_right, y),
        Align2::RIGHT_CENTER,
        "press after the two letters",
        theme::font_regular(10.0),
        fade(theme::TEXT_FAINT),
    );
    y += if compact { 12.0 } else { 16.0 };

    let footer_zone = if compact { 34.0 } else { 46.0 };
    let footer_top = sidebar.bottom() - footer_zone;
    let rows_top = y;
    let rows_avail = (footer_top - 8.0 - rows_top).max(120.0);
    let count = Action::ALL.len() as f32;
    let row_gap = if compact { 2.0 } else { 3.5 };
    let row_h = ((rows_avail - row_gap * (count - 1.0)) / count).clamp(21.0, 31.0);
    let row_font = theme::font_medium(if row_h < 25.0 { 11.5 } else { 13.0 });

    for (index, action) in Action::ALL.iter().enumerate() {
        let row_y = y + index as f32 * (row_h + row_gap);
        let row_rect = Rect::from_min_size(pos2(inner_x, row_y), vec2(inner_w, row_h));
        let is_primary = matches!(action, Action::LeftClick | Action::RightClick);

        let (row_fill, key_fill, key_border, key_text, label_color) = if complete {
            if *action == Action::LeftClick {
                (
                    theme::with_alpha(accent, 0.17),
                    accent,
                    theme::white(0.35),
                    theme::ON_ACCENT,
                    theme::TEXT,
                )
            } else if *action == Action::RightClick {
                (
                    theme::with_alpha(accent, 0.085),
                    theme::with_alpha(accent, 0.22),
                    theme::with_alpha(accent, 0.65),
                    theme::TEXT,
                    theme::TEXT,
                )
            } else if is_primary {
                (
                    theme::white(0.04),
                    theme::white(0.09),
                    theme::white(0.16),
                    theme::TEXT,
                    theme::TEXT,
                )
            } else {
                (
                    theme::white(0.03),
                    theme::white(0.075),
                    theme::white(0.12),
                    theme::TEXT,
                    theme::TEXT_SECONDARY,
                )
            }
        } else {
            (
                Color32::TRANSPARENT,
                theme::white(0.045),
                theme::white(0.08),
                theme::TEXT_SECONDARY,
                theme::TEXT_MUTED,
            )
        };

        if row_fill != Color32::TRANSPARENT {
            painter.rect_filled(row_rect, CornerRadius::same(8), fade(row_fill));
        }
        if complete && is_primary {
            painter.rect_stroke(
                row_rect,
                CornerRadius::same(8),
                Stroke::new(
                    1.0,
                    fade(theme::with_alpha(
                        accent,
                        if *action == Action::LeftClick {
                            0.42
                        } else {
                            0.26
                        },
                    )),
                ),
                StrokeKind::Inside,
            );
        }

        let key_h = (row_h - 6.0).max(15.0);
        let key_label = if action.key() == "Space" {
            "Space"
        } else {
            action.key()
        };
        let key_w = if key_label.len() > 1 {
            key_h + 15.0
        } else {
            key_h.max(19.0)
        };
        let key_rect = Rect::from_min_size(
            pos2(inner_x + 4.0, row_y + (row_h - key_h) * 0.5),
            vec2(key_w, key_h),
        );
        let key_font = if key_label.len() > 1 {
            theme::font_mono_bold((key_h * 0.48).clamp(8.5, 11.0))
        } else {
            theme::font_mono_bold((key_h * 0.56).clamp(9.5, 13.0))
        };
        widgets::paint_keycap(
            painter,
            key_rect,
            key_label,
            key_font,
            fade(key_fill),
            fade(key_border),
            fade(key_text),
        );

        painter.text(
            pos2(key_rect.right() + 12.0, row_rect.center().y),
            Align2::LEFT_CENTER,
            action.label(),
            row_font.clone(),
            fade(label_color),
        );
    }

    // Footer hint ---------------------------------------------------------------
    painter.line_segment(
        [pos2(inner_x, footer_top), pos2(inner_right, footer_top)],
        Stroke::new(1.0, fade(theme::white(0.07))),
    );
    let footer_center_y = footer_top + (sidebar.bottom() - footer_top) * 0.5;
    if compact {
        painter.text(
            pos2(inner_x, footer_center_y),
            Align2::LEFT_CENTER,
            "Backspace  step back   \u{00B7}   Esc  cancel",
            theme::font_medium(10.5),
            fade(theme::TEXT_MUTED),
        );
    } else {
        let mut x = inner_x;
        for (key, label) in [("Backspace", "step back"), ("Esc", "cancel")] {
            let font = theme::font_mono_bold(10.0);
            let galley = painter.layout_no_wrap(key.to_owned(), font, fade(theme::TEXT_SECONDARY));
            let key_w = galley.size().x + 14.0;
            let key_h = 20.0;
            let key_rect =
                Rect::from_min_size(pos2(x, footer_center_y - key_h * 0.5), vec2(key_w, key_h));
            widgets::paint_keycap(
                painter,
                key_rect,
                key,
                theme::font_mono_bold(10.0),
                fade(theme::white(0.05)),
                fade(theme::white(0.10)),
                fade(theme::TEXT_SECONDARY),
            );
            let label_galley = painter.layout_no_wrap(
                label.to_owned(),
                theme::font_regular(11.5),
                fade(theme::TEXT_MUTED),
            );
            painter.galley(
                pos2(
                    key_rect.right() + 7.0,
                    footer_center_y - label_galley.size().y * 0.5,
                ),
                label_galley,
                fade(theme::TEXT_MUTED),
            );
            x = key_rect.right()
                + 7.0
                + painter
                    .layout_no_wrap(
                        label.to_owned(),
                        theme::font_regular(11.5),
                        fade(theme::TEXT_MUTED),
                    )
                    .size()
                    .x
                + 20.0;
        }
    }
}

fn draw_coordinate_tile(
    painter: &Painter,
    rect: Rect,
    index: Option<u8>,
    caption: &str,
    accent: Color32,
    ease: f32,
    compact: bool,
) {
    let fade = |c: Color32| theme::fade(c, ease);
    let radius = CornerRadius::same(14);
    let set = index.is_some();

    let fill = if set {
        fade(theme::with_alpha(accent, 0.13))
    } else {
        fade(theme::with_alpha(theme::SURFACE_RAISED, 0.85))
    };
    let border = if set {
        fade(theme::with_alpha(accent, 0.50))
    } else {
        fade(theme::white(0.07))
    };
    painter.rect_filled(rect, radius, fill);
    painter.rect_stroke(rect, radius, Stroke::new(1.0, border), StrokeKind::Inside);

    let letter = match index {
        Some(i) => letter_for_index(i).to_string(),
        None => "\u{00B7}".to_owned(),
    };
    let font_size = if compact { 27.0 } else { 36.0 };
    let letter_pos = if compact {
        pos2(rect.center().x, rect.top() + rect.height() * 0.42)
    } else {
        pos2(rect.center().x, rect.top() + rect.height() * 0.43)
    };
    painter.text(
        letter_pos,
        Align2::CENTER_CENTER,
        letter,
        theme::font_mono_bold(font_size),
        if set {
            fade(accent)
        } else {
            fade(theme::TEXT_FAINT)
        },
    );
    painter.text(
        pos2(
            rect.center().x,
            rect.bottom() - if compact { 10.0 } else { 13.0 },
        ),
        Align2::CENTER_CENTER,
        caption,
        theme::font_semibold(8.5),
        fade(if set {
            theme::with_alpha(accent, 0.80)
        } else {
            theme::TEXT_MUTED
        }),
    );
}

fn draw_bottom_pill(
    painter: &Painter,
    size: egui::Vec2,
    layout: &OverlayLayout,
    frame: &OverlayFrame,
    accent: Color32,
    ease: f32,
    progress: u8,
) {
    let fade = |c: Color32| theme::fade(c, ease);
    let g = Rect::from_min_size(
        pos2(layout.grid.x, layout.grid.y),
        vec2(layout.grid.w, layout.grid.h),
    );

    // The pill sits just below the grid, centred on it, and stays inside the
    // display even on very short screens.
    let pill_h = 28.0;
    let mut center_y = g.bottom() + ((size.y - g.bottom()) * 0.5).max(16.0);
    center_y = center_y
        .min(size.y - pill_h * 0.5 - 4.0)
        .max(pill_h * 0.5 + 4.0);
    let center_x = g.center().x;

    let fresh_feedback = frame
        .feedback
        .as_ref()
        .filter(|feedback| feedback.is_fresh())
        .map(|feedback| feedback.message.clone());

    let max_w = if frame.feedback.as_ref().is_some_and(Feedback::is_fresh) {
        (size.x - 48.0).max(200.0)
    } else {
        (g.width() - 20.0).max(200.0)
    };

    let (text, text_color, dot_color) = if let Some(message) = fresh_feedback {
        (message, theme::WARNING, theme::WARNING)
    } else {
        match progress {
            0 => (
                format!(
                    "Type a column letter (A\u{2013}Z)   \u{00B7}   Esc or {} closes",
                    frame.hotkey.label()
                ),
                theme::TEXT_SECONDARY,
                accent,
            ),
            1 => (
                "Now type a row letter (A\u{2013}Z)".to_owned(),
                theme::TEXT_SECONDARY,
                accent,
            ),
            _ => (
                "G  left click   \u{00B7}   H  right click   \u{00B7}   Space  move only   \u{00B7}   Backspace  back"
                    .to_owned(),
                theme::TEXT_SECONDARY,
                accent,
            ),
        }
    };

    let font = theme::font_medium(12.5);
    let max_text_w = (max_w - 52.0).max(120.0);
    let galley = painter.layout(text, font, fade(text_color), max_text_w);
    let text_w = galley
        .rows
        .iter()
        .map(|row| row.size.x)
        .fold(0.0f32, f32::max);
    let text_h = galley.size().y;
    let pill_w = text_w + 56.0;
    let pill_h = pill_h.max(text_h + 12.0);
    let pill = Rect::from_center_size(pos2(center_x, center_y), vec2(pill_w, pill_h));
    let radius = CornerRadius::same((pill_h * 0.5).min(16.0) as u8);

    painter.rect_filled(pill, radius, fade(theme::with_alpha(theme::SURFACE, 0.92)));
    painter.rect_stroke(
        pill,
        radius,
        Stroke::new(1.0, fade(theme::white(0.075))),
        StrokeKind::Inside,
    );

    // Leading status dot.
    let dot = pos2(pill.left() + 20.0, pill.center().y);
    painter.circle_filled(dot, 5.0, fade(theme::with_alpha(dot_color, 0.20)));
    painter.circle_filled(dot, 2.6, fade(dot_color));

    let text_pos = pos2(pill.left() + 34.0, pill.center().y - galley.size().y * 0.5);
    painter.galley(text_pos, galley, fade(text_color));
}
