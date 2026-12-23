//! Procedurally rendered K2M app icon.
//!
//! macOS `.icns` files need a 1024×1024 PNG source; `k2m --export-icon`
//! writes one, and the running app reuses a smaller render for its window icon.
//! Drawing it in code keeps the repository free of binary design files.

use crate::config::Accent;

fn rgb(r: u8, g: u8, b: u8) -> [f32; 3] {
    [r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0]
}

fn mix3(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    let t = t.clamp(0.0, 1.0);
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
}

/// Signed distance (in normalized icon units) from `(u, v)` to a rounded box.
fn sd_round_box(u: f32, v: f32, cx: f32, cy: f32, hw: f32, hh: f32, r: f32) -> f32 {
    let qx = (u - cx).abs() - (hw - r);
    let qy = (v - cy).abs() - (hh - r);
    let outside = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt();
    outside + qx.max(qy).min(0.0) - r
}

fn coverage(sd_pixels: f32) -> f32 {
    (0.5 - sd_pixels).clamp(0.0, 1.0)
}

/// Render the icon at `size` × `size` as straight-alpha RGBA bytes.
pub fn render(size: u32) -> Vec<u8> {
    let accent = {
        let c = crate::theme::accent_color(Accent::Ion);
        rgb(c.r(), c.g(), c.b())
    };
    let top = mix3(accent, [1.0, 1.0, 1.0], 0.24);
    let bottom = mix3(accent, [0.12, 0.24, 0.72], 0.52);
    let s = size as f32;
    let mut out = vec![0u8; (size * size * 4) as usize];

    for y in 0..size {
        for x in 0..size {
            let u = (x as f32 + 0.5) / s;
            let v = (y as f32 + 0.5) / s;

            // Card: rounded square with a little breathing room like macOS icons.
            let d_card = sd_round_box(u, v, 0.5, 0.5, 0.452, 0.452, 0.205) * s;
            let a_card = coverage(d_card);
            if a_card <= 0.0 {
                continue;
            }

            // Diagonal gradient.
            let t = ((u + v) * 0.5 - 0.06) / 0.88;
            let mut color = mix3(top, bottom, t);

            // Soft highlight in the top-left corner.
            let hl = ((u - 0.22).powi(2) + (v - 0.16).powi(2)).sqrt();
            let sheen = (1.0 - hl / 0.55).clamp(0.0, 1.0).powf(2.2) * 0.20;
            color = mix3(color, [1.0, 1.0, 1.0], sheen);

            // Subtle inner rim highlight.
            let rim = (sd_round_box(u, v, 0.5, 0.5, 0.425, 0.425, 0.185) * s).abs();
            let rim_a = (1.0 - rim / (s * 0.012)).clamp(0.0, 1.0) * 0.22 * (1.0 - v * 0.6);
            color = mix3(color, [1.0, 1.0, 1.0], rim_a);

            // 3 × 3 grid lines inside a 0.60 × 0.60 area.
            let line_half = 0.0105;
            let mut line_cov = 0.0f32;
            for c in [0.40f32, 0.60] {
                let d = sd_round_box(u, v, c, 0.5, line_half, 0.30, line_half) * s;
                line_cov = line_cov.max(coverage(d));
            }
            for r in [0.40f32, 0.60] {
                let d = sd_round_box(u, v, 0.5, r, 0.30, line_half, line_half) * s;
                line_cov = line_cov.max(coverage(d));
            }
            color = mix3(color, [1.0, 1.0, 1.0], line_cov * 0.36);

            // Selected cell (column 3, row 1) with a soft drop shadow.
            let shadow = sd_round_box(u, v, 0.70, 0.315, 0.082, 0.082, 0.034) * s;
            let shadow_a = (1.0 - (shadow / (s * 0.045)).clamp(0.0, 1.0)).powf(2.0) * 0.30;
            color = mix3(color, [0.02, 0.05, 0.16], shadow_a);

            let cell = sd_round_box(u, v, 0.70, 0.30, 0.080, 0.080, 0.032) * s;
            let cell_a = coverage(cell);
            color = mix3(color, [1.0, 1.0, 1.0], cell_a * 0.97);

            let index = ((y * size + x) * 4) as usize;
            out[index] = (color[0].clamp(0.0, 1.0) * 255.0).round() as u8;
            out[index + 1] = (color[1].clamp(0.0, 1.0) * 255.0).round() as u8;
            out[index + 2] = (color[2].clamp(0.0, 1.0) * 255.0).round() as u8;
            out[index + 3] = (a_card * 255.0).round() as u8;
        }
    }
    out
}

/// Window icon for the settings window.
pub fn window_icon() -> egui::IconData {
    let size = 256;
    egui::IconData {
        rgba: render(size),
        width: size,
        height: size,
    }
}
