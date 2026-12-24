//! Pure-Rust software rasterizer for `egui::ClippedPrimitive` meshes.
//! Renders crisp, GPU-independent UI frames into an `RgbaBuffer` across all OSes.

use std::collections::HashMap;

use egui::epaint::{ImageData, Mesh, Primitive, Vertex};
use egui::{ClippedPrimitive, TextureId, TexturesDelta};

use crate::render::canvas::RgbaBuffer;

#[derive(Clone)]
struct SoftwareTexture {
    width: usize,
    height: usize,
    /// Premultiplied sRGBA8 texels matching egui's internal representation.
    pixels: Vec<[u8; 4]>,
}

/// Stateful `egui` software renderer caching font and icon textures between frames.
#[derive(Default)]
pub struct EguiSoftwareRenderer {
    textures: HashMap<TextureId, SoftwareTexture>,
}

impl EguiSoftwareRenderer {
    pub fn new() -> Self {
        Self::default()
    }

    /// Applies texture uploads/updates from `FullOutput::textures_delta`.
    pub fn update_textures(&mut self, delta: &TexturesDelta) {
        for (id, image_delta) in &delta.set {
            self.apply_texture_delta(*id, image_delta);
        }
    }

    /// Releases textures marked for deletion after painting.
    pub fn free_textures(&mut self, delta: &TexturesDelta) {
        for id in &delta.free {
            self.textures.remove(id);
        }
    }

    fn apply_texture_delta(&mut self, id: TextureId, delta: &egui::epaint::ImageDelta) {
        let (patch_w, patch_h, patch_pixels) = decode_image_data(&delta.image);
        match delta.pos {
            None => {
                self.textures.insert(
                    id,
                    SoftwareTexture {
                        width: patch_w,
                        height: patch_h,
                        pixels: patch_pixels,
                    },
                );
            }
            Some([px, py]) => {
                if let Some(tex) = self.textures.get_mut(&id) {
                    for y in 0..patch_h {
                        let dst_y = py + y;
                        if dst_y >= tex.height {
                            continue;
                        }
                        for x in 0..patch_w {
                            let dst_x = px + x;
                            if dst_x < tex.width {
                                tex.pixels[dst_y * tex.width + dst_x] =
                                    patch_pixels[y * patch_w + x];
                            }
                        }
                    }
                }
            }
        }
    }

    /// Rasterizes tessellated `egui` shapes into `target` (premultiplied RGBA8).
    pub fn paint(
        &self,
        target: &mut RgbaBuffer,
        pixels_per_point: f32,
        primitives: &[ClippedPrimitive],
        clear_color: [u8; 4],
    ) {
        target.clear_premul(clear_color);
        let ppp = pixels_per_point.max(0.5);
        let tw = target.width as i32;
        let th = target.height as i32;

        for ClippedPrimitive {
            clip_rect,
            primitive,
        } in primitives
        {
            let clip_x0 = (clip_rect.min.x * ppp).floor().max(0.0) as i32;
            let clip_y0 = (clip_rect.min.y * ppp).floor().max(0.0) as i32;
            let clip_x1 = (clip_rect.max.x * ppp).ceil().min(tw as f32) as i32;
            let clip_y1 = (clip_rect.max.y * ppp).ceil().min(th as f32) as i32;
            if clip_x0 >= clip_x1 || clip_y0 >= clip_y1 {
                continue;
            }

            if let Primitive::Mesh(mesh) = primitive {
                self.rasterize_mesh(target, mesh, ppp, [clip_x0, clip_y0, clip_x1, clip_y1]);
            }
        }
    }

    fn rasterize_mesh(&self, target: &mut RgbaBuffer, mesh: &Mesh, ppp: f32, clip: [i32; 4]) {
        let tex = self.textures.get(&mesh.texture_id);
        for tri in mesh.indices.as_chunks::<3>().0 {
            let v0 = mesh.vertices[tri[0] as usize];
            let v1 = mesh.vertices[tri[1] as usize];
            let v2 = mesh.vertices[tri[2] as usize];
            rasterize_triangle(target, v0, v1, v2, ppp, clip, tex);
        }
    }
}

fn decode_image_data(data: &ImageData) -> (usize, usize, Vec<[u8; 4]>) {
    match data {
        ImageData::Color(color_img) => {
            let pixels = color_img
                .pixels
                .iter()
                .map(|c| c.to_array())
                .collect::<Vec<_>>();
            (color_img.size[0], color_img.size[1], pixels)
        }
        ImageData::Font(font_img) => {
            let pixels = font_img
                .srgba_pixels(None)
                .map(|c| c.to_array())
                .collect::<Vec<_>>();
            (font_img.size[0], font_img.size[1], pixels)
        }
    }
}

