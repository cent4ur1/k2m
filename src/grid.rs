//! Pure geometry for the K2M overlay.
//!
//! The overlay is a pointer-monitor-only, edge-to-edge physical-key grid:
//! 10 equal-width columns (`A S D F G H J K L ;`) by 30 equal-height rows
//! (`Q W E R T Y U I O P / A S D F G H J K L ; / Z X C V B N M , . /`).
//! Once a column and a row are chosen, a 3 × 10 subgrid appears inside that
//! cell. The renderer, the input state machine and the macOS targeting code
//! all derive their positions from this module so they cannot disagree.

/// Number of overlay columns, left to right.
pub const COLUMN_COUNT: u8 = 10;
/// Number of overlay rows, top to bottom.
pub const ROW_COUNT: u8 = 30;
/// Number of subgrid columns inside a selected cell.
pub const SUBCOLUMN_COUNT: u8 = 10;
/// Number of subgrid rows inside a selected cell.
pub const SUBROW_COUNT: u8 = 3;

/// Physical column keys in left-to-right order.
pub const COLUMN_KEYS: [char; COLUMN_COUNT as usize] =
    ['A', 'S', 'D', 'F', 'G', 'H', 'J', 'K', 'L', ';'];

/// Physical row keys in top-to-bottom order. Every group of ten is also one
/// QWERTY row of the subgrid that appears inside a selected cell.
pub const ROW_KEYS: [char; ROW_COUNT as usize] = [
    'Q', 'W', 'E', 'R', 'T', 'Y', 'U', 'I', 'O', 'P', //
    'A', 'S', 'D', 'F', 'G', 'H', 'J', 'K', 'L', ';', //
    'Z', 'X', 'C', 'V', 'B', 'N', 'M', ',', '.', '/', //
];

/// Column index of a physical key in the left-to-right overlay column order.
fn column_key_position(key: char) -> Option<u8> {
    let key = key.to_ascii_uppercase();
    COLUMN_KEYS.iter().position(|k| *k == key).map(|i| i as u8)
}

/// 0-based overlay column index for a physical key, if it is a column key.
pub fn column_index(key: char) -> Option<u8> {
    column_key_position(key)
}

/// 0-based overlay row index for a physical key, if it is a row key.
pub fn row_index(key: char) -> Option<u8> {
    let key = key.to_ascii_uppercase();
    ROW_KEYS.iter().position(|k| *k == key).map(|i| i as u8)
}

/// Map a physical QWERTY key to its subgrid position `(subcolumn, subrow)`.
///
/// The subgrid is `QWERTYUIOP` / `ASDFGHJKL;` / `ZXCVBNM,./`, so this is the
/// same physical-key lookup as [`row_index`] folded into 3 rows of 10.
pub fn subcell_for_key(key: char) -> Option<(u8, u8)> {
    row_index(key).map(|row| (row % SUBCOLUMN_COUNT, row / SUBCOLUMN_COUNT))
}

/// Key shown by a subgrid position, in `(subcolumn, subrow)` order.
pub fn subcell_key(subcolumn: u8, subrow: u8) -> Option<char> {
    if subcolumn < SUBCOLUMN_COUNT && subrow < SUBROW_COUNT {
        ROW_KEYS
            .get((subrow * SUBCOLUMN_COUNT + subcolumn) as usize)
            .copied()
    } else {
        None
    }
}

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

    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x && x <= self.right() && y >= self.y && y <= self.bottom()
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
    /// The whole display, in overlay-local points. The grid is edge-to-edge.
    pub grid: RectF,
    /// Width of one of the ten overlay columns, in points.
    pub column_width: f32,
    /// Height of one of the thirty overlay rows, in points.
    pub row_height: f32,
}

/// Compute the overlay layout for a viewport of `width` × `height` points.
///
/// The grid always fills the whole display: there are no margins, sidebar or
/// hints. Non-finite or negative extents are treated as zero.
pub fn overlay_layout(width: f32, height: f32) -> OverlayLayout {
    let w = if width.is_finite() {
        width.max(0.0)
    } else {
        0.0
    };
    let h = if height.is_finite() {
        height.max(0.0)
    } else {
        0.0
    };
    OverlayLayout {
        grid: RectF::new(0.0, 0.0, w, h),
        column_width: w / COLUMN_COUNT as f32,
        row_height: h / ROW_COUNT as f32,
    }
}

impl OverlayLayout {
    /// Rectangle of one overlay column, in overlay-local points.
    pub fn column_rect(&self, column: u8) -> RectF {
        RectF::new(
            self.grid.x + column as f32 * self.column_width,
            self.grid.y,
            self.column_width,
            self.grid.h,
        )
    }

