//! Pixel-accurate translucent full-screen grid & sub-grid overlay renderer.
//! Renders identical square-cornered overlays across macOS, Windows 11, and Linux.

use std::collections::HashMap;
use std::sync::OnceLock;

use ab_glyph::{Font, FontArc, PxScale, ScaleFont};

use crate::core::grid::{
    COLUMN_COUNT, COLUMN_LABELS, ROW_COUNT, ROW_LABELS, Rgb, SUBGRID_COLS, SUBGRID_LABELS,
    SUBGRID_ROWS, column_tint_rgb, overlay_alphas,
};
use crate::core::state::{GridSession, GridStage};
use crate::render::canvas::RgbaBuffer;

const WHITE: Rgb = Rgb::new(255, 255, 255);
const SUBGRID_PANEL_DARK: Rgb = Rgb::new(24, 28, 34);

/// Cached rasterized coverage bitmap for a single ASCII glyph at a specific pixel height.
struct RasterGlyph {
    width: usize,
    height: usize,
    offset_x: f32,
    offset_y: f32,
    advance: f32,
    alpha: Vec<u8>,
}

/// Overlay font holder using `egui`'s bundled clean thin sans-serif font (`Ubuntu-Light`).
static OVERLAY_FONT: OnceLock<FontArc> = OnceLock::new();

fn overlay_font() -> &'static FontArc {
    OVERLAY_FONT.get_or_init(|| {
        let defs = egui::FontDefinitions::default();
        // Prefer Ubuntu-Light for crisp thin labels matching the overlay design.
        if let Some(data) = defs
            .font_data
            .get("Ubuntu-Light")
            .or_else(|| defs.font_data.values().next())
            && let Ok(font) = FontArc::try_from_vec(data.font.to_vec())
        {
            return font;
        }
        panic!("default overlay font unavailable")
    })
}

/// Parameters controlling one overlay render pass.
#[derive(Debug, Clone, Copy)]
pub struct OverlayRenderParams {
    pub width: u32,
    pub height: u32,
    pub scale_factor: f32,
    pub opacity: f32,
    pub fade_factor: f32,
    pub stage: GridStage,
}

impl OverlayRenderParams {
    pub fn from_session(
        session: &GridSession,
        phys_width: u32,
        phys_height: u32,
        scale_factor: f32,
        opacity: f32,
        fade_factor: f32,
    ) -> Self {
        Self {
            width: phys_width,
            height: phys_height,
            scale_factor: scale_factor.max(1.0),
            opacity,
            fade_factor,
            stage: session.stage,
        }
    }
}

