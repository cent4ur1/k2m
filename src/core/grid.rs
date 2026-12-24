//! Grid constants, pure coordinate geometry, mirrored column palette,
//! opacity scaling, and fade-in animation curve.

pub const COLUMN_COUNT: usize = 10;
pub const ROW_COUNT: usize = 30;
pub const SUBGRID_COLS: usize = 10;
pub const SUBGRID_ROWS: usize = 3;

pub const MIN_OPACITY: f32 = 0.10;
pub const MAX_OPACITY: f32 = 0.96;
pub const DEFAULT_OPACITY: f32 = 0.55;

pub const COLUMN_LABELS: [&str; COLUMN_COUNT] = ["A", "S", "D", "F", "G", "H", "J", "K", "L", ";"];

pub const ROW_LABELS: [&str; ROW_COUNT] = [
    "Q", "W", "E", "R", "T", "Y", "U", "I", "O", "P", "A", "S", "D", "F", "G", "H", "J", "K", "L",
    ";", "Z", "X", "C", "V", "B", "N", "M", ",", ".", "/",
];

pub const SUBGRID_LABELS: [[&str; SUBGRID_COLS]; SUBGRID_ROWS] = [
    ["Q", "W", "E", "R", "T", "Y", "U", "I", "O", "P"],
    ["A", "S", "D", "F", "G", "H", "J", "K", "L", ";"],
    ["Z", "X", "C", "V", "B", "N", "M", ",", ".", "/"],
];

/// Logical screen rectangle (top-left origin, Y increases downward).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl Rect {
    pub const fn new(x: f64, y: f64, width: f64, height: f64) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    pub fn center(self) -> Point {
        Point {
            x: self.x + self.width * 0.5,
            y: self.y + self.height * 0.5,
        }
    }

    pub fn contains(self, p: Point) -> bool {
        p.x >= self.x && p.x < self.x + self.width && p.y >= self.y && p.y < self.y + self.height
    }
}

/// Logical screen point (top-left origin, Y increases downward).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Point {
    pub x: f64,
    pub y: f64,
}

impl Point {
    pub const fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }
}

/// Straight RGB color.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rgb {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl Rgb {
    pub const fn new(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b }
    }
}

/// Mirrored column tints from edges to center:
/// - Col 0 (`A`) & Col 9 (`;`): orange
/// - Col 1 (`S`) & Col 8 (`L`): light orange
/// - Col 2 (`D`) & Col 7 (`K`): golden yellow
/// - Col 3 (`F`) & Col 6 (`J`): yellow-green
/// - Col 4 (`G`) & Col 5 (`H`): pale green
pub const fn column_tint_rgb(col: usize) -> Rgb {
    let mirrored = if col < 5 {
        col
    } else {
        9usize.saturating_sub(col)
    };
    match mirrored {
        0 => Rgb::new(224, 126, 68),  // orange
        1 => Rgb::new(226, 162, 74),  // light orange
        2 => Rgb::new(210, 190, 76),  // golden yellow
        3 => Rgb::new(174, 202, 92),  // yellow-green
        _ => Rgb::new(146, 208, 128), // pale green
    }
}

/// Clamps overlay opacity to the supported `[0.10, 0.96]` range.
pub fn clamp_opacity(value: f32) -> f32 {
    if value.is_nan() {
        return DEFAULT_OPACITY;
    }
    value.clamp(MIN_OPACITY, MAX_OPACITY)
}

/// Ease-out cubic fade-in progress in `[0.0, 1.0]`.
pub fn fade_in_factor(elapsed_ms: f32, duration_ms: u32, enabled: bool) -> f32 {
    if !enabled || duration_ms == 0 {
        return 1.0;
    }
    if elapsed_ms <= 0.0 || elapsed_ms.is_nan() {
        return 0.0;
    }
    let t = (elapsed_ms / duration_ms as f32).clamp(0.0, 1.0);
    let inv = 1.0 - t;
    1.0 - inv * inv * inv
}

/// Per-layer alpha values derived from master opacity (`0.10..=0.96`) and fade factor (`0.0..=1.0`).
/// Every visual element scales directly with master opacity so 10% is nearly transparent.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OverlayAlphas {
    pub column_tint: f32,
    pub dimmed_column_tint: f32,
    pub active_column_tint: f32,
    pub vertical_line: f32,
    pub horizontal_line: f32,
    pub label: f32,
    pub dimmed_label: f32,
    pub subgrid_bg: f32,
    pub subgrid_line: f32,
    pub subgrid_label: f32,
}

pub fn overlay_alphas(opacity: f32, fade_factor: f32) -> OverlayAlphas {
    let master = clamp_opacity(opacity) * fade_factor.clamp(0.0, 1.0);
    OverlayAlphas {
        column_tint: (master * 0.88).clamp(0.0, 0.96),
        dimmed_column_tint: (master * 0.42).clamp(0.0, 0.65),
        active_column_tint: (master * 0.98).clamp(0.0, 0.96),
        vertical_line: (master * 0.94).clamp(0.0, 0.98),
        horizontal_line: (master * 0.68).clamp(0.0, 0.92),
        label: (master * 1.45).clamp(0.0, 0.98),
        dimmed_label: (master * 0.55).clamp(0.0, 0.65),
        subgrid_bg: (master * 0.92).clamp(0.0, 0.96),
        subgrid_line: (master * 1.15).clamp(0.0, 0.98),
        subgrid_label: (master * 1.55).clamp(0.0, 1.0),
    }
}

