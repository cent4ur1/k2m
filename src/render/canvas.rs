//! Pure-Rust premultiplied RGBA8 framebuffer and drawing primitives.

use std::fs::File;
use std::io::BufWriter;
use std::path::Path;

use crate::core::grid::Rgb;

/// Premultiplied RGBA8 pixel buffer (row-major, top-left origin).
#[derive(Debug, Clone)]
pub struct RgbaBuffer {
    pub width: u32,
    pub height: u32,
    pub data: Vec<u8>,
}

impl RgbaBuffer {
    pub fn new_transparent(width: u32, height: u32) -> Self {
        let len = (width as usize)
            .saturating_mul(height as usize)
            .saturating_mul(4);
        Self {
            width,
            height,
            data: vec![0u8; len],
        }
    }

    pub fn new_solid(width: u32, height: u32, r: u8, g: u8, b: u8, a: u8) -> Self {
        let mut buf = Self::new_transparent(width, height);
        buf.clear_premul(premul_rgba(r, g, b, a));
        buf
    }

    pub fn clear_transparent(&mut self) {
        self.data.fill(0);
    }

    pub fn clear_premul(&mut self, px: [u8; 4]) {
        for chunk in self.data.as_chunks_mut::<4>().0 {
            *chunk = px;
        }
    }

    /// Blends a premultiplied RGBA pixel using Porter-Duff source-over.
    #[inline]
    pub fn blend_premul(&mut self, x: i32, y: i32, src: [u8; 4]) {
        if x < 0 || y < 0 || x >= self.width as i32 || y >= self.height as i32 || src[3] == 0 {
            return;
        }
        let idx = ((y as usize) * (self.width as usize) + (x as usize)) * 4;
        if src[3] == 255 {
            self.data[idx..idx + 4].copy_from_slice(&src);
            return;
        }
        let inv_a = 255 - u32::from(src[3]);
        for c in 0..4 {
            let dst = u32::from(self.data[idx + c]);
            let out = u32::from(src[c]) + (dst * inv_a + 127) / 255;
            self.data[idx + c] = out.min(255) as u8;
        }
    }

    /// Blends a straight-alpha color `(r, g, b, alpha)` onto pixel `(x, y)`.
    #[inline]
    pub fn blend_straight(&mut self, x: i32, y: i32, r: u8, g: u8, b: u8, alpha: f32) {
        let a = (alpha.clamp(0.0, 1.0) * 255.0).round() as u8;
        if a == 0 {
            return;
        }
        self.blend_premul(x, y, premul_rgba(r, g, b, a));
    }

    /// Fills an integer rectangle `[x0, x1) x [y0, y1)` with straight RGB and alpha in `0..=1`.
    pub fn fill_rect_rgb(&mut self, x0: i32, y0: i32, x1: i32, y1: i32, rgb: Rgb, alpha: f32) {
        let a = (alpha.clamp(0.0, 1.0) * 255.0).round() as u8;
        if a == 0 {
            return;
        }
        let src = premul_rgba(rgb.r, rgb.g, rgb.b, a);
        let cx0 = x0.max(0).min(self.width as i32);
        let cy0 = y0.max(0).min(self.height as i32);
        let cx1 = x1.max(0).min(self.width as i32);
        let cy1 = y1.max(0).min(self.height as i32);
        if cx0 >= cx1 || cy0 >= cy1 {
            return;
        }

        let inv_a = 255 - u32::from(src[3]);
        let stride = self.width as usize * 4;
        for y in cy0..cy1 {
            let row_start = y as usize * stride;
            if src[3] == 255 {
                for x in cx0..cx1 {
                    let idx = row_start + x as usize * 4;
                    self.data[idx..idx + 4].copy_from_slice(&src);
                }
            } else {
                for x in cx0..cx1 {
                    let idx = row_start + x as usize * 4;
                    for c in 0..4 {
                        let dst = u32::from(self.data[idx + c]);
                        let out = u32::from(src[c]) + (dst * inv_a + 127) / 255;
                        self.data[idx + c] = out.min(255) as u8;
                    }
                }
            }
        }
    }

    /// Draws an integer-aligned rectangle outline of thickness `thickness` inside `[x0, y0, x1, y1]`.
    pub fn stroke_rect_rgb(&mut self, rect: [i32; 4], thickness: i32, rgb: Rgb, alpha: f32) {
        let [x0, y0, x1, y1] = rect;
        let t = thickness.max(1);
        self.fill_rect_rgb(x0, y0, x1, (y0 + t).min(y1), rgb, alpha);
        self.fill_rect_rgb(x0, (y1 - t).max(y0), x1, y1, rgb, alpha);
        self.fill_rect_rgb(
            x0,
            (y0 + t).min(y1),
            (x0 + t).min(x1),
            (y1 - t).max(y0),
            rgb,
            alpha,
        );
        self.fill_rect_rgb(
            (x1 - t).max(x0),
            (y0 + t).min(y1),
            x1,
            (y1 - t).max(y0),
            rgb,
            alpha,
        );
    }

