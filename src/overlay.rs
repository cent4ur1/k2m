//! The fullscreen K2M physical-key grid overlay.
//!
//! Everything is drawn directly with the painter in overlay-local points, so
//! the geometry matches [`crate::grid::overlay_layout`] exactly — the same
//! layout the input backend uses to compute the click target. The overlay is
//! deliberately chrome-free: only the tinted backdrop, the grid, its physical
//! key labels and, once a coordinate is complete, the selected cell's 3 × 10
//! subgrid.

use std::time::Instant;

use egui::{Align2, Color32, CornerRadius, Painter, Pos2, Rect, Stroke, Ui, pos2, vec2};

use crate::config::Config;
use crate::grid::{
    COLUMN_COUNT, COLUMN_KEYS, DisplayRect, OverlayLayout, ROW_COUNT, ROW_KEYS, RectF,
    SUBCOLUMN_COUNT, SUBROW_COUNT, overlay_layout, subcell_key,
};
use crate::input::Sequence;
use crate::theme;

/// Snapshot of everything the overlay needs to draw one frame.
pub struct OverlayFrame {
    pub display: DisplayRect,
    pub opened_at: Instant,
    pub config: Config,
    pub sequence: Sequence,
}

const FADE_SECONDS: f32 = 0.18;

/// Opacity range promised by the settings slider. Config values are sanitized
/// before they reach us; this is a second line of defense for live frames.
const MIN_OPACITY: f32 = 0.10;
const MAX_OPACITY: f32 = 0.96;

/// Fixed, symmetric column tints. They never follow `Config.accent`: outer
/// pairs are orange, moving through golden yellow to pale green at the centre.
const COLUMN_TINTS: [Color32; COLUMN_COUNT as usize] = [
    Color32::from_rgb(0xFF, 0x8A, 0x48), // A / ;  orange
    Color32::from_rgb(0xFF, 0xB2, 0x62), // S / L  lighter orange
    Color32::from_rgb(0xEE, 0xCB, 0x56), // D / K  golden yellow
    Color32::from_rgb(0xB2, 0xD9, 0x65), // F / J  yellow-green
    Color32::from_rgb(0x85, 0xE0, 0xA3), // G / H  pale green
    Color32::from_rgb(0x85, 0xE0, 0xA3),
    Color32::from_rgb(0xB2, 0xD9, 0x65),
    Color32::from_rgb(0xEE, 0xCB, 0x56),
    Color32::from_rgb(0xFF, 0xB2, 0x62),
    Color32::from_rgb(0xFF, 0x8A, 0x48),
];

/// Divider styling: faint thin row lines, slightly stronger column lines.
const ROW_LINE_ALPHA: f32 = 0.20;
const ROW_LINE_WIDTH: f32 = 0.55;
const COLUMN_LINE_ALPHA: f32 = 0.40;
const COLUMN_LINE_WIDTH: f32 = 1.25;

/// Effective, finite backdrop opacity inside the promised inclusive range.
fn effective_opacity(value: f32) -> f32 {
    if value.is_finite() {
        value.clamp(MIN_OPACITY, MAX_OPACITY)
    } else {
        Config::default().scrim_opacity
    }
}

/// Native whole-window fade envelope, from fully transparent to fully opaque.
/// Backdrop opacity is painted separately, so the two factors multiply instead
/// of making the entrance twice as fast or dimming the settled overlay.
fn fade_at(animate: bool, opened_at: Instant, now: Instant) -> (f32, bool) {
    if !animate {
        return (1.0, false);
    }
    let elapsed = now
        .checked_duration_since(opened_at)
        .unwrap_or_default()
        .as_secs_f32();
    let raw = (elapsed / FADE_SECONDS).clamp(0.0, 1.0);
    // Ease-out cubic.
    (1.0 - (1.0 - raw).powi(3), raw < 1.0)
}

/// The AppKit layer's opacity for this overlay session. The live renderer
/// paints at full entrance ease and AppKit applies this envelope to the whole
/// window; the configured backdrop opacity remains in the painted colours.
pub fn window_alpha(config: &Config, opened_at: Instant, now: Instant) -> f32 {
    fade_at(config.animate, opened_at, now).0
}

fn column_tint(column: u8) -> Color32 {
    COLUMN_TINTS
        .get(column as usize)
        .copied()
        .unwrap_or(theme::SCRIM)
}

/// Paint the overlay. Returns `true` while an animation still wants another
/// frame.
pub fn show(ui: &mut Ui, frame: &OverlayFrame) -> bool {
    let size = vec2(
        frame.display.width.max(0.0) as f32,
        frame.display.height.max(0.0) as f32,
    );
    let full = Rect::from_min_size(Pos2::ZERO, size);
    let painter = ui.painter().with_clip_rect(full);

    let (_, animating) = fade_at(frame.config.animate, frame.opened_at, Instant::now());

    if size.x <= 0.0 || size.y <= 0.0 {
        return animating;
    }

    // AppKit supplies the entrance fade for the mapped window. Keep the
    // painted layer at ease 1.0 so it is not faded a second time.
    render_overlay(&painter, full, &frame.config, frame.sequence, 1.0);
    animating
}