fn rasterize_triangle(
    target: &mut RgbaBuffer,
    v0: Vertex,
    v1: Vertex,
    v2: Vertex,
    ppp: f32,
    clip: [i32; 4],
    tex: Option<&SoftwareTexture>,
) {
    let x0 = v0.pos.x * ppp;
    let y0 = v0.pos.y * ppp;
    let x1 = v1.pos.x * ppp;
    let y1 = v1.pos.y * ppp;
    let x2 = v2.pos.x * ppp;
    let y2 = v2.pos.y * ppp;

    let area = edge_fn(x0, y0, x1, y1, x2, y2);
    if area.abs() < 1e-4 {
        return;
    }

    let min_x = x0.min(x1).min(x2).floor().max(clip[0] as f32) as i32;
    let min_y = y0.min(y1).min(y2).floor().max(clip[1] as f32) as i32;
    let max_x = x0.max(x1).max(x2).ceil().min(clip[2] as f32) as i32;
    let max_y = y0.max(y1).max(y2).ceil().min(clip[3] as f32) as i32;
    if min_x >= max_x || min_y >= max_y {
        return;
    }

    let inv_area = 1.0 / area;
    let c0 = v0.color.to_array();
    let c1 = v1.color.to_array();
    let c2 = v2.color.to_array();
    let flat_color = c0 == c1 && c1 == c2;

    // Detect untextured solid triangles (egui uses white texel at UV ~(0,0) for solid shapes).
    let uv_constant = (v0.uv.x - v1.uv.x).abs() < 1e-6
        && (v1.uv.x - v2.uv.x).abs() < 1e-6
        && (v0.uv.y - v1.uv.y).abs() < 1e-6
        && (v1.uv.y - v2.uv.y).abs() < 1e-6;
    let const_texel = if uv_constant {
        tex.map(|t| sample_bilinear(t, v0.uv.x, v0.uv.y))
    } else {
        None
    };

    let positive = area > 0.0;
    let (ax, ay, bx, by, cx, cy) = if positive {
        (x0, y0, x1, y1, x2, y2)
    } else {
        (x0, y0, x2, y2, x1, y1)
    };
    let top_left_0 = is_top_left(bx, by, cx, cy);
    let top_left_1 = is_top_left(cx, cy, ax, ay);
    let top_left_2 = is_top_left(ax, ay, bx, by);
    let stride = target.width as usize * 4;

    for py in min_y..max_y {
        let sy = py as f32 + 0.5;
        let row_offset = py as usize * stride;
        for px in min_x..max_x {
            let sx = px as f32 + 0.5;
            let e0 = edge_fn(bx, by, cx, cy, sx, sy);
            let e1 = edge_fn(cx, cy, ax, ay, sx, sy);
            let e2 = edge_fn(ax, ay, bx, by, sx, sy);

            // Standard top-left fill rule prevents double-blending shared edges of translucent quads.
            let inside = (e0 > 0.0 || (e0 == 0.0 && top_left_0))
                && (e1 > 0.0 || (e1 == 0.0 && top_left_1))
                && (e2 > 0.0 || (e2 == 0.0 && top_left_2));
            if !inside {
                continue;
            }

            let (w0, w1, w2) = if positive {
                (e0, e1, e2)
            } else {
                (-e0, -e2, -e1)
            };

            let b0 = w0 * inv_area;
            let b1 = w1 * inv_area;
            let b2 = w2 * inv_area;

            let vc = if flat_color {
                c0
            } else {
                [
                    (f32::from(c0[0]) * b0 + f32::from(c1[0]) * b1 + f32::from(c2[0]) * b2)
                        .clamp(0.0, 255.0) as u8,
                    (f32::from(c0[1]) * b0 + f32::from(c1[1]) * b1 + f32::from(c2[1]) * b2)
                        .clamp(0.0, 255.0) as u8,
                    (f32::from(c0[2]) * b0 + f32::from(c1[2]) * b1 + f32::from(c2[2]) * b2)
                        .clamp(0.0, 255.0) as u8,
                    (f32::from(c0[3]) * b0 + f32::from(c1[3]) * b1 + f32::from(c2[3]) * b2)
                        .clamp(0.0, 255.0) as u8,
                ]
            };

            let src = match (const_texel, tex) {
                (Some(t), _) => mul_rgba(vc, t),
                (None, Some(t)) => {
                    let u = v0.uv.x * b0 + v1.uv.x * b1 + v2.uv.x * b2;
                    let v = v0.uv.y * b0 + v1.uv.y * b1 + v2.uv.y * b2;
                    mul_rgba(vc, sample_bilinear(t, u, v))
                }
                (None, None) => vc,
            };

            let sa = src[3];
            if sa == 0 {
                continue;
            }
            let idx = row_offset + px as usize * 4;
            if sa == 255 {
                target.data[idx..idx + 4].copy_from_slice(&src);
            } else {
                let inv = 255 - u32::from(sa);
                for c in 0..4 {
                    let dst = u32::from(target.data[idx + c]);
                    target.data[idx + c] =
                        (u32::from(src[c]) + (dst * inv + 127) / 255).min(255) as u8;
                }
            }
        }
    }
}