    /// Converts premultiplied RGBA8 into premultiplied BGRA8 (used by Win32 and X11).
    pub fn to_bgra_premul(&self) -> Vec<u8> {
        let mut out = vec![0u8; self.data.len()];
        for (src, dst) in self
            .data
            .as_chunks::<4>()
            .0
            .iter()
            .zip(out.as_chunks_mut::<4>().0.iter_mut())
        {
            dst[0] = src[2];
            dst[1] = src[1];
            dst[2] = src[0];
            dst[3] = src[3];
        }
        out
    }

    /// Converts premultiplied RGBA8 into straight RGBA8 (for PNG export).
    pub fn to_straight_rgba(&self) -> Vec<u8> {
        let mut out = vec![0u8; self.data.len()];
        for (src, dst) in self
            .data
            .as_chunks::<4>()
            .0
            .iter()
            .zip(out.as_chunks_mut::<4>().0.iter_mut())
        {
            let a = u32::from(src[3]);
            if a == 0 {
                *dst = [0, 0, 0, 0];
            } else if a == 255 {
                *dst = *src;
            } else {
                dst[0] = ((u32::from(src[0]) * 255 + a / 2) / a).min(255) as u8;
                dst[1] = ((u32::from(src[1]) * 255 + a / 2) / a).min(255) as u8;
                dst[2] = ((u32::from(src[2]) * 255 + a / 2) / a).min(255) as u8;
                dst[3] = src[3];
            }
        }
        out
    }

    /// Composites `self` over a background `RgbaBuffer` of identical dimensions.
    pub fn composite_over(&self, bg: &RgbaBuffer) -> RgbaBuffer {
        assert_eq!(self.width, bg.width);
        assert_eq!(self.height, bg.height);
        let mut out = bg.clone();
        for (dst, src) in out
            .data
            .as_chunks_mut::<4>()
            .0
            .iter_mut()
            .zip(self.data.as_chunks::<4>().0.iter())
        {
            let sa = u32::from(src[3]);
            if sa == 0 {
                continue;
            }
            if sa == 255 {
                *dst = *src;
                continue;
            }
            let inv = 255 - sa;
            for c in 0..4 {
                dst[c] = (u32::from(src[c]) + (u32::from(dst[c]) * inv + 127) / 255).min(255) as u8;
            }
        }
        out
    }

    /// Saves buffer as an RGBA PNG image (un-premultiplied per PNG specification).
    pub fn save_png(&self, path: &Path) -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let file = File::create(path)?;
        let writer = BufWriter::new(file);
        let mut encoder = png::Encoder::new(writer, self.width, self.height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut png_writer = encoder
            .write_header()
            .map_err(|e| std::io::Error::other(e.to_string()))?;
        let straight = self.to_straight_rgba();
        png_writer
            .write_image_data(&straight)
            .map_err(|e| std::io::Error::other(e.to_string()))?;
        Ok(())
    }

    /// Decodes an RGBA PNG from raw bytes into straight-alpha `(width, height, rgba_bytes)`.
    pub fn decode_png_straight(bytes: &[u8]) -> Result<(u32, u32, Vec<u8>), String> {
        let mut decoder = png::Decoder::new(bytes);
        decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
        let mut reader = decoder.read_info().map_err(|e| e.to_string())?;
        let mut buf = vec![0u8; reader.output_buffer_size()];
        let info = reader.next_frame(&mut buf).map_err(|e| e.to_string())?;
        let src = &buf[..info.buffer_size()];
        let rgba = match info.color_type {
            png::ColorType::Rgba => src.to_vec(),
            png::ColorType::Rgb => {
                let mut out = Vec::with_capacity((info.width * info.height * 4) as usize);
                for px in src.as_chunks::<3>().0 {
                    out.extend_from_slice(&[px[0], px[1], px[2], 255]);
                }
                out
            }
            png::ColorType::GrayscaleAlpha => {
                let mut out = Vec::with_capacity((info.width * info.height * 4) as usize);
                for px in src.as_chunks::<2>().0 {
                    out.extend_from_slice(&[px[0], px[0], px[0], px[1]]);
                }
                out
            }
            png::ColorType::Grayscale => {
                let mut out = Vec::with_capacity((info.width * info.height * 4) as usize);
                for &g in src {
                    out.extend_from_slice(&[g, g, g, 255]);
                }
                out
            }
            png::ColorType::Indexed => return Err("unexpected indexed PNG".into()),
        };
        Ok((info.width, info.height, rgba))
    }
}

#[inline]
pub fn premul_rgba(r: u8, g: u8, b: u8, a: u8) -> [u8; 4] {
    let a32 = u32::from(a);
    [
        ((u32::from(r) * a32 + 127) / 255) as u8,
        ((u32::from(g) * a32 + 127) / 255) as u8,
        ((u32::from(b) * a32 + 127) / 255) as u8,
        a,
    ]
}
