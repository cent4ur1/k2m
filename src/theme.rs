//! Visual language shared by the settings window and the overlay.

use std::sync::Arc;

use egui::epaint::Shadow;
use egui::{Color32, FontData, FontDefinitions, FontFamily, FontId, Stroke, TextStyle, Visuals};

use crate::config::Accent;

// Core surfaces -------------------------------------------------------------
pub const BG: Color32 = Color32::from_rgb(0x09, 0x0D, 0x15);
pub const SIDEBAR: Color32 = Color32::from_rgb(0x0B, 0x10, 0x19);
pub const SURFACE: Color32 = Color32::from_rgb(0x11, 0x18, 0x24);
pub const SURFACE_RAISED: Color32 = Color32::from_rgb(0x16, 0x1F, 0x2E);
pub const SURFACE_HOVER: Color32 = Color32::from_rgb(0x1B, 0x26, 0x38);
pub const BORDER: Color32 = Color32::from_rgb(0x22, 0x2D, 0x40);
pub const BORDER_SOFT: Color32 = Color32::from_rgb(0x19, 0x22, 0x32);

// Type ----------------------------------------------------------------------
pub const TEXT: Color32 = Color32::from_rgb(0xF2, 0xF6, 0xFF);
pub const TEXT_SECONDARY: Color32 = Color32::from_rgb(0xA7, 0xB4, 0xCB);
pub const TEXT_MUTED: Color32 = Color32::from_rgb(0x70, 0x7F, 0x99);
pub const TEXT_FAINT: Color32 = Color32::from_rgb(0x4C, 0x5A, 0x72);

// Signals -------------------------------------------------------------------
pub const SUCCESS: Color32 = Color32::from_rgb(0x61, 0xDF, 0xA7);
pub const WARNING: Color32 = Color32::from_rgb(0xFF, 0xC4, 0x6B);
pub const DANGER: Color32 = Color32::from_rgb(0xFF, 0x80, 0x89);

/// Near-black used for text drawn on top of an accent fill.
pub const ON_ACCENT: Color32 = Color32::from_rgb(0x06, 0x0D, 0x18);

/// The dark background behind the grid in the overlay.
pub const SCRIM: Color32 = Color32::from_rgb(0x05, 0x08, 0x0E);

pub fn accent_color(accent: Accent) -> Color32 {
    match accent {
        Accent::Ion => Color32::from_rgb(0x7D, 0xA8, 0xFF),
        Accent::Mint => Color32::from_rgb(0x62, 0xE5, 0xB2),
        Accent::Ember => Color32::from_rgb(0xFF, 0xA7, 0x6D),
        Accent::Orchid => Color32::from_rgb(0xC5, 0x9C, 0xFF),
        Accent::Rose => Color32::from_rgb(0xFF, 0x88, 0xA8),
    }
}

/// Copy of a colour with a different opacity (input alpha is replaced).
pub fn with_alpha(color: Color32, alpha: f32) -> Color32 {
    let [r, g, b, _] = color.to_srgba_unmultiplied();
    let alpha = (alpha.clamp(0.0, 1.0) * 255.0).round() as u8;
    Color32::from_rgba_unmultiplied(r, g, b, alpha)
}

/// Multiply an existing colour's alpha by `factor` (used for fade-in).
pub fn fade(color: Color32, factor: f32) -> Color32 {
    let [r, g, b, _] = color.to_srgba_unmultiplied();
    let alpha = (color.a() as f32 * factor.clamp(0.0, 1.0)).round() as u8;
    Color32::from_rgba_unmultiplied(r, g, b, alpha)
}

/// White at the given opacity.
pub fn white(alpha: f32) -> Color32 {
    with_alpha(Color32::WHITE, alpha)
}

/// Black at the given opacity.
pub fn black(alpha: f32) -> Color32 {
    with_alpha(Color32::BLACK, alpha)
}

/// Linear blend from `a` to `b`.
pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let lerp = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    let a = a.to_srgba_unmultiplied();
    let b = b.to_srgba_unmultiplied();
    Color32::from_rgba_unmultiplied(
        lerp(a[0], b[0]),
        lerp(a[1], b[1]),
        lerp(a[2], b[2]),
        lerp(a[3], b[3]),
    )
}

// Fonts ---------------------------------------------------------------------

const FAMILY_MEDIUM: &str = "Inter Medium";
const FAMILY_SEMIBOLD: &str = "Inter SemiBold";
const FAMILY_BOLD: &str = "Inter Bold";
const FAMILY_MONO_BOLD: &str = "Mono Bold";

pub fn font_regular(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}

pub fn font_medium(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(FAMILY_MEDIUM.into()))
}

pub fn font_semibold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(FAMILY_SEMIBOLD.into()))
}

pub fn font_bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(FAMILY_BOLD.into()))
}