#[inline]
fn edge_fn(ax: f32, ay: f32, bx: f32, by: f32, cx: f32, cy: f32) -> f32 {
    (cx - ax) * (by - ay) - (cy - ay) * (bx - ax)
}

#[inline]
fn is_top_left(ax: f32, ay: f32, bx: f32, by: f32) -> bool {
    let dy = by - ay;
    let dx = bx - ax;
    dy > 0.0 || (dy == 0.0 && dx < 0.0)
}

#[inline]
fn mul_rgba(a: [u8; 4], b: [u8; 4]) -> [u8; 4] {
    [
        ((u32::from(a[0]) * u32::from(b[0]) + 127) / 255) as u8,
        ((u32::from(a[1]) * u32::from(b[1]) + 127) / 255) as u8,
        ((u32::from(a[2]) * u32::from(b[2]) + 127) / 255) as u8,
        ((u32::from(a[3]) * u32::from(b[3]) + 127) / 255) as u8,
    ]
}

#[inline]
fn sample_bilinear(tex: &SoftwareTexture, u: f32, v: f32) -> [u8; 4] {
    if tex.width == 0 || tex.height == 0 {
        return [255, 255, 255, 255];
    }
    let fx = (u * tex.width as f32 - 0.5).clamp(0.0, (tex.width - 1) as f32);
    let fy = (v * tex.height as f32 - 0.5).clamp(0.0, (tex.height - 1) as f32);
    let x0 = fx.floor() as usize;
    let y0 = fy.floor() as usize;
    let x1 = (x0 + 1).min(tex.width - 1);
    let y1 = (y0 + 1).min(tex.height - 1);
    let tx = fx - x0 as f32;
    let ty = fy - y0 as f32;

    let p00 = tex.pixels[y0 * tex.width + x0];
    let p10 = tex.pixels[y0 * tex.width + x1];
    let p01 = tex.pixels[y1 * tex.width + x0];
    let p11 = tex.pixels[y1 * tex.width + x1];

    let w00 = (1.0 - tx) * (1.0 - ty);
    let w10 = tx * (1.0 - ty);
    let w01 = (1.0 - tx) * ty;
    let w11 = tx * ty;

    let mut out = [0u8; 4];
    for c in 0..4 {
        let val = f32::from(p00[c]) * w00
            + f32::from(p10[c]) * w10
            + f32::from(p01[c]) * w01
            + f32::from(p11[c]) * w11;
        out[c] = val.round().clamp(0.0, 255.0) as u8;
    }
    out
}

/// Convenience helper for headless/unit-test rendering of an `egui` UI frame.
pub fn render_egui_frame(
    ctx: &egui::Context,
    renderer: &mut EguiSoftwareRenderer,
    width_pts: f32,
    height_pts: f32,
    pixels_per_point: f32,
    clear_color: [u8; 4],
    run_ui: impl FnMut(&egui::Context),
) -> (RgbaBuffer, egui::FullOutput) {
    let raw_input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(width_pts, height_pts),
        )),
        ..Default::default()
    };
    ctx.set_pixels_per_point(pixels_per_point);
    let full_output = ctx.run(raw_input, run_ui);
    renderer.update_textures(&full_output.textures_delta);
    let primitives = ctx.tessellate(full_output.shapes.clone(), pixels_per_point);
    let phys_w = (width_pts * pixels_per_point).round().max(1.0) as u32;
    let phys_h = (height_pts * pixels_per_point).round().max(1.0) as u32;
    let mut buf = RgbaBuffer::new_transparent(phys_w, phys_h);
    renderer.paint(&mut buf, pixels_per_point, &primitives, clear_color);
    renderer.free_textures(&full_output.textures_delta);
    (buf, full_output)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_egui_ui_with_text_and_shapes() {
        let ctx = egui::Context::default();
        let mut renderer = EguiSoftwareRenderer::new();
        let clear = [24, 24, 28, 255];
        let (buf, _) = render_egui_frame(&ctx, &mut renderer, 320.0, 180.0, 1.0, clear, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                ui.heading("Key to Mouse");
                let _ = ui.button("Open settings");
            });
        });
        assert_eq!(buf.width, 320);
        assert_eq!(buf.height, 180);
        // Verify non-uniform pixels (UI actually rasterized over the clear color).
        let changed = buf.data.as_chunks::<4>().0.iter().any(|&px| px != clear);
        assert!(changed);
    }
}