/// Computes the exact rectangle for cell `(col, row)` inside `display`.
pub fn cell_rect(display: Rect, col: usize, row: usize) -> Option<Rect> {
    if col >= COLUMN_COUNT || row >= ROW_COUNT || display.width <= 0.0 || display.height <= 0.0 {
        return None;
    }
    let x0 = display.x + (col as f64 * display.width) / COLUMN_COUNT as f64;
    let x1 = display.x + ((col + 1) as f64 * display.width) / COLUMN_COUNT as f64;
    let y0 = display.y + (row as f64 * display.height) / ROW_COUNT as f64;
    let y1 = display.y + ((row + 1) as f64 * display.height) / ROW_COUNT as f64;
    Some(Rect::new(x0, y0, x1 - x0, y1 - y0))
}

/// Computes the exact rectangle for sub-cell `(sub_col, sub_row)` inside cell `(col, row)`.
pub fn subcell_rect(
    display: Rect,
    col: usize,
    row: usize,
    sub_col: usize,
    sub_row: usize,
) -> Option<Rect> {
    if sub_col >= SUBGRID_COLS || sub_row >= SUBGRID_ROWS {
        return None;
    }
    let cell = cell_rect(display, col, row)?;
    let x0 = cell.x + (sub_col as f64 * cell.width) / SUBGRID_COLS as f64;
    let x1 = cell.x + ((sub_col + 1) as f64 * cell.width) / SUBGRID_COLS as f64;
    let y0 = cell.y + (sub_row as f64 * cell.height) / SUBGRID_ROWS as f64;
    let y1 = cell.y + ((sub_row + 1) as f64 * cell.height) / SUBGRID_ROWS as f64;
    Some(Rect::new(x0, y0, x1 - x0, y1 - y0))
}

/// Computes the target pointer point (center of the chosen sub-cell), clamped within `display`.
pub fn subcell_center(
    display: Rect,
    col: usize,
    row: usize,
    sub_col: usize,
    sub_row: usize,
) -> Option<Point> {
    let sub = subcell_rect(display, col, row, sub_col, sub_row)?;
    let center = sub.center();
    let max_x = (display.x + display.width - 1.0).max(display.x);
    let max_y = (display.y + display.height - 1.0).max(display.y);
    Some(Point::new(
        center.x.clamp(display.x, max_x),
        center.y.clamp(display.y, max_y),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn column_tints_mirror_symmetrically() {
        for col in 0..5 {
            assert_eq!(column_tint_rgb(col), column_tint_rgb(9 - col));
        }
        // Distinct 5-step gradient from outer orange to inner pale green.
        for col in 0..4 {
            assert_ne!(column_tint_rgb(col), column_tint_rgb(col + 1));
        }
    }

    #[test]
    fn grid_covers_display_without_gaps_or_overlaps() {
        let display = Rect::new(-1920.0, 0.0, 1920.0, 1080.0);
        let first = cell_rect(display, 0, 0).unwrap();
        let last = cell_rect(display, 9, 29).unwrap();
        assert!((first.x - (-1920.0)).abs() < 1e-6);
        assert!((first.y - 0.0).abs() < 1e-6);
        assert!(((last.x + last.width) - 0.0).abs() < 1e-6);
        assert!(((last.y + last.height) - 1080.0).abs() < 1e-6);
    }

    #[test]
    fn subgrid_covers_cell_and_centers_stay_inside_display() {
        let display = Rect::new(100.0, 50.0, 2560.0, 1440.0);
        let cell = cell_rect(display, 4, 14).unwrap(); // G G
        let tl = subcell_rect(display, 4, 14, 0, 0).unwrap(); // Q
        let br = subcell_rect(display, 4, 14, 9, 2).unwrap(); // /
        assert!((tl.x - cell.x).abs() < 1e-6);
        assert!((tl.y - cell.y).abs() < 1e-6);
        assert!(((br.x + br.width) - (cell.x + cell.width)).abs() < 1e-6);
        assert!(((br.y + br.height) - (cell.y + cell.height)).abs() < 1e-6);

        let pt = subcell_center(display, 4, 14, 0, 0).unwrap();
        assert!(cell.contains(pt));
        assert!(display.contains(pt));
    }

    #[test]
    fn opacity_clamping_and_low_opacity_transparency() {
        assert_eq!(clamp_opacity(0.01), MIN_OPACITY);
        assert_eq!(clamp_opacity(1.0), MAX_OPACITY);
        assert_eq!(clamp_opacity(f32::NAN), DEFAULT_OPACITY);

        let low = overlay_alphas(MIN_OPACITY, 1.0);
        assert!(low.column_tint < 0.12);
        assert!(low.vertical_line < 0.12);
        assert!(low.label < 0.16);

        let high = overlay_alphas(MAX_OPACITY, 1.0);
        assert!(high.column_tint > 0.80);
        assert!(high.label > 0.90);
    }

    #[test]
    fn fade_in_curve_behaves_correctly() {
        assert_eq!(fade_in_factor(0.0, 160, false), 1.0);
        assert_eq!(fade_in_factor(0.0, 160, true), 0.0);
        let mid = fade_in_factor(80.0, 160, true);
        assert!(mid > 0.5 && mid < 1.0);
        assert_eq!(fade_in_factor(160.0, 160, true), 1.0);
        assert_eq!(fade_in_factor(500.0, 160, true), 1.0);
    }
}
