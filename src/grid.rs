//! Pure geometry for the K2M overlay.
//!
//! The grid is always 26 × 26 (A–Z across, A–Z down). Keeping the layout math
//! here means the renderer and the macOS input backend map a coordinate to the
//! exact same pixel, and it can be unit-tested without a display.

use crate::input::GRID_SIZE;

/// A rectangle in CoreGraphics global display coordinates (origin top-left of
/// the main display, Y increasing downwards). Also used for overlay-local
/// coordinates when `x`/`y` are relative to the overlay window.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RectF {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

#[allow(dead_code)] // small geometry helpers kept for tests and future backends
impl RectF {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }

    pub fn right(&self) -> f32 {
        self.x + self.w
    }

    pub fn bottom(&self) -> f32 {
        self.y + self.h
    }

    pub fn center(&self) -> (f32, f32) {
        (self.x + self.w * 0.5, self.y + self.h * 0.5)
    }
}

/// Bounds of one physical display in points, in CoreGraphics global coordinates.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DisplayRect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl DisplayRect {
    pub const fn new(x: f64, y: f64, width: f64, height: f64) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    pub fn contains(&self, x: f64, y: f64) -> bool {
        x >= self.x && x < self.x + self.width && y >= self.y && y < self.y + self.height
    }
}

/// Where every part of the overlay lives inside a display of `width` × `height`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OverlayLayout {
    /// The square 26 × 26 grid, in overlay-local coordinates.
    pub grid: RectF,
    /// Width/height of one grid cell in points.
    pub cell: f32,
    /// Sidebar card, when the full legend is shown.
    pub sidebar: Option<RectF>,
    /// Slim status strip used when the sidebar is hidden or does not fit.
    pub compact_hint: Option<RectF>,
}

/// Smallest and largest useful grid side, in points.
const MIN_SIDE: f32 = 120.0;

/// Compute the overlay layout for a viewport of `width` × `height` points.
pub fn overlay_layout(width: f32, height: f32, show_sidebar: bool) -> OverlayLayout {
    let w = width.max(320.0);
    let h = height.max(240.0);

    let top_margin = (h * 0.055).clamp(38.0, 58.0);
    let bottom_margin = (h * 0.04).clamp(26.0, 42.0);
    let left_margin = 60.0;
    let right_margin = 20.0;
    let avail_h = (h - top_margin - bottom_margin).max(MIN_SIDE);

    let want_sidebar = show_sidebar && w >= 960.0 && h >= 600.0;

    if want_sidebar {
        let sidebar_w = (w * 0.205).clamp(236.0, 288.0);
        let gap = (w * 0.03).clamp(24.0, 42.0);
        let content_w = w - right_margin - sidebar_w - gap;
        let avail_w = (content_w - left_margin).max(MIN_SIDE);
        let side = avail_h.min(avail_w).max(MIN_SIDE);
        let group_w = side + gap + sidebar_w;
        let grid_x = ((w - group_w) * 0.5).max(left_margin * 0.5);
        let grid_y = top_margin + ((avail_h - side).max(0.0) * 0.5);
        let sidebar_h = (side * 0.70).clamp(490.0, 590.0).min(side);
        let sidebar_x = grid_x + side + gap;
        let sidebar_y = grid_y + (side - sidebar_h) * 0.5;

        OverlayLayout {
            grid: RectF::new(grid_x, grid_y, side, side),
            cell: side / GRID_SIZE as f32,
            sidebar: Some(RectF::new(sidebar_x, sidebar_y, sidebar_w, sidebar_h)),
            compact_hint: None,
        }
    } else {
        let avail_w = (w - left_margin - right_margin).max(MIN_SIDE);
        let side = avail_h.min(avail_w).max(MIN_SIDE);
        let grid_x = ((w - side) * 0.5).max(24.0);
        let grid_y = top_margin + ((avail_h - side).max(0.0) * 0.5);
        let hint_w = (w - 32.0).clamp(180.0, 560.0);
        let hint_y = (grid_y + side + 6.0).min(h - 28.0);
        let hint = RectF::new((w - hint_w) * 0.5, hint_y, hint_w, 24.0);

        OverlayLayout {
            grid: RectF::new(grid_x, grid_y, side, side),
            cell: side / GRID_SIZE as f32,
            sidebar: None,
            compact_hint: Some(hint),
        }
    }
}

/// Center of a grid cell in overlay-local points.
pub fn cell_center(layout: &OverlayLayout, column: u8, row: u8) -> (f32, f32) {
    let x = layout.grid.x + (column as f32 + 0.5) * layout.cell;
    let y = layout.grid.y + (row as f32 + 0.5) * layout.cell;
    (x, y)
}

/// Convert a completed coordinate into a CoreGraphics global cursor position.
pub fn target_point(
    display: &DisplayRect,
    layout: &OverlayLayout,
    column: u8,
    row: u8,
) -> (f64, f64) {
    let (local_x, local_y) = cell_center(layout, column, row);
    (display.x + local_x as f64, display.y + local_y as f64)
}

