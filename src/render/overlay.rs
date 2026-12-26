//! Pixel-accurate translucent full-screen grid & sub-grid overlay renderer.
//! Renders clear by default (no rainbow hue) or with 5 user-customizable column colors.

use std::collections::HashMap;
use std::sync::OnceLock;

use ab_glyph::{Font, FontArc, PxScale, ScaleFont};

use crate::core::config::Config;
use crate::core::grid::{
    COLUMN_COUNT, COLUMN_LABELS, DEFAULT_PALETTE, ROW_COUNT, ROW_LABELS, Rect, Rgb, SUBGRID_COLS,
    SUBGRID_LABELS, SUBGRID_ROWS, overlay_alphas, resolve_column_tint,
};
use crate::core::state::{GridSession, GridStage};
use crate::render::canvas::RgbaBuffer;

const WHITE: Rgb = Rgb::new(255, 255, 255);
const LABEL_SHADOW: Rgb = Rgb::new(14, 16, 20);
const SUBGRID_PANEL_DARK: Rgb = Rgb::new(22, 26, 32);

pub const HOVER_BADGE_WIDTH_PTS: f64 = 164.0;
pub const HOVER_BADGE_HEIGHT_PTS: f64 = 38.0;
pub const HOVER_BADGE_TOP_MARGIN_PTS: f64 = 10.0;
const HOVER_BADGE_BG: Rgb = Rgb::new(66, 70, 78);
const HOVER_BADGE_BORDER: Rgb = Rgb::new(146, 152, 162);

/// Cached rasterized coverage bitmap for a single ASCII glyph at a specific pixel height.
struct RasterGlyph {
    width: usize,
    height: usize,
    alpha: Vec<u8>,
}

static OVERLAY_FONT: OnceLock<FontArc> = OnceLock::new();

fn overlay_font() -> &'static FontArc {
    OVERLAY_FONT.get_or_init(|| {
        let defs = egui::FontDefinitions::default();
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
    pub column_tints_enabled: bool,
    pub column_colors: [Rgb; 5],
    pub column_colors_mirrored: bool,
}

impl OverlayRenderParams {
    pub fn from_session(
        session: &GridSession,
        phys_width: u32,
        phys_height: u32,
        scale_factor: f32,
        config: &Config,
        fade_factor: f32,
    ) -> Self {
        Self {
            width: phys_width,
            height: phys_height,
            scale_factor: scale_factor.max(1.0),
            opacity: config.opacity,
            fade_factor,
            stage: session.stage,
            column_tints_enabled: config.column_tints_enabled,
            column_colors: config.column_colors,
            column_colors_mirrored: config.column_colors_mirrored,
        }
    }

    pub fn clear_default(width: u32, height: u32, opacity: f32, stage: GridStage) -> Self {
        Self {
            width,
            height,
            scale_factor: 1.0,
            opacity,
            fade_factor: 1.0,
            stage,
            column_tints_enabled: false,
            column_colors: DEFAULT_PALETTE,
            column_colors_mirrored: false,
        }
    }
}

/// Renders the full-screen 10x30 translucent grid (and 10x3 sub-grid when a cell is selected).
/// Clear by default (no column tint fill); applies the user's 5 custom colors when enabled.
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

    // 1. Optional custom 5-color column tints (skipped when clear default is active).
    if params.column_tints_enabled {
        for col in 0..COLUMN_COUNT {
            if let Some(tint) = resolve_column_tint(
                col,
                true,
                &params.column_colors,
                params.column_colors_mirrored,
            ) {
                let x0 = ((col as f64 * w) / COLUMN_COUNT as f64).round() as i32;
                let x1 = (((col + 1) as f64 * w) / COLUMN_COUNT as f64).round() as i32;
                let col_alpha = match selected_col {
                    None => alphas.column_tint,
                    Some(sel) if sel == col => alphas.active_column_tint,
                    Some(_) => alphas.dimmed_column_tint,
                };
                buf.fill_rect_rgb(x0, 0, x1, params.height as i32, tint, col_alpha);
            }
        }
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

    // 3. Thin white vertical column dividers (10 columns).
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
    let draw_shadow = !params.column_tints_enabled;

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
            if selected_cell == Some((col, row)) {
                continue;
            }
            let y0 = ((row as f64 * h) / ROW_COUNT as f64) as f32;
            let y1 = (((row + 1) as f64 * h) / ROW_COUNT as f64) as f32;
            let cy = (y0 + y1) * 0.5;

            let row_ch = row_str.chars().next().unwrap_or(' ');
            draw_centered_char(
                &mut buf,
                &mut glyph_cache,
                label_px,
                col_ch,
                x0 + cw * 0.34,
                cy,
                label_alpha,
                draw_shadow,
                line_px,
            );
            draw_centered_char(
                &mut buf,
                &mut glyph_cache,
                label_px,
                row_ch,
                x0 + cw * 0.66,
                cy,
                label_alpha,
                draw_shadow,
                line_px,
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

        buf.fill_rect_rgb(x0, y0, x1, y1, SUBGRID_PANEL_DARK, alphas.subgrid_bg);

        for sc in 1..SUBGRID_COLS {
            let sx = x0 + ((sc as f64 * cw) / SUBGRID_COLS as f64).round() as i32;
            buf.fill_rect_rgb(sx, y0, sx + line_px, y1, WHITE, alphas.subgrid_line * 0.72);
        }
        for sr in 1..SUBGRID_ROWS {
            let sy = y0 + ((sr as f64 * ch) / SUBGRID_ROWS as f64).round() as i32;
            buf.fill_rect_rgb(x0, sy, x1, sy + line_px, WHITE, alphas.subgrid_line * 0.72);
        }
        buf.stroke_rect_rgb([x0, y0, x1, y1], line_px, WHITE, alphas.subgrid_line);

        let sub_w = (cw / SUBGRID_COLS as f64) as f32;
        let sub_h = (ch / SUBGRID_ROWS as f64) as f32;
        let sub_px = (sub_h * 0.86).min(sub_w * 0.85).max(7.0 * scale);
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
                    false,
                    line_px,
                );
            }
        }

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