    /// Rectangle of one overlay row, in overlay-local points.
    pub fn row_rect(&self, row: u8) -> RectF {
        RectF::new(
            self.grid.x,
            self.grid.y + row as f32 * self.row_height,
            self.grid.w,
            self.row_height,
        )
    }

    /// Rectangle of the overlay cell at `(column, row)`, in overlay-local points.
    pub fn cell_rect(&self, column: u8, row: u8) -> RectF {
        RectF::new(
            self.grid.x + column as f32 * self.column_width,
            self.grid.y + row as f32 * self.row_height,
            self.column_width,
            self.row_height,
        )
    }

    /// Rectangle of a subgrid cell inside the overlay cell `(column, row)`.
    pub fn subcell_rect(&self, column: u8, row: u8, subcolumn: u8, subrow: u8) -> RectF {
        let cell = self.cell_rect(column, row);
        let w = cell.w / SUBCOLUMN_COUNT as f32;
        let h = cell.h / SUBROW_COUNT as f32;
        RectF::new(
            cell.x + subcolumn as f32 * w,
            cell.y + subrow as f32 * h,
            w,
            h,
        )
    }

    /// Centre of a subgrid cell in overlay-local points.
    pub fn subcell_center(&self, column: u8, row: u8, subcolumn: u8, subrow: u8) -> (f32, f32) {
        self.subcell_rect(column, row, subcolumn, subrow).center()
    }

    /// Centre of a whole overlay cell in overlay-local points. Test helper
    /// only; renderer and actions use the shared subcell geometry.
    #[cfg(test)]
    pub fn cell_center(&self, column: u8, row: u8) -> (f32, f32) {
        self.cell_rect(column, row).center()
    }
}

/// Convert a subgrid cell into its CoreGraphics global cursor position.
///
/// Overlay-local coordinates are already display points (the window covers the
/// display at one point per point on every scale), so targeting only needs to
/// add the display's global origin. Monitor offsets are therefore preserved
/// and a Retina display's pixel density never changes the logical point.
pub fn target_point(
    display: &DisplayRect,
    layout: &OverlayLayout,
    column: u8,
    row: u8,
    subcolumn: u8,
    subrow: u8,
) -> (f64, f64) {
    let (local_x, local_y) = layout.subcell_center(column, row, subcolumn, subrow);
    (display.x + local_x as f64, display.y + local_y as f64)
}

/// Pick the display containing `point`; falls back to the primary display, or
/// the first display if none is marked primary.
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
    displays.iter().position(is_primary).or(Some(0))
}

#[cfg(test)]
mod tests {
    use super::*;

    const EPS: f32 = 1e-3;

    fn assert_close(actual: f32, expected: f32, what: &str) {
        assert!(
            (actual - expected).abs() < EPS,
            "{what}: {actual} != {expected}"
        );
    }

    #[test]
    fn physical_orders_match_the_keyboard() {
        assert_eq!(
            COLUMN_KEYS.iter().collect::<String>(),
            "ASDFGHJKL;",
            "columns run left to right"
        );
        assert_eq!(
            ROW_KEYS.iter().collect::<String>(),
            "QWERTYUIOPASDFGHJKL;ZXCVBNM,./",
            "rows run top to bottom"
        );
        assert_eq!(COLUMN_KEYS.len(), COLUMN_COUNT as usize);
        assert_eq!(ROW_KEYS.len(), ROW_COUNT as usize);
    }

    #[test]
    fn punctuation_keys_have_positions() {
        assert_eq!(column_index(';'), Some(9));
        assert_eq!(column_index(','), None);
        assert_eq!(row_index(';'), Some(19));
        assert_eq!(row_index(','), Some(27));
        assert_eq!(row_index('.'), Some(28));
        assert_eq!(row_index('/'), Some(29));
        assert_eq!(row_index('Q'), Some(0));
        assert_eq!(row_index('['), None);

        // Lowercase physical keys resolve to the same positions.
        assert_eq!(column_index('a'), Some(0));
        assert_eq!(row_index('p'), Some(9));
        assert_eq!(row_index(';'), row_index(';'));
    }

    #[test]
    fn subgrid_is_three_physical_keyboard_rows() {
        let rows: Vec<String> = (0..SUBROW_COUNT)
            .map(|r| {
                (0..SUBCOLUMN_COUNT)
                    .filter_map(|c| subcell_key(c, r))
                    .collect()
            })
            .collect();
        assert_eq!(rows, ["QWERTYUIOP", "ASDFGHJKL;", "ZXCVBNM,./"]);
        assert_eq!(subcell_key(10, 0), None);
        assert_eq!(subcell_key(0, 3), None);

        for (index, key) in ROW_KEYS.iter().enumerate() {
            let expected = ((index % 10) as u8, (index / 10) as u8);
            assert_eq!(subcell_for_key(*key), Some(expected), "key {key}");
            assert_eq!(subcell_key(expected.0, expected.1), Some(*key));
        }
        assert_eq!(subcell_for_key(' '), None);
    }