pub fn font_mono(size: f32) -> FontId {
    FontId::new(size, FontFamily::Monospace)
}

pub fn font_mono_bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(FAMILY_MONO_BOLD.into()))
}

/// Install the bundled Inter and JetBrains Mono faces and the K2M dark style.
pub fn setup(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();

    let mut add_font = |name: &str, bytes: &'static [u8]| {
        fonts
            .font_data
            .insert(name.to_owned(), Arc::new(FontData::from_static(bytes)));
    };
    add_font(
        "Inter Regular",
        include_bytes!("../assets/fonts/Inter-Regular.ttf"),
    );
    add_font(
        "Inter Medium",
        include_bytes!("../assets/fonts/Inter-Medium.ttf"),
    );
    add_font(
        "Inter SemiBold",
        include_bytes!("../assets/fonts/Inter-SemiBold.ttf"),
    );
    add_font(
        "Inter Bold",
        include_bytes!("../assets/fonts/Inter-Bold.ttf"),
    );
    add_font(
        "JetBrains Mono Medium",
        include_bytes!("../assets/fonts/JetBrainsMono-Medium.ttf"),
    );
    add_font(
        "JetBrains Mono Bold",
        include_bytes!("../assets/fonts/JetBrainsMono-Bold.ttf"),
    );

    let icons = "egui-icons".to_owned();
    fonts.families.insert(
        FontFamily::Proportional,
        vec!["Inter Regular".to_owned(), icons.clone()],
    );
    fonts.families.insert(
        FontFamily::Monospace,
        vec![
            "JetBrains Mono Medium".to_owned(),
            "Inter Regular".to_owned(),
            icons.clone(),
        ],
    );

    for (family, face, fallback) in [
        (FAMILY_MEDIUM, "Inter Medium", "Inter Regular"),
        (FAMILY_SEMIBOLD, "Inter SemiBold", "Inter Regular"),
        (FAMILY_BOLD, "Inter Bold", "Inter Regular"),
        (
            FAMILY_MONO_BOLD,
            "JetBrains Mono Bold",
            "JetBrains Mono Medium",
        ),
    ] {
        fonts.families.insert(
            FontFamily::Name(family.into()),
            vec![face.to_owned(), fallback.to_owned(), icons.clone()],
        );
    }

    ctx.set_fonts(fonts);

    ctx.set_theme(egui::ThemePreference::Dark);
    ctx.all_styles_mut(|style| {
        style
            .text_styles
            .insert(TextStyle::Body, font_regular(14.0));
        style
            .text_styles
            .insert(TextStyle::Button, font_medium(14.0));
        style
            .text_styles
            .insert(TextStyle::Small, font_regular(12.0));
        style
            .text_styles
            .insert(TextStyle::Heading, font_semibold(26.0));
        style
            .text_styles
            .insert(TextStyle::Monospace, font_mono(13.0));
        style.spacing.item_spacing = egui::vec2(8.0, 8.0);
        style.spacing.button_padding = egui::vec2(14.0, 8.0);
        style.spacing.interact_size.y = 36.0;
    });

    let mut visuals = Visuals::dark();
    visuals.panel_fill = BG;
    visuals.window_fill = BG;
    visuals.extreme_bg_color = BG;
    visuals.faint_bg_color = SURFACE;
    visuals.override_text_color = Some(TEXT);
    visuals.hyperlink_color = accent_color(Accent::Ion);
    visuals.selection.bg_fill = with_alpha(accent_color(Accent::Ion), 0.35);
    visuals.selection.stroke = Stroke::new(1.0, TEXT);
    visuals.widgets.noninteractive.bg_fill = SURFACE;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, BORDER);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, TEXT);
    visuals.widgets.inactive.bg_fill = SURFACE_RAISED;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, BORDER);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, TEXT);
    visuals.widgets.hovered.bg_fill = SURFACE_HOVER;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, BORDER);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0, TEXT);
    visuals.widgets.active.bg_fill = SURFACE_HOVER;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0, accent_color(Accent::Ion));
    visuals.widgets.active.fg_stroke = Stroke::new(1.0, TEXT);
    visuals.window_shadow = Shadow::NONE;
    visuals.popup_shadow = Shadow::NONE;
    visuals.window_corner_radius = egui::CornerRadius::ZERO;
    visuals.menu_corner_radius = egui::CornerRadius::ZERO;
    for widget in [
        &mut visuals.widgets.noninteractive,
        &mut visuals.widgets.inactive,
        &mut visuals.widgets.hovered,
        &mut visuals.widgets.active,
        &mut visuals.widgets.open,
    ] {
        widget.corner_radius = egui::CornerRadius::ZERO;
    }
    visuals.handle_shape = egui::style::HandleShape::Rect { aspect_ratio: 1.0 };
    ctx.set_visuals_of(egui::Theme::Dark, visuals);
}
