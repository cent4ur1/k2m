//! Embedded application and tray icon assets compiled directly into the binary.

use crate::render::canvas::RgbaBuffer;

pub const APP_ICON_128_PNG: &[u8] = include_bytes!("../assets/icons/linux/128x128/k2m.png");
pub const TRAY_ICON_PNG: &[u8] = include_bytes!("../assets/icons/tray.png");
pub const TRAY_TEMPLATE_PNG: &[u8] = include_bytes!("../assets/icons/tray_template.png");
pub const WINDOWS_ICO_BYTES: &[u8] = include_bytes!("../assets/icons/k2m.ico");

/// Decodes the embedded 128x128 app icon as straight RGBA8 `(width, height, bytes)`.
pub fn decode_app_icon_128() -> Option<(u32, u32, Vec<u8>)> {
    RgbaBuffer::decode_png_straight(APP_ICON_128_PNG).ok()
}

/// Decodes the embedded cross-platform outlined solid-pointer tray icon (32x32).
pub fn decode_tray_icon() -> Option<(u32, u32, Vec<u8>)> {
    RgbaBuffer::decode_png_straight(TRAY_ICON_PNG).ok()
}

/// Decodes the embedded macOS template monochrome solid-pointer tray icon (36x36 @2x).
pub fn decode_tray_template() -> Option<(u32, u32, Vec<u8>)> {
    RgbaBuffer::decode_png_straight(TRAY_TEMPLATE_PNG).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_icons_decode_with_expected_dimensions() {
        let (w, h, rgba) = decode_app_icon_128().expect("128px app icon");
        assert_eq!((w, h), (128, 128));
        assert_eq!(rgba.len(), 128 * 128 * 4);

        let (tw, th, trgba) = decode_tray_icon().expect("tray icon");
        assert_eq!((tw, th), (32, 32));
        assert_eq!(trgba.len(), 32 * 32 * 4);

        let (mw, mh, mrgba) = decode_tray_template().expect("macOS tray template");
        assert_eq!((mw, mh), (36, 36));
        assert_eq!(mrgba.len(), 36 * 36 * 4);

        // ICO header starts with reserved=0, type=1.
        assert!(WINDOWS_ICO_BYTES.len() > 22);
        assert_eq!(&WINDOWS_ICO_BYTES[0..4], &[0, 0, 1, 0]);
    }
}