/// Renders the full-screen 10x30 translucent grid (and 10x3 sub-grid when a cell is selected).
/// Produces square corners with no sidebar and no instructional text on the overlay.
pub fn render_overlay(params: OverlayRenderParams) -> RgbaBuffer {
    let mut buf = RgbaBuffer::new_transparent(params.width, params.height);
    if params.width == 0 || params.height == 0 || params.fade_factor <= 0.001 {
        return buf;
    }

    let alphas = overlay_alphas(params.opacity, params.fade_factor);
    let w = params.width as f64;
    let h = params.height as f64;
    let scale = params.scale_factor.max(1.0);
    let line_px = (scale.round() as i32).max(1);

    let selected_col = match params.stage {
        GridStage::AwaitingColumn => None,
        GridStage::AwaitingRow { col }
        | GridStage::AwaitingSubCell { col, .. }
        | GridStage::AwaitingAction { col, .. } => Some(col),
    };
    let selected_cell = match params.stage {
        GridStage::AwaitingSubCell { col, row } | GridStage::AwaitingAction { col, row, .. } => {
            Some((col, row))
        }
        _ => None,
    };

    // 1. Mirrored column tints across all 10 full-height columns.
    for col in 0..COLUMN_COUNT {
        let x0 = ((col as f64 * w) / COLUMN_COUNT as f64).round() as i32;
        let x1 = (((col + 1) as f64 * w) / COLUMN_COUNT as f64).round() as i32;
        let tint = column_tint_rgb(col);
        let col_alpha = match selected_col {
            None => alphas.column_tint,
            Some(sel) if sel == col => alphas.active_column_tint,
            Some(_) => alphas.dimmed_column_tint,
        };
        buf.fill_rect_rgb(x0, 0, x1, params.height as i32, tint, col_alpha);
    }

    // 2. Thin white horizontal row lines (30 rows).
    for row in 1..ROW_COUNT {
        let y = ((row as f64 * h) / ROW_COUNT as f64).round() as i32;
        buf.fill_rect_rgb(
            0,
            y,
            params.width as i32,
            y + line_px,
            WHITE,
            alphas.horizontal_line,
        );
    }

    // 3. Thin white vertical column dividers (10 columns) and crisp outer edges.
    for col in 1..COLUMN_COUNT {
        let x = ((col as f64 * w) / COLUMN_COUNT as f64).round() as i32;
        buf.fill_rect_rgb(
            x,
            0,
            x + line_px,
            params.height as i32,
            WHITE,
            alphas.vertical_line,
        );
    }

    // Highlight active column outline when a column has been chosen (before row selection).
    if let GridStage::AwaitingRow { col } = params.stage {
        let x0 = ((col as f64 * w) / COLUMN_COUNT as f64).round() as i32;
        let x1 = (((col + 1) as f64 * w) / COLUMN_COUNT as f64).round() as i32;
        buf.stroke_rect_rgb(
            [x0, 0, x1, params.height as i32],
            (line_px * 2).min(4),
            WHITE,
            alphas.subgrid_line,
        );
    }

    // 4. Crisp thin white labels (`COL` on left-center, `ROW` on right-center of every cell).
    let cell_h = (h / ROW_COUNT as f64) as f32;
    let cell_w = (w / COLUMN_COUNT as f64) as f32;
    let label_px = (cell_h * 0.56).clamp(9.0 * scale, (cell_w * 0.24).max(10.0 * scale));
    let mut glyph_cache = build_glyph_cache(label_px);

    for (col, col_str) in COLUMN_LABELS.iter().enumerate() {
        let x0 = ((col as f64 * w) / COLUMN_COUNT as f64) as f32;
        let x1 = (((col + 1) as f64 * w) / COLUMN_COUNT as f64) as f32;
        let cw = x1 - x0;
        let col_ch = col_str.chars().next().unwrap_or(' ');
        let label_alpha = match selected_col {
            None => alphas.label,
            Some(sel) if sel == col => alphas.label,
            Some(_) => alphas.dimmed_label,
        };

        for (row, row_str) in ROW_LABELS.iter().enumerate() {
            // Skip normal cell label when this exact cell is showing the 10x3 sub-grid.
            if selected_cell == Some((col, row)) {
                continue;
            }
            let y0 = ((row as f64 * h) / ROW_COUNT as f64) as f32;
            let y1 = (((row + 1) as f64 * h) / ROW_COUNT as f64) as f32;
            let cy = (y0 + y1) * 0.5;

            let row_ch = row_str.chars().next().unwrap_or(' ');
            // Column letter positioned at ~34% of cell width, row letter at ~66% of cell width.
            draw_centered_char(
                &mut buf,
                &mut glyph_cache,
                label_px,
                col_ch,
                x0 + cw * 0.34,
                cy,
                label_alpha,
            );
            draw_centered_char(
                &mut buf,
                &mut glyph_cache,
                label_px,
                row_ch,
                x0 + cw * 0.66,
                cy,
                label_alpha,
            );
        }
    }

    // 5. Sub-grid (10 x 3 keyboard layout) inside the chosen cell when row is selected.
    if let Some((col, row)) = selected_cell {
        let x0 = ((col as f64 * w) / COLUMN_COUNT as f64).round() as i32;
        let x1 = (((col + 1) as f64 * w) / COLUMN_COUNT as f64).round() as i32;
        let y0 = ((row as f64 * h) / ROW_COUNT as f64).round() as i32;
        let y1 = (((row + 1) as f64 * h) / ROW_COUNT as f64).round() as i32;
        let cw = (x1 - x0) as f64;
        let ch = (y1 - y0) as f64;

        // Subtle contrasting backdrop inside the active cell so tiny 10x3 labels stay legible.
        buf.fill_rect_rgb(x0, y0, x1, y1, SUBGRID_PANEL_DARK, alphas.subgrid_bg);

        // Internal sub-grid vertical lines (10 columns).
        for sc in 1..SUBGRID_COLS {
            let sx = x0 + ((sc as f64 * cw) / SUBGRID_COLS as f64).round() as i32;
            buf.fill_rect_rgb(sx, y0, sx + line_px, y1, WHITE, alphas.subgrid_line * 0.72);
        }
        // Internal sub-grid horizontal lines (3 rows).
        for sr in 1..SUBGRID_ROWS {
            let sy = y0 + ((sr as f64 * ch) / SUBGRID_ROWS as f64).round() as i32;
            buf.fill_rect_rgb(x0, sy, x1, sy + line_px, WHITE, alphas.subgrid_line * 0.72);
        }
        // Crisp outer cell frame.
        buf.stroke_rect_rgb([x0, y0, x1, y1], line_px, WHITE, alphas.subgrid_line);

        // Centered sub-grid character labels.
        let sub_w = (cw / SUBGRID_COLS as f64) as f32;
        let sub_h = (ch / SUBGRID_ROWS as f64) as f32;
        let sub_px = (sub_h * 0.74).min(sub_w * 0.78).max(6.0 * scale);
        let mut sub_cache = build_glyph_cache(sub_px);

        for (sr, sub_row_labels) in SUBGRID_LABELS.iter().enumerate() {
            let sy0 = y0 as f32 + ((sr as f64 * ch) / SUBGRID_ROWS as f64) as f32;
            let sy1 = y0 as f32 + (((sr + 1) as f64 * ch) / SUBGRID_ROWS as f64) as f32;
            let scy = (sy0 + sy1) * 0.5;

            for (sc, label) in sub_row_labels.iter().enumerate() {
                let sx0 = x0 as f32 + ((sc as f64 * cw) / SUBGRID_COLS as f64) as f32;
                let sx1 = x0 as f32 + (((sc + 1) as f64 * cw) / SUBGRID_COLS as f64) as f32;
                let scx = (sx0 + sx1) * 0.5;
                let glyph_ch = label.chars().next().unwrap_or(' ');
                draw_centered_char(
                    &mut buf,
                    &mut sub_cache,
                    sub_px,
                    glyph_ch,
                    scx,
                    scy,
                    alphas.subgrid_label,
                );
            }
        }

        // Standard mode step 3: subtly highlight chosen sub-cell while awaiting click action key.
        if let GridStage::AwaitingAction {
            sub_col, sub_row, ..
        } = params.stage
        {
            let sx0 = x0 + ((sub_col as f64 * cw) / SUBGRID_COLS as f64).round() as i32;
            let sx1 = x0 + (((sub_col + 1) as f64 * cw) / SUBGRID_COLS as f64).round() as i32;
            let sy0 = y0 + ((sub_row as f64 * ch) / SUBGRID_ROWS as f64).round() as i32;
            let sy1 = y0 + (((sub_row + 1) as f64 * ch) / SUBGRID_ROWS as f64).round() as i32;
            buf.fill_rect_rgb(
                sx0,
                sy0,
                sx1,
                sy1,
                WHITE,
                (alphas.subgrid_bg * 0.35).min(0.45),
            );
            buf.stroke_rect_rgb([sx0, sy0, sx1, sy1], (line_px * 2).min(3), WHITE, 1.0);
        }
    }

    buf
}

