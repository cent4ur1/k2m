//! Square-cornered, crisp dark-neutral UI palette and `egui` styling for K2M Settings.

use egui::{Color32, CornerRadius, FontId, Stroke, Style, TextStyle, Visuals};

pub const BG_WINDOW: Color32 = Color32::from_rgb(20, 21, 25);
pub const BG_SIDEBAR: Color32 = Color32::from_rgb(15, 16, 20);
pub const BG_CARD: Color32 = Color32::from_rgb(27, 29, 35);
pub const BG_INPUT: Color32 = Color32::from_rgb(34, 37, 45);
pub const BG_INPUT_HOVER: Color32 = Color32::from_rgb(44, 48, 58);
pub const BG_TITLEBAR: Color32 = Color32::from_rgb(13, 14, 18);

pub const BORDER_SUBTLE: Color32 = Color32::from_rgb(45, 49, 58);
pub const BORDER_STRONG: Color32 = Color32::from_rgb(70, 76, 90);

pub const TEXT_PRIMARY: Color32 = Color32::from_rgb(240, 242, 246);
pub const TEXT_SECONDARY: Color32 = Color32::from_rgb(158, 166, 180);
pub const TEXT_MUTED: Color32 = Color32::from_rgb(116, 123, 136);

pub const ACCENT: Color32 = Color32::from_rgb(224, 130, 68);
pub const ACCENT_FILL: Color32 = Color32::from_rgb(56, 38, 25);
pub const STATUS_OK: Color32 = Color32::from_rgb(84, 196, 126);
pub const STATUS_WARN: Color32 = Color32::from_rgb(230, 176, 72);
pub const STATUS_ERR: Color32 = Color32::from_rgb(224, 92, 92);

/// Window clear color (premultiplied RGBA matching `BG_WINDOW`).
pub const CLEAR_PREMUL: [u8; 4] = [20, 21, 25, 255];

/// Applies strict square-cornered (`CornerRadius::ZERO`) dark-neutral styling to `ctx`.
pub fn apply_square_theme(ctx: &egui::Context) {
    let mut visuals = Visuals::dark();
    visuals.window_corner_radius = CornerRadius::ZERO;
    visuals.menu_corner_radius = CornerRadius::ZERO;
    visuals.panel_fill = BG_WINDOW;
    visuals.window_fill = BG_WINDOW;
    visuals.extreme_bg_color = BG_SIDEBAR;
    visuals.faint_bg_color = BG_CARD;
    visuals.window_stroke = Stroke::new(1.0_f32, BORDER_SUBTLE);

    visuals.selection.bg_fill = ACCENT;
    visuals.selection.stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);

    visuals.widgets.noninteractive.corner_radius = CornerRadius::ZERO;
    visuals.widgets.noninteractive.bg_fill = BG_CARD;
    visuals.widgets.noninteractive.weak_bg_fill = BG_CARD;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, BORDER_SUBTLE);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);

    visuals.widgets.inactive.corner_radius = CornerRadius::ZERO;
    visuals.widgets.inactive.bg_fill = BG_INPUT;
    visuals.widgets.inactive.weak_bg_fill = BG_INPUT;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, BORDER_SUBTLE);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);

    visuals.widgets.hovered.corner_radius = CornerRadius::ZERO;
    visuals.widgets.hovered.bg_fill = BG_INPUT_HOVER;
    visuals.widgets.hovered.weak_bg_fill = BG_INPUT_HOVER;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, ACCENT);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);

    visuals.widgets.active.corner_radius = CornerRadius::ZERO;
    visuals.widgets.active.bg_fill = ACCENT_FILL;
    visuals.widgets.active.weak_bg_fill = ACCENT_FILL;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, ACCENT);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);

    visuals.widgets.open.corner_radius = CornerRadius::ZERO;
    visuals.widgets.open.bg_fill = BG_INPUT_HOVER;
    visuals.widgets.open.weak_bg_fill = BG_INPUT_HOVER;
    visuals.widgets.open.bg_stroke = Stroke::new(1.0_f32, ACCENT);
    visuals.widgets.open.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);

    let mut style = Style {
        visuals,
        ..Default::default()
    };
    style.spacing.item_spacing = egui::vec2(8.0, 8.0);
    style.spacing.button_padding = egui::vec2(10.0, 5.0);
    style.spacing.interact_size = egui::vec2(36.0, 26.0);
    style.text_styles.insert(
        TextStyle::Heading,
        FontId::new(17.0, egui::FontFamily::Proportional),
    );
    style.text_styles.insert(
        TextStyle::Body,
        FontId::new(13.0, egui::FontFamily::Proportional),
    );
    style.text_styles.insert(
        TextStyle::Button,
        FontId::new(12.5, egui::FontFamily::Proportional),
    );
    style.text_styles.insert(
        TextStyle::Small,
        FontId::new(11.5, egui::FontFamily::Proportional),
    );
    ctx.set_style(style);
}
