//! Grid constants, pure coordinate geometry, custom 5-color palette helpers,
//! opacity scaling (10%..=100%), and fade-in animation curve.

use serde::{Deserialize, Serialize};

pub const COLUMN_COUNT: usize = 10;
pub const ROW_COUNT: usize = 30;
pub const SUBGRID_COLS: usize = 10;
pub const SUBGRID_ROWS: usize = 3;

pub const MIN_OPACITY: f32 = 0.10;
pub const MAX_OPACITY: f32 = 1.00;
pub const DEFAULT_OPACITY: f32 = 0.50;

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

/// Default 5-slot customizable palette (used when column tints are enabled).
pub const DEFAULT_PALETTE: [Rgb; 5] = [
    Rgb::new(224, 126, 68),  // slot 1: orange
    Rgb::new(226, 162, 74),  // slot 2: light orange
    Rgb::new(210, 190, 76),  // slot 3: golden yellow
    Rgb::new(174, 202, 92),  // slot 4: yellow-green
    Rgb::new(146, 208, 128), // slot 5: pale green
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

/// Straight 8-bit RGB color (0..=255 per channel).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rgb {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl Rgb {
    pub const fn new(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b }
    }

    /// Formats as uppercase `#RRGGBB`.
    pub fn to_hex(self) -> String {
        format!("#{:02X}{:02X}{:02X}", self.r, self.g, self.b)
    }

    /// Parses `#RRGGBB`, `RRGGBB`, `#RGB`, or `RGB` (case-insensitive, trimmed).
    pub fn from_hex(input: &str) -> Option<Self> {
        let s = input.trim().strip_prefix('#').unwrap_or(input.trim());
        match s.len() {
            6 => {
                let r = u8::from_str_radix(&s[0..2], 16).ok()?;
                let g = u8::from_str_radix(&s[2..4], 16).ok()?;
                let b = u8::from_str_radix(&s[4..6], 16).ok()?;
                Some(Self::new(r, g, b))
            }
            3 => {
                let r = u8::from_str_radix(&s[0..1], 16).ok()?;
                let g = u8::from_str_radix(&s[1..2], 16).ok()?;
                let b = u8::from_str_radix(&s[2..3], 16).ok()?;
                Some(Self::new(r * 17, g * 17, b * 17))
            }
            _ => None,
        }
    }

    /// Converts straight RGB (0..=255) to HSV `(hue_deg 0..360, sat 0..=1, val 0..=1)`.
    pub fn to_hsv(self) -> (f32, f32, f32) {
        let r = f32::from(self.r) / 255.0;
        let g = f32::from(self.g) / 255.0;
        let b = f32::from(self.b) / 255.0;
        let max = r.max(g).max(b);
        let min = r.min(g).min(b);
        let delta = max - min;

        let h = if delta <= 1e-6 {
            0.0
        } else if (max - r).abs() <= 1e-6 {
            60.0 * (((g - b) / delta).rem_euclid(6.0))
        } else if (max - g).abs() <= 1e-6 {
            60.0 * (((b - r) / delta) + 2.0)
        } else {
            60.0 * (((r - g) / delta) + 4.0)
        };
        let s = if max <= 1e-6 { 0.0 } else { delta / max };
        (h.rem_euclid(360.0), s.clamp(0.0, 1.0), max.clamp(0.0, 1.0))
    }

    /// Converts HSV `(hue_deg, sat 0..=1, val 0..=1)` to straight RGB (0..=255).
    pub fn from_hsv(hue_deg: f32, sat: f32, val: f32) -> Self {
        let h = hue_deg.rem_euclid(360.0);
        let s = sat.clamp(0.0, 1.0);
        let v = val.clamp(0.0, 1.0);
        let c = v * s;
        let x = c * (1.0 - (((h / 60.0) % 2.0) - 1.0).abs());
        let m = v - c;
        let (r1, g1, b1) = match (h / 60.0).floor() as i32 {
            0 => (c, x, 0.0),
            1 => (x, c, 0.0),
            2 => (0.0, c, x),
            3 => (0.0, x, c),
            4 => (x, 0.0, c),
            _ => (c, 0.0, x),
        };
        Self::new(
            ((r1 + m) * 255.0).round().clamp(0.0, 255.0) as u8,
            ((g1 + m) * 255.0).round().clamp(0.0, 255.0) as u8,
            ((b1 + m) * 255.0).round().clamp(0.0, 255.0) as u8,
        )
    }

    /// Returns true if dark text provides better contrast on top of this color swatch.
    pub fn prefers_dark_text(self) -> bool {
        let luma =
            0.299 * f32::from(self.r) + 0.587 * f32::from(self.g) + 0.114 * f32::from(self.b);
        luma > 150.0
    }
}

/// Default mirrored column tint lookup (retained as pure helper for tests and presets).
pub const fn column_tint_rgb(col: usize) -> Rgb {
    let mirrored = if col < 5 {
        col
    } else {
        9usize.saturating_sub(col)
    };
    DEFAULT_PALETTE[mirrored]
}