fn build_glyph_cache(px_height: f32) -> HashMap<char, RasterGlyph> {
    let mut map = HashMap::with_capacity(32);
    for row_str in ROW_LABELS {
        if let Some(ch) = row_str.chars().next() {
            map.entry(ch)
                .or_insert_with(|| rasterize_char(ch, px_height));
        }
    }
    map
}

fn rasterize_char(ch: char, px_height: f32) -> RasterGlyph {
    let font = overlay_font();
    let scale = PxScale::from(px_height);
    let scaled = font.as_scaled(scale);
    let glyph_id = scaled.glyph_id(ch);
    let advance = scaled.h_advance(glyph_id);
    let glyph = glyph_id.with_scale_and_position(scale, ab_glyph::point(0.0, scaled.ascent()));

    if let Some(outlined) = font.outline_glyph(glyph) {
        let bounds = outlined.px_bounds();
        let width = bounds.width().ceil().max(0.0) as usize;
        let height = bounds.height().ceil().max(0.0) as usize;
        let mut alpha = vec![0u8; width * height];
        outlined.draw(|gx, gy, cov| {
            let x = gx as usize;
            let y = gy as usize;
            if x < width && y < height {
                alpha[y * width + x] = (cov.clamp(0.0, 1.0) * 255.0).round() as u8;
            }
        });
        RasterGlyph {
            width,
            height,
            offset_x: bounds.min.x,
            offset_y: bounds.min.y,
            advance,
            alpha,
        }
    } else {
        RasterGlyph {
            width: 0,
            height: 0,
            offset_x: 0.0,
            offset_y: 0.0,
            advance,
            alpha: Vec::new(),
        }
    }
}