/// Paint a static, non-interactive preview in settings using the same
/// full-display renderer as the live overlay. `accent` is deliberately absent.
pub fn preview(painter: &Painter, rect: Rect, config: &Config) {
    if !rect.is_positive() {
        return;
    }
    let sequence = Sequence {
        column: Some(2),
        row: Some(2),
        subcell: Some((4, 1)),
    };
    render_overlay(&painter.with_clip_rect(rect), rect, config, sequence, 1.0);
}

fn render_overlay(painter: &Painter, full: Rect, config: &Config, seq: Sequence, ease: f32) {
    let layout = overlay_layout(full.width(), full.height());
    let opacity = effective_opacity(config.scrim_opacity);
    let fade = |color: Color32| theme::fade(color, ease);
    let to_rect =
        |rect: RectF| Rect::from_min_size(full.min + vec2(rect.x, rect.y), vec2(rect.w, rect.h));

    // 1. Backdrop: dark base plus one fixed tinted wash per full-height column.
    // The wash alpha follows the configured opacity, so 10% and 96% are both
    // visibly distinct while every key keeps its fixed colour.
    painter.rect_filled(
        full,
        CornerRadius::ZERO,
        fade(theme::with_alpha(theme::SCRIM, opacity)),
    );
    for column in 0..COLUMN_COUNT {
        let rect = to_rect(layout.column_rect(column));
        let tint = column_tint(column);
        painter.rect_filled(
            rect,
            CornerRadius::ZERO,
            fade(theme::with_alpha(tint, opacity * 0.20)),
        );
    }

    // 2. Selection veils under the lines and labels. The selected column is a
    // faint lift, the selected cell is the strongest surface of the three.
    if let Some(column) = seq.column
        && column < COLUMN_COUNT
    {
        painter.rect_filled(
            to_rect(layout.column_rect(column)),
            CornerRadius::ZERO,
            fade(theme::white(0.055)),
        );
    }
    if let (Some(column), Some(row)) = (seq.column, seq.row)
        && column < COLUMN_COUNT
        && row < ROW_COUNT
    {
        let tint = column_tint(column);
        painter.rect_filled(
            to_rect(layout.row_rect(row)),
            CornerRadius::ZERO,
            fade(theme::white(0.035)),
        );
        painter.rect_filled(
            to_rect(layout.cell_rect(column, row)),
            CornerRadius::ZERO,
            fade(theme::with_alpha(tint, 0.30)),
        );
    }

    // 3. Grid lines. There is no outer frame or outline around the display.
    let grid = to_rect(layout.grid);
    for row in 1..ROW_COUNT {
        let y = grid.top() + layout.row_height * row as f32;
        painter.line_segment(
            [pos2(grid.left(), y), pos2(grid.right(), y)],
            Stroke::new(ROW_LINE_WIDTH, fade(theme::white(ROW_LINE_ALPHA))),
        );
    }
    for column in 1..COLUMN_COUNT {
        let x = grid.left() + layout.column_width * column as f32;
        painter.line_segment(
            [pos2(x, grid.top()), pos2(x, grid.bottom())],
            Stroke::new(COLUMN_LINE_WIDTH, fade(theme::white(COLUMN_LINE_ALPHA))),
        );
    }

    let coordinate = match (seq.column, seq.row) {
        (Some(column), Some(row)) if column < COLUMN_COUNT && row < ROW_COUNT => {
            Some((column, row))
        }
        _ => None,
    };

    // 4. Cell labels. Every cell except the active coordinate shows its
    // physical column key then its physical row key, at the top-left.
    let label_size = (layout.row_height * 0.54).clamp(5.0, 23.0);
    let label_font = theme::font_bold(label_size);
    let label_color = fade(theme::white(0.95));
    for column in 0..COLUMN_COUNT {
        for row in 0..ROW_COUNT {
            if coordinate == Some((column, row)) {
                continue;
            }
            let cell = to_rect(layout.cell_rect(column, row));
            let label = format!(
                "{} {}",
                COLUMN_KEYS[column as usize], ROW_KEYS[row as usize]
            );
            let pos = pos2(cell.left() + layout.column_width * 0.055, cell.center().y);
            painter.text(
                pos,
                Align2::LEFT_CENTER,
                label,
                label_font.clone(),
                label_color,
            );
        }
    }

    // 5. Active coordinate: the cell's main label is replaced by its 10 × 3
    // subgrid, drawn from the shared `subcell_rect` geometry.
    if let Some((column, row)) = coordinate {
        SubgridPainter {
            painter,
            full,
            layout: &layout,
            column,
            row,
            selected: seq.subcell,
            opacity,
            ease,
        }
        .paint();
    }
}

/// Paint the chosen cell's subgrid: tinted dark panel, thin internal dividers,
/// small white keys, and a light fill with a dark label on the chosen subcell.
struct SubgridPainter<'a> {
    painter: &'a Painter,
    full: Rect,
    layout: &'a OverlayLayout,
    column: u8,
    row: u8,
    selected: Option<(u8, u8)>,
    opacity: f32,
    ease: f32,
}