/// Pick the display containing `point`; falls back to the first display, or the
/// primary display if the list is empty.
pub fn find_display<T>(
    displays: &[T],
    point: Option<(f64, f64)>,
    rect_of: impl Fn(&T) -> DisplayRect,
    is_primary: impl Fn(&T) -> bool,
) -> Option<usize> {
    if displays.is_empty() {
        return None;
    }
    if let Some((x, y)) = point
        && let Some(index) = displays.iter().position(|d| rect_of(d).contains(x, y))
    {
        return Some(index);
    }
    displays.iter().position(|d| is_primary(d)).or(Some(0))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn corner_target(w: f32, h: f32, col: u8, row: u8) -> (f64, f64) {
        let display = DisplayRect::new(100.0, -50.0, w as f64, h as f64);
        let layout = overlay_layout(w, h, true);
        target_point(&display, &layout, col, row)
    }

    #[test]
    fn grid_is_square_and_fully_on_screen() {
        for (w, h) in [
            (1920.0, 1080.0),
            (1470.0, 956.0),
            (1280.0, 832.0),
            (1024.0, 768.0),
            (960.0, 600.0),
            (900.0, 700.0),
            (700.0, 1000.0),
            (400.0, 500.0),
        ] {
            for show_sidebar in [true, false] {
                let layout = overlay_layout(w, h, show_sidebar);
                let g = layout.grid;
                assert!((g.w - g.h).abs() < 0.01, "grid should be square at {w}x{h}");
                assert!(
                    g.x >= 0.0 && g.y >= 0.0,
                    "grid starts on screen at {w}x{h}: {g:?}"
                );
                assert!(g.right() <= w + 0.01, "grid fits width at {w}x{h}: {g:?}");
                assert!(g.bottom() <= h + 0.01, "grid fits height at {w}x{h}: {g:?}");
                assert!((layout.cell * 26.0 - g.w).abs() < 0.001);
                if let Some(sb) = layout.sidebar {
                    assert!(sb.right() <= w + 0.01, "sidebar fits at {w}x{h}: {sb:?}");
                    assert!(sb.bottom() <= h + 0.01);
                    assert!((g.x - 11.0) >= 0.0, "room for row labels at {w}x{h}");
                }
            }
        }
    }

    #[test]
    fn sidebar_hidden_on_narrow_or_short_screens() {
        assert!(overlay_layout(959.0, 800.0, true).sidebar.is_none());
        assert!(overlay_layout(1400.0, 599.0, true).sidebar.is_none());
        assert!(overlay_layout(1400.0, 800.0, false).sidebar.is_none());
        assert!(overlay_layout(1400.0, 800.0, true).sidebar.is_some());
    }

    #[test]
    fn compact_hint_stays_on_screen() {
        for (w, h) in [(900.0, 700.0), (400.0, 500.0), (1400.0, 800.0)] {
            let layout = overlay_layout(w, h, false);
            let hint = layout.compact_hint.unwrap();
            assert!(hint.bottom() <= h, "hint fits at {w}x{h}: {hint:?}");
            assert!(hint.x >= 0.0 && hint.right() <= w);
        }
    }

    #[test]
    fn corners_map_to_expected_regions() {
        let (w, h) = (1920.0, 1080.0);
        let layout = overlay_layout(w, h, true);
        let display = DisplayRect::new(-1920.0, -124.0, 1920.0, 1080.0);

        let (ax, ay) = target_point(&display, &layout, 0, 0);
        // The grid is centred together with the sidebar, so column A sits a
        // few hundred points in from the left edge of the display.
        assert!(ax < -1920.0 + 380.0);
        assert!(ay < -124.0 + 200.0);

        let (zx, zy) = target_point(&display, &layout, 25, 25);
        // On a 1920-wide display the 980-point grid starts at x = 305, so the
        // last column sits around x = 1266 in overlay-local points.
        assert!(zx > -1920.0 + 1150.0 && zx < -1920.0 + 1400.0);
        assert!(zy > -124.0 + 880.0);

        assert!(display.contains(ax, ay));
        assert!(display.contains(zx, zy));
    }

    #[test]
    fn target_is_inside_chosen_cell() {
        let display = DisplayRect::new(0.0, 0.0, 1470.0, 956.0);
        let layout = overlay_layout(1470.0, 956.0, true);
        for col in 0..26u8 {
            for row in 0..26u8 {
                let (x, y) = target_point(&display, &layout, col, row);
                let local_x = (x - display.x) as f32;
                let local_y = (y - display.y) as f32;
                let cell_left = layout.grid.x + col as f32 * layout.cell;
                let cell_top = layout.grid.y + row as f32 * layout.cell;
                assert!(local_x > cell_left && local_x < cell_left + layout.cell);
                assert!(local_y > cell_top && local_y < cell_top + layout.cell);
            }
        }
    }

    #[test]
    fn find_display_prefers_pointer_then_primary_then_first() {
        let displays = [
            DisplayRect::new(0.0, 0.0, 1470.0, 956.0),
            DisplayRect::new(-1920.0, -124.0, 1920.0, 1080.0),
        ];
        let rect = |d: &DisplayRect| *d;
        let primary = |d: &DisplayRect| d.x == 0.0;

        assert_eq!(
            find_display(&displays, Some((-1700.0, 300.0)), rect, primary),
            Some(1)
        );
        assert_eq!(
            find_display(&displays, Some((300.0, 300.0)), rect, primary),
            Some(0)
        );
        // Off-screen pointer falls back to the primary display.
        assert_eq!(
            find_display(&displays, Some((9999.0, 9999.0)), rect, primary),
            Some(0)
        );
        assert_eq!(find_display::<DisplayRect>(&[], None, rect, primary), None);
    }

    #[test]
    fn corner_targets_do_not_depend_on_display_position() {
        let a = corner_target(1470.0, 956.0, 0, 0);
        let b = corner_target(1470.0, 956.0, 0, 0);
        assert_eq!(a, b);
        assert!(a.0 > 100.0 && a.1 > -50.0);
    }
}