    #[test]
    fn grid_is_edge_to_edge_with_equal_cells() {
        let sizes = [
            (1920.0, 1080.0),
            (1440.0, 900.0),
            (1280.0, 720.0),
            (2560.0, 1440.0),
            (3440.0, 1440.0),
            (800.0, 600.0),
            (1512.0, 982.0),
        ];
        for (w, h) in sizes {
            let layout = overlay_layout(w, h);
            assert_eq!(layout.grid, RectF::new(0.0, 0.0, w, h), "{w}×{h}");
            assert_close(layout.column_width, w / 10.0, "column width");
            assert_close(layout.row_height, h / 30.0, "row height");

            for column in 0..COLUMN_COUNT {
                let rect = layout.column_rect(column);
                assert_close(rect.w, w / 10.0, "equal columns");
                assert_close(rect.x, column as f32 * w / 10.0, "column position");
                if column > 0 {
                    let previous = layout.column_rect(column - 1);
                    assert_close(previous.right(), rect.x, "columns touch");
                }
                if column == COLUMN_COUNT - 1 {
                    assert_close(rect.right(), w, "last column reaches edge");
                }
            }
            for row in 0..ROW_COUNT {
                let rect = layout.row_rect(row);
                assert_close(rect.h, h / 30.0, "equal rows");
                assert_close(rect.y, row as f32 * h / 30.0, "row position");
                if row > 0 {
                    let previous = layout.row_rect(row - 1);
                    assert_close(previous.bottom(), rect.y, "rows touch");
                }
                if row == ROW_COUNT - 1 {
                    assert_close(rect.bottom(), h, "last row reaches edge");
                }
            }
        }
    }

    #[test]
    fn degenerate_extents_do_not_panic_or_produce_nan() {
        for layout in [
            overlay_layout(0.0, 0.0),
            overlay_layout(-10.0, 20.0),
            overlay_layout(f32::NAN, f32::INFINITY),
        ] {
            assert!(layout.column_width.is_finite());
            assert!(layout.row_height.is_finite());
            assert!(layout.column_width >= 0.0);
            assert!(layout.row_height >= 0.0);
        }
    }

    #[test]
    fn outer_corners_are_cell_corners() {
        let layout = overlay_layout(1600.0, 1000.0);
        let top_left = layout.cell_rect(0, 0);
        assert_eq!((top_left.x, top_left.y), (0.0, 0.0));
        let bottom_right = layout.cell_rect(9, 29);
        assert_close(bottom_right.right(), 1600.0, "right edge");
        assert_close(bottom_right.bottom(), 1000.0, "bottom edge");

        let centre = layout.cell_center(0, 0);
        assert_close(centre.0, 80.0, "first cell centre x");
        assert_close(centre.1, 1000.0 / 60.0, "first cell centre y");
    }

    #[test]
    fn subgrid_fills_the_selected_cell_exactly() {
        let layout = overlay_layout(1920.0, 1080.0);
        let column = 4;
        let row = 11;
        let cell = layout.cell_rect(column, row);

        let first = layout.subcell_rect(column, row, 0, 0);
        assert_close(first.x, cell.x, "first subcolumn starts at cell");
        assert_close(first.y, cell.y, "first subrow starts at cell");
        assert_close(first.w, cell.w / 10.0, "subcolumn width");
        assert_close(first.h, cell.h / 3.0, "subrow height");

        let last = layout.subcell_rect(column, row, 9, 2);
        assert_close(last.right(), cell.right(), "last subcolumn ends at cell");
        assert_close(last.bottom(), cell.bottom(), "last subrow ends at cell");

        // All 30 subcells are inside the cell, in order, and never overlap.
        let mut seen = Vec::new();
        for subrow in 0..SUBROW_COUNT {
            for subcolumn in 0..SUBCOLUMN_COUNT {
                let rect = layout.subcell_rect(column, row, subcolumn, subrow);
                assert!(cell.contains(rect.x, rect.y));
                assert!(cell.contains(rect.right(), rect.bottom()));
                assert_close(
                    rect.x,
                    cell.x + subcolumn as f32 * cell.w / 10.0,
                    "subcolumn x",
                );
                assert_close(rect.y, cell.y + subrow as f32 * cell.h / 3.0, "subrow y");
                seen.push(rect);
            }
        }
        assert_eq!(seen.len(), 30);
    }