impl SubgridPainter<'_> {
    fn paint(self) {
        let tint = column_tint(self.column);
        let full = self.full;
        let layout = self.layout;
        let (column, row, ease) = (self.column, self.row, self.ease);
        let to_rect = |rect: RectF| {
            Rect::from_min_size(full.min + vec2(rect.x, rect.y), vec2(rect.w, rect.h))
        };
        let cell = to_rect(layout.cell_rect(column, row));
        let fade = |color: Color32| theme::fade(color, ease);

        // The active cell stays legible even over a nearly transparent backdrop.
        let panel_alpha = (0.52 + self.opacity * 0.45) * ease;
        self.painter.rect_filled(
            cell,
            CornerRadius::ZERO,
            theme::with_alpha(theme::mix(theme::SCRIM, tint, 0.34), panel_alpha),
        );

        let sub_w = layout.column_width / SUBCOLUMN_COUNT as f32;
        let sub_h = layout.row_height / SUBROW_COUNT as f32;

        // Thin internal dividers: nine vertical, two horizontal.
        let divider = fade(theme::white(0.24));
        for subcolumn in 1..SUBCOLUMN_COUNT {
            let x = cell.left() + sub_w * subcolumn as f32;
            self.painter.line_segment(
                [pos2(x, cell.top()), pos2(x, cell.bottom())],
                Stroke::new(0.55, divider),
            );
        }
        for subrow in 1..SUBROW_COUNT {
            let y = cell.top() + sub_h * subrow as f32;
            self.painter.line_segment(
                [pos2(cell.left(), y), pos2(cell.right(), y)],
                Stroke::new(0.55, divider),
            );
        }

        // Keep a highlighted subcell inside the active cell even if a stale frame
        // somehow carried an out-of-range coordinate.
        let selected = self
            .selected
            .filter(|(subcolumn, subrow)| *subcolumn < SUBCOLUMN_COUNT && *subrow < SUBROW_COUNT);
        if let Some((subcolumn, subrow)) = selected {
            let rect = to_rect(layout.subcell_rect(column, row, subcolumn, subrow)).shrink(1.0);
            if rect.is_positive() {
                let fill = theme::mix(tint, Color32::WHITE, 0.78);
                self.painter
                    .rect_filled(rect, CornerRadius::ZERO, fade(fill));
            }
        }

        let key_size = (sub_w * 0.62).min(sub_h * 0.68).clamp(4.0, 13.0);
        let key_font = theme::font_semibold(key_size);
        for subrow in 0..SUBROW_COUNT {
            for subcolumn in 0..SUBCOLUMN_COUNT {
                let Some(key) = subcell_key(subcolumn, subrow) else {
                    continue;
                };
                let rect = to_rect(layout.subcell_rect(column, row, subcolumn, subrow)).shrink(1.0);
                let is_selected = selected == Some((subcolumn, subrow));
                let (color, font) = if is_selected {
                    (
                        fade(theme::with_alpha(theme::SCRIM, 0.98)),
                        theme::font_bold(key_size),
                    )
                } else {
                    (fade(theme::white(0.93)), key_font.clone())
                };
                self.painter.text(
                    rect.center(),
                    Align2::CENTER_CENTER,
                    key.to_string(),
                    font,
                    color,
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn native_fade_is_an_eased_monotone_envelope() {
        let start = Instant::now();
        let (alpha, animating) = fade_at(true, start, start - Duration::from_millis(5));
        assert_eq!((alpha, animating), (0.0, true));
        assert_eq!(fade_at(true, start, start), (0.0, true));

        let (half, animating) = fade_at(true, start, start + Duration::from_millis(90));
        assert!((half - 0.875).abs() < 1e-5, "unexpected midpoint: {half}");
        assert!(animating);

        let (end, animating) = fade_at(true, start, start + Duration::from_millis(180));
        assert_eq!((end, animating), (1.0, false));
        assert_eq!(
            fade_at(true, start, start + Duration::from_secs(1)),
            (1.0, false)
        );
    }

    #[test]
    fn disabling_fade_maps_fully_opaque_at_every_time() {
        let start = Instant::now();
        let config = Config {
            animate: false,
            ..Config::default()
        };
        assert_eq!(window_alpha(&config, start, start), 1.0);
        assert_eq!(
            fade_at(false, start, start - Duration::from_secs(1)),
            (1.0, false)
        );
    }

    #[test]
    fn native_fade_is_independent_of_backdrop_opacity() {
        let start = Instant::now();
        let midpoint = start + Duration::from_millis(90);
        let low = Config {
            scrim_opacity: 0.10,
            ..Config::default()
        };
        let high = Config {
            scrim_opacity: 0.96,
            ..Config::default()
        };
        let alpha = window_alpha(&low, start, midpoint);
        assert_eq!(alpha, window_alpha(&high, start, midpoint));
        assert_eq!(
            window_alpha(&low, start, start + Duration::from_secs(1)),
            1.0
        );
        assert_eq!(
            window_alpha(&high, start, start + Duration::from_secs(1)),
            1.0
        );
    }
}