/// Resolves the tint color for `col` (0..10) from the user's 5-color palette.
/// Returns `None` when `enabled == false` (clear overlay default).
/// - When `mirrored == false` (default when enabled): maps colors 1..5 left to right across the 10 columns
///   (`0,1 -> color 1`, `2,3 -> color 2`, `4,5 -> color 3`, `6,7 -> color 4`, `8,9 -> color 5`).
/// - When `mirrored == true`: mirrors colors 1..5 from outer edges to center (`0,9 -> color 1`, ..., `4,5 -> color 5`).
pub const fn resolve_column_tint(
    col: usize,
    enabled: bool,
    palette: &[Rgb; 5],
    mirrored: bool,
) -> Option<Rgb> {
    if !enabled || col >= COLUMN_COUNT {
        return None;
    }
    let idx = if mirrored {
        if col < 5 {
            col
        } else {
            9usize.saturating_sub(col)
        }
    } else {
        col / 2
    };
    Some(palette[idx])
}

/// Clamps overlay opacity to the supported `[0.10, 1.00]` range.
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

/// Per-layer alpha values derived from master opacity (`0.10..=1.00`) and fade factor (`0.0..=1.0`).
/// Every visual element scales directly with master opacity so 10% is nearly transparent
/// and 100% is fully opaque.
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
        column_tint: (master * 0.92).clamp(0.0, 1.0),
        dimmed_column_tint: (master * 0.42).clamp(0.0, 0.68),
        active_column_tint: master.clamp(0.0, 1.0),
        vertical_line: (master * 0.98).clamp(0.0, 1.0),
        horizontal_line: (master * 0.74).clamp(0.0, 0.96),
        label: (master * 1.65).clamp(0.0, 1.0),
        dimmed_label: (master * 0.58).clamp(0.0, 0.65),
        subgrid_bg: (master * 0.95).clamp(0.0, 0.98),
        subgrid_line: (master * 1.25).clamp(0.0, 1.0),
        subgrid_label: (master * 1.75).clamp(0.0, 1.0),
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
        for col in 0..4 {
            assert_ne!(column_tint_rgb(col), column_tint_rgb(col + 1));
        }
    }

    #[test]
    fn resolve_column_tint_handles_clear_left_to_right_and_mirrored() {
        let p = DEFAULT_PALETTE;
        for col in 0..COLUMN_COUNT {
            assert_eq!(resolve_column_tint(col, false, &p, false), None);
            assert_eq!(resolve_column_tint(col, false, &p, true), None);
        }
        // Left-to-right 5 pairs across 10 columns.
        assert_eq!(resolve_column_tint(0, true, &p, false), Some(p[0]));
        assert_eq!(resolve_column_tint(1, true, &p, false), Some(p[0]));
        assert_eq!(resolve_column_tint(4, true, &p, false), Some(p[2]));
        assert_eq!(resolve_column_tint(9, true, &p, false), Some(p[4]));
        // Mirrored edges-to-center.
        assert_eq!(resolve_column_tint(0, true, &p, true), Some(p[0]));
        assert_eq!(resolve_column_tint(9, true, &p, true), Some(p[0]));
        assert_eq!(resolve_column_tint(4, true, &p, true), Some(p[4]));
        assert_eq!(resolve_column_tint(5, true, &p, true), Some(p[4]));
    }

    #[test]
    fn hex_and_hsv_conversions_roundtrip_cleanly() {
        assert_eq!(Rgb::from_hex("#E07E44"), Some(Rgb::new(224, 126, 68)));
        assert_eq!(Rgb::from_hex("e07e44"), Some(Rgb::new(224, 126, 68)));
        assert_eq!(Rgb::from_hex("#f80"), Some(Rgb::new(255, 136, 0)));
        assert_eq!(Rgb::from_hex("invalid"), None);
        assert_eq!(Rgb::new(224, 126, 68).to_hex(), "#E07E44");

        for rgb in DEFAULT_PALETTE {
            let (h, s, v) = rgb.to_hsv();
            let back = Rgb::from_hsv(h, s, v);
            assert!((i16::from(rgb.r) - i16::from(back.r)).abs() <= 1);
            assert!((i16::from(rgb.g) - i16::from(back.g)).abs() <= 1);
            assert!((i16::from(rgb.b) - i16::from(back.b)).abs() <= 1);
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
        let cell = cell_rect(display, 4, 14).unwrap();
        let tl = subcell_rect(display, 4, 14, 0, 0).unwrap();
        let br = subcell_rect(display, 4, 14, 9, 2).unwrap();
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
        assert_eq!(clamp_opacity(1.5), MAX_OPACITY);
        assert_eq!(clamp_opacity(f32::NAN), DEFAULT_OPACITY);

        let low = overlay_alphas(MIN_OPACITY, 1.0);
        assert!(low.column_tint < 0.12);
        assert!(low.vertical_line < 0.12);
        assert!(low.label < 0.18);

        let high = overlay_alphas(MAX_OPACITY, 1.0);
        assert!(high.column_tint > 0.90);
        assert_eq!(high.label, 1.0);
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