/// Computes the top-middle screen rectangle (in logical display coordinates) for the "Hover Mode" box.
/// Pass the usable/visible display area (below menu bar / notch when available) so the badge is never clipped.
pub fn hover_badge_rect(visible_display: Rect) -> Rect {
    let w = HOVER_BADGE_WIDTH_PTS.min(visible_display.width);
    let h = HOVER_BADGE_HEIGHT_PTS.min(visible_display.height);
    let x = visible_display.x + (visible_display.width - w) * 0.5;
    let y = visible_display.y + HOVER_BADGE_TOP_MARGIN_PTS;
    Rect::new(x, y, w, h)
}

/// Renders a small square-cornered grey box displaying crisp, bold, ink-centered `"Hover Mode"` text.
pub fn render_hover_badge(scale_factor: f32) -> RgbaBuffer {
    let scale = scale_factor.max(1.0);
    let phys_w = (HOVER_BADGE_WIDTH_PTS * f64::from(scale)).round().max(1.0) as u32;
    let phys_h = (HOVER_BADGE_HEIGHT_PTS * f64::from(scale)).round().max(1.0) as u32;
    let border_px = (scale.round() as i32).max(1);

    let mut buf = RgbaBuffer::new_transparent(phys_w, phys_h);
    buf.fill_rect_rgb(0, 0, phys_w as i32, phys_h as i32, HOVER_BADGE_BG, 0.90);
    buf.stroke_rect_rgb(
        [0, 0, phys_w as i32, phys_h as i32],
        border_px,
        HOVER_BADGE_BORDER,
        0.85,
    );

    let label = "Hover Mode";
    let font = overlay_font();
    let px_height = 22.0 * scale;
    let tracking = 0.85 * scale;
    let font_scale = PxScale::from(px_height);
    let scaled = font.as_scaled(font_scale);

    // Lay out outlined glyphs first so we can center the exact visual ink bounding box.
    let mut pen_x = 0.0f32;
    let mut prev: Option<ab_glyph::GlyphId> = None;
    let mut outlined_glyphs = Vec::with_capacity(label.len());
    let mut min_x = f32::INFINITY;
    let mut min_y = f32::INFINITY;
    let mut max_x = f32::NEG_INFINITY;
    let mut max_y = f32::NEG_INFINITY;

    for ch in label.chars() {
        let gid = scaled.glyph_id(ch);
        if let Some(p) = prev {
            pen_x += scaled.kern(p, gid) + tracking;
        }
        let glyph = gid.with_scale_and_position(font_scale, ab_glyph::point(pen_x, 0.0));
        if let Some(outlined) = font.outline_glyph(glyph) {
            let b = outlined.px_bounds();
            min_x = min_x.min(b.min.x);
            min_y = min_y.min(b.min.y);
            max_x = max_x.max(b.max.x);
            max_y = max_y.max(b.max.y);
            outlined_glyphs.push(outlined);
        }
        pen_x += scaled.h_advance(gid);
        prev = Some(gid);
    }

    if min_x.is_finite() && min_y.is_finite() {
        let w = phys_w as usize;
        let h = phys_h as usize;
        let mut mask = vec![0.0f32; w * h];

        let ink_cx = (min_x + max_x) * 0.5;
        let ink_cy = (min_y + max_y) * 0.5;
        let offset_x = (phys_w as f32 * 0.5 - ink_cx).round() as i32;
        let offset_y = (phys_h as f32 * 0.5 - ink_cy).round() as i32;

        for outlined in outlined_glyphs {
            let b = outlined.px_bounds();
            let gx0 = b.min.x.floor() as i32 + offset_x;
            let gy0 = b.min.y.floor() as i32 + offset_y;
            outlined.draw(|gx, gy, cov| {
                let px = gx0 + gx as i32;
                let py = gy0 + gy as i32;
                if px >= 0 && py >= 0 && (px as usize) < w && (py as usize) < h {
                    let idx = py as usize * w + px as usize;
                    mask[idx] = mask[idx].max(cov.clamp(0.0, 1.0));
                }
            });
        }

        // Smooth morphological emboldening (crisp bold weight at both 1x and 2x Retina).
        let rx = 0.95 * scale;
        let ry = 0.68 * scale;
        let kx = rx.ceil() as i32;
        let ky = ry.ceil() as i32;
        let mut bold_mask = vec![0.0f32; w * h];

        for y in 0..h as i32 {
            for x in 0..w as i32 {
                let mut best = mask[y as usize * w + x as usize];
                if best < 1.0 {
                    for dy in -ky..=ky {
                        let ny = y + dy;
                        if ny < 0 || ny >= h as i32 {
                            continue;
                        }
                        for dx in -kx..=kx {
                            if dx == 0 && dy == 0 {
                                continue;
                            }
                            let nx = x + dx;
                            if nx < 0 || nx >= w as i32 {
                                continue;
                            }
                            let d = ((dx as f32 / rx).powi(2) + (dy as f32 / ry).powi(2)).sqrt();
                            if d <= 1.35 {
                                let src = mask[ny as usize * w + nx as usize];
                                if src > 0.0 {
                                    // Smoothly roll off outside radius 1.0 so antialiased edges stay crisp.
                                    let weight = if d <= 0.85 {
                                        1.0
                                    } else {
                                        ((1.35 - d) / 0.50).clamp(0.0, 1.0)
                                    };
                                    best = best.max(src * weight);
                                }
                            }
                        }
                    }
                }
                bold_mask[y as usize * w + x as usize] = best;
            }
        }

        for y in 0..h {
            for x in 0..w {
                let a = bold_mask[y * w + x];
                if a > 0.002 {
                    buf.blend_straight(x as i32, y as i32, 255, 255, 255, a);
                }
            }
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
            alpha,
        }
    } else {
        RasterGlyph {
            width: 0,
            height: 0,
            alpha: Vec::new(),
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_centered_char(
    buf: &mut RgbaBuffer,
    cache: &mut HashMap<char, RasterGlyph>,
    px_height: f32,
    ch: char,
    center_x: f32,
    center_y: f32,
    alpha: f32,
    with_shadow: bool,
    shadow_offset: i32,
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

    let start_x = (center_x - glyph.width as f32 * 0.5).round() as i32;
    let start_y = (center_y - glyph.height as f32 * 0.5).round() as i32;

    if with_shadow {
        let shadow_a = alpha * 0.55;
        for gy in 0..glyph.height {
            let py = start_y + gy as i32 + shadow_offset;
            if py < 0 || py >= buf.height as i32 {
                continue;
            }
            for gx in 0..glyph.width {
                let cov = glyph.alpha[gy * glyph.width + gx];
                if cov == 0 {
                    continue;
                }
                let px = start_x + gx as i32 + shadow_offset;
                buf.blend_straight(
                    px,
                    py,
                    LABEL_SHADOW.r,
                    LABEL_SHADOW.g,
                    LABEL_SHADOW.b,
                    (f32::from(cov) / 255.0) * shadow_a,
                );
            }
        }
    }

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
        let mut params =
            OverlayRenderParams::clear_default(640, 360, 0.50, GridStage::AwaitingColumn);
        params.fade_factor = 0.0;
        let buf = render_overlay(params);
        assert!(buf.data.iter().all(|&b| b == 0));
    }

    #[test]
    fn clear_default_leaves_cell_interior_completely_transparent() {
        let buf = render_overlay(OverlayRenderParams::clear_default(
            1000,
            600,
            0.50,
            GridStage::AwaitingColumn,
        ));
        // Sample an interior pixel away from grid lines and letters.
        let idx = (4 * 1000 + 6) * 4;
        assert_eq!(buf.data[idx + 3], 0);
    }

    #[test]
    fn tinted_low_opacity_is_nearly_transparent_and_high_opacity_is_strong() {
        let base = OverlayRenderParams {
            width: 640,
            height: 360,
            scale_factor: 1.0,
            opacity: MIN_OPACITY,
            fade_factor: 1.0,
            stage: GridStage::AwaitingColumn,
            column_tints_enabled: true,
            column_colors: DEFAULT_PALETTE,
            column_colors_mirrored: false,
        };
        let low = render_overlay(base);
        let high = render_overlay(OverlayRenderParams {
            opacity: MAX_OPACITY,
            ..base
        });

        let idx = (6 * 640 + 6) * 4;
        assert!(low.data[idx + 3] > 0 && low.data[idx + 3] < 32);
        assert!(high.data[idx + 3] > 220);
    }

    #[test]
    fn custom_five_colors_render_left_to_right_and_mirrored() {
        let custom = [
            Rgb::new(255, 0, 0),
            Rgb::new(0, 255, 0),
            Rgb::new(0, 0, 255),
            Rgb::new(255, 255, 0),
            Rgb::new(255, 0, 255),
        ];
        let ltr = render_overlay(OverlayRenderParams {
            width: 1000,
            height: 600,
            scale_factor: 1.0,
            opacity: 0.50,
            fade_factor: 1.0,
            stage: GridStage::AwaitingColumn,
            column_tints_enabled: true,
            column_colors: custom,
            column_colors_mirrored: false,
        });
        let col0 = (3 * 1000 + 4) * 4;
        let col1 = (3 * 1000 + 104) * 4;
        let col9 = (3 * 1000 + 904) * 4;
        assert_eq!(&ltr.data[col0..col0 + 4], &ltr.data[col1..col1 + 4]);
        assert_ne!(&ltr.data[col0..col0 + 4], &ltr.data[col9..col9 + 4]);

        let mir = render_overlay(OverlayRenderParams {
            width: 1000,
            height: 600,
            scale_factor: 1.0,
            opacity: 0.50,
            fade_factor: 1.0,
            stage: GridStage::AwaitingColumn,
            column_tints_enabled: true,
            column_colors: custom,
            column_colors_mirrored: true,
        });
        assert_eq!(&mir.data[col0..col0 + 4], &mir.data[col9..col9 + 4]);
    }

    #[test]
    fn subgrid_stage_renders_distinct_cell_content() {
        let base = render_overlay(OverlayRenderParams::clear_default(
            1000,
            600,
            0.50,
            GridStage::AwaitingColumn,
        ));
        let sub = render_overlay(OverlayRenderParams::clear_default(
            1000,
            600,
            0.50,
            GridStage::AwaitingSubCell { col: 2, row: 12 },
        ));
        assert_ne!(base.data, sub.data);
    }

    #[test]
    fn hover_badge_rect_is_centered_at_top_of_display() {
        let display = Rect::new(100.0, 50.0, 1920.0, 1080.0);
        let r = hover_badge_rect(display);
        assert_eq!(r.width, HOVER_BADGE_WIDTH_PTS);
        assert_eq!(r.height, HOVER_BADGE_HEIGHT_PTS);
        assert!(((r.x + r.width * 0.5) - (display.x + display.width * 0.5)).abs() < 1e-4);
        assert!((r.y - (display.y + HOVER_BADGE_TOP_MARGIN_PTS)).abs() < 1e-4);
    }

    #[test]
    fn hover_badge_renders_opaque_grey_box_with_white_text() {
        let buf = render_hover_badge(2.0);
        assert_eq!(buf.width, (HOVER_BADGE_WIDTH_PTS * 2.0) as u32);
        assert_eq!(buf.height, (HOVER_BADGE_HEIGHT_PTS * 2.0) as u32);
        // Border pixel at top-left should be visible grey.
        assert!(buf.data[3] > 200);
        // Interior should contain bright white text pixels from "Hover Mode".
        let has_bright_white = buf
            .data
            .as_chunks::<4>()
            .0
            .iter()
            .any(|px| px[0] > 220 && px[1] > 220 && px[2] > 220 && px[3] > 220);
        assert!(has_bright_white);
        if let Ok(out_path) = std::env::var("K2M_TEST_HOVER_BADGE") {
            buf.save_png(std::path::Path::new(&out_path)).unwrap();
        }
    }
}