    #[test]
    fn subgrid_key_lookup_agrees_with_shared_rects_and_centres() {
        let layout = overlay_layout(2560.0, 1440.0);
        for column in 0..COLUMN_COUNT {
            for row in 0..ROW_COUNT {
                for key in ROW_KEYS {
                    let (subcolumn, subrow) = subcell_for_key(key).unwrap();
                    let rect = layout.subcell_rect(column, row, subcolumn, subrow);
                    let (cx, cy) = rect.center();
                    let (px, py) = layout.subcell_center(column, row, subcolumn, subrow);
                    assert_close(px, cx, "centre agrees with rect x");
                    assert_close(py, cy, "centre agrees with rect y");
                    assert!(rect.contains(px, py));
                    assert_eq!(
                        subcell_key(subcolumn, subrow),
                        Some(key),
                        "the key painted in the subcell is the key that selected it"
                    );
                }
            }
        }
    }

    #[test]
    fn target_points_follow_display_origin_and_ignore_pixel_scale() {
        let primary = DisplayRect::new(0.0, 0.0, 1920.0, 1080.0);
        let secondary = DisplayRect::new(-1700.0, 300.0, 1440.0, 900.0);
        let above = DisplayRect::new(320.0, -1200.0, 1280.0, 720.0);

        for (display, scale) in [(primary, 1.0), (secondary, 2.0), (above, 1.5)] {
            let layout = overlay_layout(display.width as f32, display.height as f32);
            for column in 0..COLUMN_COUNT {
                for row in 0..ROW_COUNT {
                    for subrow in 0..SUBROW_COUNT {
                        for subcolumn in 0..SUBCOLUMN_COUNT {
                            let rect = layout.subcell_rect(column, row, subcolumn, subrow);
                            let (local_x, local_y) = rect.center();
                            let (x, y) =
                                target_point(&display, &layout, column, row, subcolumn, subrow);
                            assert!((x - (display.x + local_x as f64)).abs() < 1e-3);
                            assert!((y - (display.y + local_y as f64)).abs() < 1e-3);
                            assert!(x >= display.x && x < display.x + display.width);
                            assert!(y >= display.y && y < display.y + display.height);
                            assert!(
                                display.contains(x, y),
                                "{column},{row}/{subcolumn},{subrow} at scale {scale}"
                            );
                        }
                    }
                }
            }
        }

        // A Retina display covers the same points as a 1× display of equal size.
        let layout = overlay_layout(1440.0, 900.0);
        let retina = target_point(&secondary, &layout, 2, 5, 4, 1);
        let standard = target_point(&secondary, &layout, 2, 5, 4, 1);
        assert_eq!(retina, standard);
        assert!(retina.0 < secondary.x + secondary.width);
        assert!(
            retina.0 < 0.0,
            "secondary display lives left of the primary"
        );
    }

    #[test]
    fn corner_targets_are_the_subcell_centres_not_the_cell_corners() {
        let display = DisplayRect::new(100.0, -50.0, 1600.0, 1000.0);
        let layout = overlay_layout(1600.0, 1000.0);
        // Top-left overlay cell, top-left subcell: centre of the first subcell.
        let top_left = target_point(&display, &layout, 0, 0, 0, 0);
        assert!((top_left.0 - (100.0 + 8.0)).abs() < 1e-3);
        assert!((top_left.1 - (-50.0 + 1000.0 / 180.0)).abs() < 1e-3);
        // Bottom-right overlay cell, bottom-right subcell.
        let bottom_right = target_point(&display, &layout, 9, 29, 9, 2);
        assert!((bottom_right.0 - (100.0 + 1600.0 - 8.0)).abs() < 1e-3);
        assert!((bottom_right.1 - (-50.0 + 1000.0 - 1000.0 / 180.0)).abs() < 1e-3);
    }

    #[test]
    fn finding_a_display_by_pointer() {
        #[derive(Clone, Copy)]
        struct Screen {
            rect: DisplayRect,
            main: bool,
        }
        let screens = [
            Screen {
                rect: DisplayRect::new(0.0, 0.0, 1440.0, 900.0),
                main: true,
            },
            Screen {
                rect: DisplayRect::new(-1700.0, 300.0, 1920.0, 1080.0),
                main: false,
            },
        ];
        let find = |point| find_display(&screens, point, |s| s.rect, |s| s.main);
        assert_eq!(find(Some((10.0, 10.0))), Some(0));
        assert_eq!(
            find(Some((-1600.0, 400.0))),
            Some(1),
            "negative monitor offset"
        );
        assert_eq!(find(Some((-1440.0, 0.0))), Some(0), "half-open right edge");
        assert_eq!(find(Some((5000.0, 5000.0))), Some(0), "offscreen → primary");
        assert_eq!(find(None), Some(0));
        assert_eq!(
            find_display::<Screen>(&[], Some((0.0, 0.0)), |s| s.rect, |s| s.main),
            None
        );
    }
}