fn draw_centered_char(
    buf: &mut RgbaBuffer,
    cache: &mut HashMap<char, RasterGlyph>,
    px_height: f32,
    ch: char,
    center_x: f32,
    center_y: f32,
    alpha: f32,
) {
    if alpha <= 0.002 {
        return;
    }
    let glyph = cache
        .entry(ch)
        .or_insert_with(|| rasterize_char(ch, px_height));
    if glyph.width == 0 || glyph.height == 0 {
        return;
    }

    // Center visually on the glyph's rendered bounding box for clean vertical & horizontal alignment.
    let _ = (glyph.offset_x, glyph.offset_y, glyph.advance);
    let start_x = (center_x - glyph.width as f32 * 0.5).round() as i32;
    let start_y = (center_y - glyph.height as f32 * 0.5).round() as i32;

    for gy in 0..glyph.height {
        let py = start_y + gy as i32;
        if py < 0 || py >= buf.height as i32 {
            continue;
        }
        for gx in 0..glyph.width {
            let cov = glyph.alpha[gy * glyph.width + gx];
            if cov == 0 {
                continue;
            }
            let px = start_x + gx as i32;
            let eff_a = (f32::from(cov) / 255.0) * alpha;
            buf.blend_straight(px, py, 255, 255, 255, eff_a);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::grid::{MAX_OPACITY, MIN_OPACITY};

    #[test]
    fn fade_zero_produces_completely_transparent_overlay() {
        let buf = render_overlay(OverlayRenderParams {
            width: 640,
            height: 360,
            scale_factor: 1.0,
            opacity: 0.55,
            fade_factor: 0.0,
            stage: GridStage::AwaitingColumn,
        });
        assert!(buf.data.iter().all(|&b| b == 0));
    }

    #[test]
    fn low_opacity_is_nearly_transparent_and_high_opacity_is_strong() {
        let low = render_overlay(OverlayRenderParams {
            width: 640,
            height: 360,
            scale_factor: 1.0,
            opacity: MIN_OPACITY,
            fade_factor: 1.0,
            stage: GridStage::AwaitingColumn,
        });
        let high = render_overlay(OverlayRenderParams {
            width: 640,
            height: 360,
            scale_factor: 1.0,
            opacity: MAX_OPACITY,
            fade_factor: 1.0,
            stage: GridStage::AwaitingColumn,
        });

        // Sample interior background pixel in column 0 (away from lines and labels).
        let idx = (6 * 640 + 6) * 4;
        assert!(low.data[idx + 3] > 0 && low.data[idx + 3] < 32);
        assert!(high.data[idx + 3] > 200);
    }

    #[test]
    fn rendered_column_tints_mirror_left_to_right() {
        let buf = render_overlay(OverlayRenderParams {
            width: 1000,
            height: 600,
            scale_factor: 1.0,
            opacity: 0.55,
            fade_factor: 1.0,
            stage: GridStage::AwaitingColumn,
        });
        // Pick a pure tint pixel (top-left interior of col 0 vs col 9).
        let left_idx = (3 * 1000 + 4) * 4;
        let right_idx = (3 * 1000 + 904) * 4;
        assert_eq!(
            &buf.data[left_idx..left_idx + 4],
            &buf.data[right_idx..right_idx + 4]
        );
    }

    #[test]
    fn subgrid_stage_renders_distinct_cell_content() {
        let base = render_overlay(OverlayRenderParams {
            width: 1000,
            height: 600,
            scale_factor: 1.0,
            opacity: 0.55,
            fade_factor: 1.0,
            stage: GridStage::AwaitingColumn,
        });
        let sub = render_overlay(OverlayRenderParams {
            width: 1000,
            height: 600,
            scale_factor: 1.0,
            opacity: 0.55,
            fade_factor: 1.0,
            stage: GridStage::AwaitingSubCell { col: 2, row: 12 },
        });
        assert_ne!(base.data, sub.data);
    }
}
