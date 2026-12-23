//! The K2M settings window: navigation rail plus five pages.
//!
//! Cards use egui's normal layout engine (so text wraps and heights adapt),
//! while controls come from the custom-painted widgets in [`super::widgets`].

use std::time::Duration;

use egui::{
    Align, Align2, Color32, CornerRadius, Frame, Layout, Margin, Rect, Response, RichText, Sense,
    Stroke, StrokeKind, Ui, UiBuilder, Vec2, pos2, vec2,
};

use crate::action::Action;
use crate::config::{Accent, Config, Hotkey};
use crate::platform;
use crate::theme::{self, accent_color};
use crate::ui::page::Page;
use crate::ui::widgets::{self, ButtonKind, Icon};
use crate::ui::{K2mApp, Snapshot};

/// Left navigation rail width in points.
const RAIL_WIDTH: f32 = 236.0;
/// Top of the scrolling page body.
const BODY_TOP: f32 = 110.0;

/// Render the whole settings window into `ui`.
pub fn show(ui: &mut Ui, app: &mut K2mApp, snap: &Snapshot) {
    let screen = ui.max_rect();
    let accent = accent_color(app.config.accent);
    ui.painter()
        .rect_filled(screen, CornerRadius::ZERO, theme::BG);

    paint_rail(ui, app, snap, accent);
    paint_content(ui, app, snap, accent);
}

// ---------------------------------------------------------------------------
// Navigation rail
// ---------------------------------------------------------------------------

fn paint_rail(ui: &mut Ui, app: &mut K2mApp, snap: &Snapshot, accent: Color32) {
    let screen = ui.max_rect();
    let rail = Rect::from_min_size(screen.min, vec2(RAIL_WIDTH, screen.height()));
    let painter = ui.painter().clone();
    painter.rect_filled(rail, CornerRadius::ZERO, theme::SIDEBAR);

    // Brand -----------------------------------------------------------------
    let logo = Rect::from_min_size(
        pos2(rail.left() + 24.0, rail.top() + 26.0),
        vec2(36.0, 36.0),
    );
    widgets::paint_logo(&painter, logo, accent, 1.0);
    painter.text(
        pos2(logo.right() + 12.0, logo.top() + 11.0),
        Align2::LEFT_CENTER,
        "K2M",
        theme::font_bold(20.0),
        theme::TEXT,
    );
    painter.text(
        pos2(logo.right() + 12.0, logo.top() + 29.0),
        Align2::LEFT_CENTER,
        "keyboard two mouse",
        theme::font_regular(11.5),
        theme::TEXT_MUTED,
    );

    // Navigation --------------------------------------------------------------
    let nav_top = rail.top() + 102.0;
    painter.text(
        pos2(rail.left() + 26.0, nav_top),
        Align2::LEFT_CENTER,
        "WORKSPACE",
        theme::font_semibold(9.5),
        theme::TEXT_FAINT,
    );

    let nav_rect = Rect::from_min_size(
        pos2(rail.left() + 14.0, nav_top + 18.0),
        vec2(RAIL_WIDTH - 28.0, 5.0 * 46.0),
    );
    let mut clicked_page = None;
    let warning_dot = (!snap.accessibility || !snap.backend_supported).then_some(theme::WARNING);
    ui.scope_builder(
        UiBuilder::new()
            .max_rect(nav_rect)
            .layout(Layout::top_down(Align::Min)),
        |ui| {
            ui.spacing_mut().item_spacing = vec2(0.0, 4.0);
            for page in Page::ALL {
                let (icon, dot) = match page {
                    Page::General => (Icon::Sliders, None),
                    Page::Appearance => (Icon::Swatches, None),
                    Page::Actions => (Icon::Cursor, None),
                    Page::Permissions => (Icon::Shield, warning_dot),
                    Page::About => (Icon::Info, None),
                };
                let selected = app.page == page;
                let response = widgets::nav_item(ui, icon, page.nav_label(), selected, accent, dot);
                if response.clicked() && !selected {
                    clicked_page = Some(page);
                }
                ui.add_space(2.0);
            }
        },
    );
    if let Some(page) = clicked_page {
        app.page = page;
        app.scroll = 0.0;
    }

    // Status card -------------------------------------------------------------
    let card_w = RAIL_WIDTH - 32.0;
    let card_h = 92.0;
    let card = Rect::from_min_size(
        pos2(rail.left() + 16.0, rail.bottom() - 60.0 - card_h),
        vec2(card_w, card_h),
    );
    painter.rect_filled(card, CornerRadius::same(14), theme::SURFACE);
    painter.rect_stroke(
        card,
        CornerRadius::same(14),
        Stroke::new(1.0, theme::BORDER_SOFT),
        StrokeKind::Inside,
    );

    let time = ui.input(|i| i.time) as f32;
    let (title, detail, color) = if !snap.backend_supported {
        (
            "Preview only",
            "Input backend coming soon",
            theme::TEXT_MUTED,
        )
    } else if !app.config.enabled {
        ("K2M is paused", "Turn it on in General", theme::WARNING)
    } else if snap.accessibility && snap.tap_installed {
        ("K2M is ready", "Press the hotkey anywhere", theme::SUCCESS)
    } else if snap.accessibility {
        ("Starting K2M", "Installing the key listener", accent)
    } else {
        (
            "Permission needed",
            "Grant Accessibility access",
            theme::WARNING,
        )
    };

    let dot_center = pos2(card.left() + 22.0, card.top() + 27.0);
    let active = color == theme::SUCCESS || color == accent;
    if active {
        let pulse = (time * 2.2).sin() * 0.5 + 0.5;
        painter.circle_filled(
            dot_center,
            7.0 + pulse * 3.0,
            theme::with_alpha(color, 0.16 * (1.0 - pulse * 0.6)),
        );
    }
    painter.circle_filled(dot_center, 4.0, color);
    painter.text(
        pos2(card.left() + 36.0, dot_center.y),
        Align2::LEFT_CENTER,
        title,
        theme::font_semibold(13.0),
        theme::TEXT,
    );
    painter.text(
        pos2(card.left() + 16.0, card.top() + 52.0),
        Align2::LEFT_CENTER,
        detail,
        theme::font_regular(11.5),
        theme::TEXT_MUTED,
    );

    let key_label = app.config.hotkey.label();
    let key_font = theme::font_mono_bold(10.5);
    let key_galley = painter.layout_no_wrap(
        key_label.to_owned(),
        key_font.clone(),
        theme::TEXT_SECONDARY,
    );
    let key_w = key_galley.size().x + 16.0;
    let key_rect = Rect::from_min_size(
        pos2(card.left() + 16.0, card.bottom() - 30.0),
        vec2(key_w, 20.0),
    );
    widgets::paint_keycap(
        &painter,
        key_rect,
        key_label,
        key_font,
        theme::SURFACE_RAISED,
        theme::BORDER,
        theme::TEXT_SECONDARY,
    );
    painter.text(
        pos2(key_rect.right() + 8.0, key_rect.center().y),
        Align2::LEFT_CENTER,
        if app.config.enabled {
            "opens the grid"
        } else {
            "currently paused"
        },
        theme::font_regular(11.0),
        theme::TEXT_MUTED,
    );

    // Footer ------------------------------------------------------------------
    let platform = platform_label();
    painter.text(
        pos2(rail.left() + 24.0, rail.bottom() - 24.0),
        Align2::LEFT_CENTER,
        format!("K2M v{}  \u{00B7}  {platform}", env!("CARGO_PKG_VERSION")),
        theme::font_regular(11.0),
        theme::TEXT_FAINT,
    );

    if active {
        ui.ctx().request_repaint_after(Duration::from_millis(80));
    }
}

pub(crate) fn platform_label() -> &'static str {
    if cfg!(target_os = "macos") {
        "macOS"
    } else if cfg!(target_os = "windows") {
        "Windows"
    } else if cfg!(target_os = "linux") {
        "Linux"
    } else {
        "Unknown OS"
    }
}

// ---------------------------------------------------------------------------
// Content shell (header + scrolling page body)
// ---------------------------------------------------------------------------

fn paint_content(ui: &mut Ui, app: &mut K2mApp, snap: &Snapshot, accent: Color32) {
    let screen = ui.max_rect();
    let left = RAIL_WIDTH + 44.0;
    let right = left + (screen.width() - left - 44.0).clamp(300.0, 820.0);
    let painter = ui.painter().clone();

    // Header ------------------------------------------------------------------
    painter.text(
        pos2(left, 32.0),
        Align2::LEFT_TOP,
        app.page.title(),
        theme::font_bold(26.0),
        theme::TEXT,
    );
    painter.text(
        pos2(left + 1.0, 70.0),
        Align2::LEFT_TOP,
        app.page.subtitle(),
        theme::font_regular(13.0),
        theme::TEXT_MUTED,
    );

    // Right side of the header: save chip + overlay badge.
    let mut chip_right = right;
    if snap.overlay_open {
        let text = if snap.overlay_preview {
            "Preview open"
        } else {
            "Grid open"
        };
        let font = theme::font_semibold(11.5);
        let galley = painter.layout_no_wrap(text.to_owned(), font, accent);
        let w = galley.size().x + 38.0;
        let rect = Rect::from_min_size(pos2(chip_right - w, 42.0), vec2(w, 28.0));
        painter.rect_filled(
            rect,
            CornerRadius::same(14),
            theme::with_alpha(accent, 0.12),
        );
        painter.rect_stroke(
            rect,
            CornerRadius::same(14),
            Stroke::new(1.0, theme::with_alpha(accent, 0.35)),
            StrokeKind::Inside,
        );
        painter.circle_filled(pos2(rect.left() + 15.0, rect.center().y), 3.2, accent);
        painter.galley(
            pos2(rect.left() + 25.0, rect.center().y - galley.size().y * 0.5),
            galley,
            accent,
        );
        chip_right = rect.left() - 10.0;
    }
    if let Some(saved_at) = app.saved_at {
        let age = saved_at.elapsed().as_secs_f32();
        let alpha = if age < 1.4 {
            1.0
        } else {
            (1.0 - (age - 1.4) / 0.6).clamp(0.0, 1.0)
        };
        if alpha > 0.0 {
            let text = "Saved";
            let font = theme::font_medium(11.5);
            let galley = painter.layout_no_wrap(
                text.to_owned(),
                font,
                theme::fade(theme::TEXT_MUTED, alpha),
            );
            let w = galley.size().x + 30.0;
            let rect = Rect::from_min_size(pos2(chip_right - w, 42.0), vec2(w, 28.0));
            let check_rect = Rect::from_center_size(
                pos2(rect.left() + 14.0, rect.center().y),
                Vec2::splat(10.0),
            );
            widgets::paint_icon(
                &painter,
                check_rect,
                Icon::Check,
                theme::fade(theme::SUCCESS, alpha),
                1.6,
            );
            painter.galley(
                pos2(rect.left() + 23.0, rect.center().y - galley.size().y * 0.5),
                galley,
                theme::fade(theme::TEXT_MUTED, alpha),
            );
            ui.ctx().request_repaint_after(Duration::from_millis(120));
        }
    }
    if app.save_error.is_some() {
        let galley = painter.layout_no_wrap(
            "Could not save settings".to_owned(),
            theme::font_medium(11.5),
            theme::DANGER,
        );
        let w = galley.size().x + 22.0;
        let rect = Rect::from_min_size(pos2(chip_right - w, 42.0), vec2(w, 28.0));
        painter.rect_filled(
            rect,
            CornerRadius::same(14),
            theme::with_alpha(theme::DANGER, 0.10),
        );
        painter.galley(
            pos2(rect.left() + 11.0, rect.center().y - galley.size().y * 0.5),
            galley,
            theme::DANGER,
        );
    }

    // Scrolling body ------------------------------------------------------------
    let body = Rect::from_min_max(
        pos2(left, BODY_TOP),
        pos2(right, (screen.bottom() - 18.0).max(BODY_TOP + 120.0)),
    );

    // Wheel / trackpad scrolling while the pointer is over the page body.
    let wheel = if ui.rect_contains_pointer(body) {
        ui.input(|i| i.smooth_scroll_delta.y)
    } else {
        0.0
    };
    if wheel != 0.0 {
        app.scroll = (app.scroll - wheel).max(0.0);
    }
    app.scroll = app.scroll.clamp(0.0, app.max_scroll.max(0.0));

    let mut content_bottom = body.top();
    let inner_rect = Rect::from_min_max(
        pos2(left, body.top() - app.scroll),
        pos2(right, body.bottom() + 4000.0),
    );

    ui.scope_builder(
        UiBuilder::new()
            .max_rect(inner_rect)
            .layout(Layout::top_down(Align::Min)),
        |ui| {
            ui.set_clip_rect(body);
            ui.set_width(right - left);
            ui.spacing_mut().item_spacing = vec2(8.0, 12.0);
            match app.page {
                Page::General => page_general(ui, app, snap),
                Page::Appearance => page_appearance(ui, app, snap),
                Page::Actions => page_actions(ui, app),
                Page::Permissions => page_permissions(ui, app, snap),
                Page::About => page_about(ui, app),
            }
            content_bottom = ui.min_rect().bottom();
        },
    );

    // content_bottom is in shifted coordinates; add the scroll offset back to
    // get the natural height of the page.
    let natural_height = content_bottom + app.scroll - body.top();
    app.max_scroll = (natural_height - body.height() + 10.0).max(0.0);
    app.scroll = app.scroll.min(app.max_scroll);

    // Scroll indicator ----------------------------------------------------------
    if app.max_scroll > 0.5 {
        let track_x = body.right() + 12.0;
        let track = Rect::from_min_max(
            pos2(track_x, body.top()),
            pos2(track_x + 4.0, body.bottom()),
        );
        painter.rect_filled(track, CornerRadius::same(2), theme::white(0.05));
        let visible = body.height() / (body.height() + app.max_scroll);
        let thumb_h = (body.height() * visible).max(36.0);
        let thumb_y = body.top() + (app.scroll / app.max_scroll) * (body.height() - thumb_h);
        let thumb = Rect::from_min_size(pos2(track_x, thumb_y), vec2(4.0, thumb_h));
        painter.rect_filled(thumb, CornerRadius::same(2), theme::white(0.20));
    }
    // Fade hints at the clipped edges when the page scrolls.
    if app.max_scroll > 0.5 {
        if app.scroll > 1.0 {
            let fade = Rect::from_min_max(body.min, pos2(body.right(), body.top() + 10.0));
            let mut mesh = egui::Mesh::default();
            // Simple top shadow strip.
            let _ = &mut mesh;
            painter.rect_filled(fade, CornerRadius::ZERO, theme::with_alpha(theme::BG, 0.55));
        }
        if app.scroll < app.max_scroll - 1.0 {
            let fade = Rect::from_min_max(pos2(body.left(), body.bottom() - 10.0), body.max);
            painter.rect_filled(fade, CornerRadius::ZERO, theme::with_alpha(theme::BG, 0.55));
        }
    }
}

// ---------------------------------------------------------------------------
// Small layout helpers
// ---------------------------------------------------------------------------

fn para(ui: &mut Ui, text: &str, font: egui::FontId, color: Color32) {
    ui.add(
        egui::Label::new(RichText::new(text).font(font).color(color))
            .wrap()
            .selectable(false),
    );
}

fn card(ui: &mut Ui, draw: impl FnOnce(&mut Ui)) {
    Frame::new()
        .fill(theme::SURFACE)
        .stroke(Stroke::new(1.0, theme::BORDER_SOFT))
        .corner_radius(16)
        .inner_margin(Margin::same(20))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing = vec2(8.0, 6.0);
            draw(ui);
        });
}

fn group_label(ui: &mut Ui, text: &str) {
    ui.add_space(2.0);
    ui.add(
        egui::Label::new(
            RichText::new(text)
                .font(theme::font_semibold(10.0))
                .color(theme::TEXT_FAINT),
        )
        .selectable(false),
    );
}

fn card_title(ui: &mut Ui, text: &str) {
    para(ui, text, theme::font_semibold(15.0), theme::TEXT);
    ui.add_space(2.0);
}

fn hairline(ui: &mut Ui) {
    ui.add_space(4.0);
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
    ui.painter()
        .rect_filled(rect, CornerRadius::ZERO, theme::white(0.06));
    ui.add_space(4.0);
}

/// A title + description block on the left, with a control on the right.
/// Returns whatever the control closure returns.
fn setting_row<R>(ui: &mut Ui, title: &str, desc: &str, control: impl FnOnce(&mut Ui) -> R) -> R {
    let mut result: Option<R> = None;
    ui.horizontal(|ui| {
        let control_w = 60.0;
        let text_w = (ui.available_width() - control_w - 12.0).max(120.0);
        ui.allocate_ui_with_layout(vec2(text_w, 0.0), Layout::top_down(Align::Min), |ui| {
            ui.set_width(text_w);
            ui.spacing_mut().item_spacing = vec2(0.0, 3.0);
            para(ui, title, theme::font_medium(13.5), theme::TEXT);
            para(ui, desc, theme::font_regular(12.5), theme::TEXT_MUTED);
        });
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            result = Some(control(ui));
        });
    });
    result.expect("control closure must run")
}

fn setting_toggle(ui: &mut Ui, title: &str, desc: &str, value: &mut bool, accent: Color32) -> bool {
    setting_row(ui, title, desc, |ui| {
        widgets::toggle(ui, value, accent).clicked()
    })
}

/// A keycap for static display (legends, action list).
fn keycap(
    ui: &mut Ui,
    label: &str,
    height: f32,
    min_w: f32,
    accent: Color32,
    primary: bool,
) -> Response {
    let font = theme::font_mono_bold((height * 0.47).clamp(9.5, 12.5));
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font.clone(), theme::TEXT);
    let width = (galley.size().x + 18.0).max(min_w);
    let (rect, response) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    let (fill, border, text) = if primary {
        (
            theme::with_alpha(accent, 0.18),
            theme::with_alpha(accent, 0.55),
            theme::TEXT,
        )
    } else {
        (theme::SURFACE_RAISED, theme::BORDER, theme::TEXT)
    };
    widgets::paint_keycap(ui.painter(), rect, label, font, fill, border, text);
    response
}

/// A small rounded tile holding a vector icon.
fn icon_tile(ui: &mut Ui, icon: Icon, tint: Color32) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(38.0, 38.0), Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(11), theme::with_alpha(tint, 0.13));
    painter.rect_stroke(
        rect,
        CornerRadius::same(11),
        Stroke::new(1.0, theme::with_alpha(tint, 0.30)),
        StrokeKind::Inside,
    );
    widgets::paint_icon(painter, rect.shrink(10.0), icon, tint, 1.7);
    response
}

fn badge(ui: &mut Ui, text: &str, color: Color32) {
    let font = theme::font_semibold(11.0);
    let galley = ui.painter().layout_no_wrap(text.to_owned(), font, color);
    let w = galley.size().x + 22.0;
    let (rect, _) = ui.allocate_exact_size(vec2(w, 24.0), Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(12), theme::with_alpha(color, 0.12));
    painter.rect_stroke(
        rect,
        CornerRadius::same(12),
        Stroke::new(1.0, theme::with_alpha(color, 0.32)),
        StrokeKind::Inside,
    );
    painter.galley(
        pos2(
            rect.center().x - galley.size().x * 0.5,
            rect.center().y - galley.size().y * 0.5,
        ),
        galley,
        color,
    );
}

/// Wrapping accent-tinted callout used for hints and errors.
fn callout(ui: &mut Ui, text: &str, color: Color32, icon: Icon) {
    Frame::new()
        .fill(theme::with_alpha(color, 0.08))
        .stroke(Stroke::new(1.0, theme::with_alpha(color, 0.22)))
        .corner_radius(10)
        .inner_margin(Margin::symmetric(12, 9))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                let (rect, _) = ui.allocate_exact_size(vec2(16.0, 18.0), Sense::hover());
                let center = rect.center();
                widgets::paint_icon(
                    ui.painter(),
                    Rect::from_center_size(center, Vec2::splat(15.0)),
                    icon,
                    color,
                    1.6,
                );
                let text_w = (ui.available_width() - 6.0).max(120.0);
                ui.allocate_ui_with_layout(vec2(text_w, 0.0), Layout::top_down(Align::Min), |ui| {
                    ui.set_width(text_w);
                    para(ui, text, theme::font_regular(12.5), color);
                });
            });
        });
}

// ---------------------------------------------------------------------------
// General
// ---------------------------------------------------------------------------

fn page_general(ui: &mut Ui, app: &mut K2mApp, snap: &Snapshot) {
    let accent = accent_color(app.config.accent);

    group_label(ui, "ACTIVATION");
    card(ui, |ui| {
        para(ui, "Hotkey", theme::font_medium(13.5), theme::TEXT);
        para(
            ui,
            "Tap this modifier on its own, anywhere, to open or close the grid.",
            theme::font_regular(12.5),
            theme::TEXT_MUTED,
        );
        ui.add_space(6.0);
        let mut selected = Hotkey::ALL
            .iter()
            .position(|h| *h == app.config.hotkey)
            .unwrap_or(0);
        let labels: Vec<&str> = Hotkey::ALL.iter().map(|h| h.label()).collect();
        if widgets::segmented(ui, "hotkey", &labels, &mut selected, accent) {
            app.config.hotkey = Hotkey::ALL[selected];
            app.config_changed(ui.ctx(), true);
        }
        ui.add_space(2.0);
        para(
            ui,
            app.config.hotkey.description(),
            theme::font_regular(12.0),
            theme::TEXT_MUTED,
        );
        hairline(ui);
        if setting_toggle(
            ui,
            "Enable K2M",
            "When off, the hotkey is ignored and the grid stays closed.",
            &mut app.config.enabled,
            accent,
        ) {
            if !app.config.enabled {
                app.dismiss_overlay();
            }
            app.config_changed(ui.ctx(), true);
        }
    });

    group_label(ui, "QUICK START");
    card(ui, |ui| {
        card_title(ui, "Three steps to any pixel");
        let steps: [(&str, &str); 3] = [
            (
                "Summon the grid",
                "Press the hotkey once. The grid opens on the display where your pointer is, and the first letter goes to the column.",
            ),
            (
                "Pick column, then row",
                "Columns run A\u{2013}Z left to right, rows run A\u{2013}Z top to bottom. For M A, press M first, then A.",
            ),
            (
                "Choose an action",
                "G clicks left, H clicks right, Space only moves. Backspace steps back a letter; Esc closes the grid.",
            ),
        ];
        for (index, (title, desc)) in steps.iter().enumerate() {
            ui.horizontal(|ui| {
                let (rect, _) = ui.allocate_exact_size(vec2(24.0, 24.0), Sense::hover());
                let painter = ui.painter();
                painter.circle_filled(rect.center(), 12.0, theme::with_alpha(accent, 0.15));
                painter.circle_stroke(
                    rect.center(),
                    12.0,
                    Stroke::new(1.0, theme::with_alpha(accent, 0.45)),
                );
                painter.text(
                    rect.center(),
                    Align2::CENTER_CENTER,
                    format!("{}", index + 1),
                    theme::font_mono_bold(11.0),
                    accent,
                );
                let text_w = (ui.available_width() - 4.0).max(120.0);
                ui.allocate_ui_with_layout(vec2(text_w, 0.0), Layout::top_down(Align::Min), |ui| {
                    ui.set_width(text_w);
                    ui.spacing_mut().item_spacing = vec2(0.0, 2.0);
                    para(ui, title, theme::font_medium(13.5), theme::TEXT);
                    para(ui, desc, theme::font_regular(12.5), theme::TEXT_MUTED);
                });
            });
            if index < steps.len() - 1 {
                ui.add_space(2.0);
            }
        }
        ui.add_space(4.0);
        hairline(ui);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
            para(ui, "Corners:", theme::font_regular(12.0), theme::TEXT_MUTED);
            keycap(ui, "A", 24.0, 24.0, accent, true);
            keycap(ui, "A", 24.0, 24.0, accent, true);
            para(ui, "top-left", theme::font_regular(12.0), theme::TEXT_MUTED);
            para(ui, "\u{00B7}", theme::font_regular(12.0), theme::TEXT_FAINT);
            keycap(ui, "Z", 24.0, 24.0, accent, true);
            keycap(ui, "Z", 24.0, 24.0, accent, true);
            para(
                ui,
                "bottom-right",
                theme::font_regular(12.0),
                theme::TEXT_MUTED,
            );
        });
    });

    group_label(ui, "TRY IT NOW");
    card(ui, |ui| {
        let mut clicked = false;
        let open = snap.overlay_open;
        ui.horizontal(|ui| {
            let control_w = 150.0;
            let text_w = (ui.available_width() - control_w - 12.0).max(140.0);
            ui.allocate_ui_with_layout(
                vec2(text_w, 0.0),
                Layout::top_down(Align::Min),
                |ui| {
                    ui.set_width(text_w);
                    ui.spacing_mut().item_spacing = vec2(0.0, 3.0);
                    let title = if open {
                        "Close the overlay"
                    } else {
                        "Preview the overlay"
                    };
                    let desc = if open {
                        "The grid is open. Press Esc or the hotkey to close it, or use the button."
                    } else {
                        "Open the grid on the display under your pointer. It stays click-through; press Esc to close."
                    };
                    para(ui, title, theme::font_medium(13.5), theme::TEXT);
                    para(ui, desc, theme::font_regular(12.5), theme::TEXT_MUTED);
                },
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let label = if open { "Close grid" } else { "Open grid now" };
                let kind = if open {
                    ButtonKind::Secondary
                } else {
                    ButtonKind::Primary
                };
                clicked = widgets::button(ui, label, kind, accent, true).clicked();
            });
        });
        if clicked {
            app.toggle_preview_overlay(ui.ctx());
        }

        if snap.overlay_open {
            ui.add_space(2.0);
            hairline(ui);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = vec2(8.0, 6.0);
                let (rect, _) = ui.allocate_exact_size(vec2(8.0, 20.0), Sense::hover());
                ui.painter().circle_filled(rect.center(), 3.2, accent);
                let display = snap.overlay_display.as_deref().unwrap_or("current display");
                let coordinate = snap.sequence.coordinate_label();
                para(
                    ui,
                    &format!("Overlay open on {display}  \u{00B7}  coordinate {coordinate}"),
                    theme::font_medium(12.5),
                    theme::TEXT_SECONDARY,
                );
            });
        }

        if let Some(last) = &snap.last_action {
            ui.add_space(2.0);
            hairline(ui);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = vec2(8.0, 6.0);
                let (rect, _) = ui.allocate_exact_size(vec2(16.0, 20.0), Sense::hover());
                widgets::paint_icon(
                    ui.painter(),
                    Rect::from_center_size(rect.center(), Vec2::splat(14.0)),
                    Icon::Check,
                    theme::SUCCESS,
                    1.7,
                );
                let text = format!(
                    "Last action: {} at {} on {} (pointer at {:.0}, {:.0})",
                    last.action.label(),
                    last.coordinate,
                    last.display_name,
                    last.target.0,
                    last.target.1
                );
                para(ui, &text, theme::font_regular(12.5), theme::TEXT_MUTED);
            });
        }

        if snap.backend_supported && !snap.accessibility {
            ui.add_space(4.0);
            callout(
                ui,
                "Accessibility access is needed before the hotkey and clicks will work. Open the Permissions page to grant it.",
                theme::WARNING,
                Icon::Warning,
            );
        } else if snap.backend_supported && snap.accessibility && !snap.tap_installed {
            ui.add_space(4.0);
            callout(
                ui,
                "Accessibility is granted and the keyboard listener is starting up.",
                accent,
                Icon::Info,
            );
        }
    });
}

// ---------------------------------------------------------------------------
// Appearance
// ---------------------------------------------------------------------------

fn page_appearance(ui: &mut Ui, app: &mut K2mApp, snap: &Snapshot) {
    let accent = accent_color(app.config.accent);

    group_label(ui, "ACCENT");
    card(ui, |ui| {
        ui.horizontal(|ui| {
            para(ui, "Accent colour", theme::font_medium(13.5), theme::TEXT);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                para(
                    ui,
                    app.config.accent.label(),
                    theme::font_semibold(12.5),
                    accent,
                );
            });
        });
        para(
            ui,
            "Drives the selected cell, the glowing highlight and primary buttons.",
            theme::font_regular(12.5),
            theme::TEXT_MUTED,
        );
        ui.add_space(6.0);
        let mut selected = app.config.accent;
        if widgets::swatches(ui, &mut selected, accent) {
            app.config.accent = selected;
            app.config_changed(ui.ctx(), true);
        }
        ui.add_space(2.0);
        let swatch_row = Accent::ALL
            .iter()
            .map(|a| a.label())
            .collect::<Vec<_>>()
            .join("  \u{00B7}  ");
        para(
            ui,
            &swatch_row,
            theme::font_regular(11.0),
            theme::TEXT_FAINT,
        );
    });

    group_label(ui, "OVERLAY");
    card(ui, |ui| {
        // Scrim opacity slider ------------------------------------------------
        ui.horizontal(|ui| {
            para(ui, "Scrim opacity", theme::font_medium(13.5), theme::TEXT);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                para(
                    ui,
                    &format!("{:.0}%", app.config.scrim_opacity * 100.0),
                    theme::font_mono_bold(12.5),
                    accent,
                );
            });
        });
        para(
            ui,
            "How strongly the desktop is dimmed behind the grid.",
            theme::font_regular(12.5),
            theme::TEXT_MUTED,
        );
        ui.add_space(4.0);
        let mut opacity = app.config.scrim_opacity;
        if widgets::slider(ui, &mut opacity, 0.55..=0.96, accent) {
            app.config.scrim_opacity = opacity;
            app.config_changed(ui.ctx(), false);
        }
        hairline(ui);
        if setting_toggle(
            ui,
            "Show sidebar legend",
            "Coordinate tiles, live hints and the action keys beside the grid. Hidden automatically on displays narrower than 960 points.",
            &mut app.config.show_sidebar,
            accent,
        ) {
            app.config_changed(ui.ctx(), true);
        }
        hairline(ui);
        if setting_toggle(
            ui,
            "Fade-in animation",
            "Gently fade the scrim and grid in when the overlay opens.",
            &mut app.config.animate,
            accent,
        ) {
            app.config_changed(ui.ctx(), true);
        }
        hairline(ui);
        if setting_toggle(
            ui,
            "Accent bloom",
            "Soft glow around the selected cell, plus a faint crosshair across the grid.",
            &mut app.config.bloom,
            accent,
        ) {
            app.config_changed(ui.ctx(), true);
        }
    });

    group_label(ui, "PREVIEW");
    card(ui, |ui| {
        ui.horizontal(|ui| {
            para(ui, "Live preview", theme::font_medium(13.5), theme::TEXT);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                para(
                    ui,
                    &app.config.hotkey.label(),
                    theme::font_mono_bold(11.0),
                    theme::TEXT_MUTED,
                );
            });
        });
        ui.add_space(4.0);
        paint_preview(ui, &app.config);
        let _ = snap;
    });
}

/// A miniature, purely decorative overlay rendered with the current settings.
fn paint_preview(ui: &mut Ui, config: &Config) {
    let accent = accent_color(config.accent);
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 190.0), Sense::hover());
    let painter = ui.painter().clone();
    let radius = CornerRadius::same(14);

    painter.rect_filled(
        rect,
        radius,
        theme::with_alpha(theme::SCRIM, config.scrim_opacity),
    );
    painter.rect_stroke(
        rect,
        radius,
        Stroke::new(1.0, theme::white(0.07)),
        StrokeKind::Inside,
    );

    let show_sidebar = config.show_sidebar && rect.width() >= 520.0;
    let pad = 16.0;
    let sidebar_w = if show_sidebar { 150.0 } else { 0.0 };
    let gap = if show_sidebar { 18.0 } else { 0.0 };
    let area_w = rect.width() - pad * 2.0 - sidebar_w - gap;
    let side = (rect.height() - pad * 2.0).min(area_w).min(160.0).max(80.0);
    let grid_x = rect.left() + pad + (area_w - side) * 0.5;
    let grid_y = rect.top() + (rect.height() - side) * 0.5;
    let cols = 10;
    let rows = 8;
    let cell = side / cols as f32;

    widgets::radial_glow(
        &painter,
        pos2(grid_x + side * 0.5, grid_y + side * 0.5),
        side * 0.72,
        theme::with_alpha(accent, 0.07),
        theme::with_alpha(accent, 0.0),
        48,
    );

    let selected = (7u8, 2u8);
    if config.bloom {
        let center = pos2(
            grid_x + (selected.0 as f32 + 0.5) * cell,
            grid_y + (selected.1 as f32 + 0.5) * cell,
        );
        widgets::radial_glow(
            &painter,
            center,
            cell * 3.2,
            theme::with_alpha(accent, 0.34),
            theme::with_alpha(accent, 0.0),
            40,
        );
    }

    let gap_px = (cell * 0.09).max(1.2);
    let cell_radius = CornerRadius::same((cell * 0.20).clamp(2.0, 5.0) as u8);
    for r in 0..rows {
        for c in 0..cols {
            let cell_rect = Rect::from_min_size(
                pos2(grid_x + c as f32 * cell, grid_y + r as f32 * cell),
                vec2(cell, cell),
            )
            .shrink(gap_px);
            let in_col = c as u8 == selected.0;
            let in_row = r as u8 == selected.1;
            let is_selected = in_col && in_row;
            let (fill, stroke) = if is_selected {
                (accent, theme::with_alpha(Color32::WHITE, 0.45))
            } else if in_col || in_row {
                (
                    theme::with_alpha(accent, 0.16),
                    theme::with_alpha(accent, 0.32),
                )
            } else {
                (theme::white(0.035), theme::white(0.06))
            };
            painter.rect_filled(cell_rect, cell_radius, fill);
            painter.rect_stroke(
                cell_rect,
                cell_radius,
                Stroke::new(1.0, stroke),
                StrokeKind::Inside,
            );
        }
    }

    // Column / row ticks under the grid mimic the overlay labels.
    let label_font = theme::font_mono((cell * 0.52).clamp(7.0, 10.0));
    for c in 0..cols {
        let color = if c as u8 == selected.0 {
            accent
        } else {
            theme::TEXT_FAINT
        };
        painter.text(
            pos2(grid_x + (c as f32 + 0.5) * cell, grid_y + side + 7.0),
            Align2::CENTER_CENTER,
            (b'A' + c as u8) as char,
            label_font.clone(),
            color,
        );
    }
    for r in 0..rows {
        let color = if r as u8 == selected.1 {
            accent
        } else {
            theme::TEXT_FAINT
        };
        painter.text(
            pos2(grid_x - 8.0, grid_y + (r as f32 + 0.5) * cell),
            Align2::CENTER_CENTER,
            (b'A' + r as u8) as char,
            label_font.clone(),
            color,
        );
    }

    // Mini sidebar --------------------------------------------------------------
    if show_sidebar {
        let sb = Rect::from_min_size(
            pos2(rect.right() - pad - sidebar_w, rect.top() + pad - 2.0),
            vec2(sidebar_w, rect.height() - pad * 2.0 + 4.0),
        );
        painter.rect_filled(
            sb,
            CornerRadius::same(12),
            theme::with_alpha(theme::SURFACE, 0.95),
        );
        painter.rect_stroke(
            sb,
            CornerRadius::same(12),
            Stroke::new(1.0, theme::white(0.08)),
            StrokeKind::Inside,
        );
        widgets::paint_logo(
            &painter,
            Rect::from_min_size(pos2(sb.left() + 12.0, sb.top() + 11.0), vec2(16.0, 16.0)),
            accent,
            1.0,
        );
        painter.text(
            pos2(sb.left() + 34.0, sb.top() + 19.0),
            Align2::LEFT_CENTER,
            "K2M",
            theme::font_bold(10.5),
            theme::TEXT,
        );
        let tile_w = (sidebar_w - 24.0 - 8.0) * 0.5;
        let tile_y = sb.top() + 38.0;
        for (i, letter) in [Some('H'), Some('C')].iter().enumerate() {
            let tile = Rect::from_min_size(
                pos2(sb.left() + 12.0 + i as f32 * (tile_w + 8.0), tile_y),
                vec2(tile_w, 40.0),
            );
            painter.rect_filled(tile, CornerRadius::same(8), theme::with_alpha(accent, 0.12));
            painter.rect_stroke(
                tile,
                CornerRadius::same(8),
                Stroke::new(1.0, theme::with_alpha(accent, 0.42)),
                StrokeKind::Inside,
            );
            painter.text(
                tile.center(),
                Align2::CENTER_CENTER,
                letter.unwrap_or('·').to_string(),
                theme::font_mono_bold(18.0),
                accent,
            );
        }
        // Action rows: the first two highlighted, the rest subdued.
        let row_y = tile_y + 50.0;
        let row_h = ((sb.bottom() - 12.0 - row_y) / 5.0).clamp(14.0, 24.0);
        for i in 0..5 {
            let y = row_y + i as f32 * row_h;
            let w = if i < 2 { 36.0 } else { row_h - 4.0 };
            let key = Rect::from_min_size(pos2(sb.left() + 12.0, y + 2.0), vec2(w, row_h - 5.0));
            let (fill, border) = if i == 0 {
                (accent, theme::white(0.35))
            } else if i == 1 {
                (
                    theme::with_alpha(accent, 0.20),
                    theme::with_alpha(accent, 0.60),
                )
            } else {
                (theme::white(0.06), theme::white(0.11))
            };
            painter.rect_filled(key, CornerRadius::same(4), fill);
            painter.rect_stroke(
                key,
                CornerRadius::same(4),
                Stroke::new(1.0, border),
                StrokeKind::Inside,
            );
            if i < 2 {
                painter.text(
                    key.center(),
                    Align2::CENTER_CENTER,
                    if i == 0 { "G" } else { "H" },
                    theme::font_mono_bold((row_h * 0.50).clamp(8.0, 11.0)),
                    if i == 0 {
                        theme::ON_ACCENT
                    } else {
                        theme::TEXT
                    },
                );
            }
            let bar = Rect::from_min_size(
                pos2(key.right() + 8.0, y + row_h * 0.5 - 2.5),
                vec2(if i < 2 { 46.0 } else { 36.0 + (i as f32 * 5.0) }, 5.0),
            );
            painter.rect_filled(
                bar,
                CornerRadius::same(3),
                if i < 2 {
                    theme::white(0.26)
                } else {
                    theme::white(0.12)
                },
            );
        }
    }
}

// ---------------------------------------------------------------------------
// Actions
// ---------------------------------------------------------------------------

fn page_actions(ui: &mut Ui, app: &mut K2mApp) {
    let accent = accent_color(app.config.accent);

    group_label(
        ui,
        "CLICK ACTIONS \u{2014} PRESS AFTER BOTH COORDINATE LETTERS",
    );
    card(ui, |ui| {
        for (index, action) in Action::CLICKS.iter().enumerate() {
            if index > 0 {
                hairline(ui);
            }
            let primary = matches!(action, Action::LeftClick | Action::RightClick);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = vec2(12.0, 8.0);
                let key_w = if action.key().len() > 1 { 54.0 } else { 34.0 };
                keycap(ui, action.key(), 30.0, key_w, accent, primary);
                let text_w = (ui.available_width() - 4.0).max(120.0);
                ui.allocate_ui_with_layout(vec2(text_w, 0.0), Layout::top_down(Align::Min), |ui| {
                    ui.set_width(text_w);
                    ui.spacing_mut().item_spacing = vec2(0.0, 1.0);
                    para(ui, action.label(), theme::font_medium(13.5), theme::TEXT);
                    para(
                        ui,
                        action.description(),
                        theme::font_regular(12.5),
                        theme::TEXT_MUTED,
                    );
                });
            });
        }
        hairline(ui);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing = vec2(12.0, 8.0);
            keycap(ui, "Space", 30.0, 58.0, accent, true);
            keycap(ui, "\u{21B5}", 30.0, 34.0, accent, false);
            let text_w = (ui.available_width() - 4.0).max(120.0);
            ui.allocate_ui_with_layout(vec2(text_w, 0.0), Layout::top_down(Align::Min), |ui| {
                ui.set_width(text_w);
                ui.spacing_mut().item_spacing = vec2(0.0, 1.0);
                para(ui, "Move only", theme::font_medium(13.5), theme::TEXT);
                para(
                    ui,
                    "Glide the pointer to the chosen cell without clicking. Return works too.",
                    theme::font_regular(12.5),
                    theme::TEXT_MUTED,
                );
            });
        });
    });

    group_label(ui, "WHILE THE GRID IS OPEN");
    card(ui, |ui| {
        let rows: [(&str, &str, &str); 4] = [
            (
                "Backspace",
                "Step back",
                "Removes the row letter first, then the column letter.",
            ),
            (
                "Esc",
                "Close",
                "Dismisses the grid without moving the pointer or clicking.",
            ),
            (
                "A \u{2013} Z",
                "Coordinates & actions",
                "The first two letters are the column and row; the third selects an action. So G and H work as coordinates first.",
            ),
            (
                "Hold",
                "No key repeat",
                "Holding a key down only registers once, so a stray repeat can never skip a cell.",
            ),
        ];
        for (index, (key, title, desc)) in rows.iter().enumerate() {
            if index > 0 {
                hairline(ui);
            }
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
                let number_font = theme::font_mono_bold(12.5);
                for part in key.split(' ') {
                    let galley = ui.painter().layout_no_wrap(
                        part.to_owned(),
                        number_font.clone(),
                        theme::TEXT,
                    );
                    let w = (galley.size().x + 18.0).max(34.0);
                    keycap(ui, part, 28.0, w, accent, false);
                }
                let text_w = (ui.available_width() - 4.0).max(120.0);
                ui.allocate_ui_with_layout(vec2(text_w, 0.0), Layout::top_down(Align::Min), |ui| {
                    ui.set_width(text_w);
                    ui.spacing_mut().item_spacing = vec2(0.0, 1.0);
                    para(ui, title, theme::font_medium(13.5), theme::TEXT);
                    para(ui, desc, theme::font_regular(12.5), theme::TEXT_MUTED);
                });
            });
        }
    });
}

// ---------------------------------------------------------------------------
// Permissions
// ---------------------------------------------------------------------------

fn page_permissions(ui: &mut Ui, app: &mut K2mApp, snap: &Snapshot) {
    let accent = accent_color(app.config.accent);
    let trusted = snap.accessibility;

    group_label(ui, "ACCESSIBILITY");
    card(ui, |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing = vec2(12.0, 8.0);
            icon_tile(
                ui,
                Icon::Shield,
                if trusted {
                    theme::SUCCESS
                } else {
                    theme::WARNING
                },
            );
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing = vec2(0.0, 4.0);
                para(
                    ui,
                    "Accessibility access",
                    theme::font_semibold(15.0),
                    theme::TEXT,
                );
                ui.horizontal(|ui| {
                    let status_color = if trusted {
                        theme::SUCCESS
                    } else {
                        theme::WARNING
                    };
                    badge(
                        ui,
                        if trusted { "Granted" } else { "Not granted" },
                        status_color,
                    );
                    para(
                        ui,
                        if trusted {
                            "K2M can watch the hotkey and move the pointer."
                        } else {
                            "K2M cannot see keys or click until this is on."
                        },
                        theme::font_regular(12.0),
                        theme::TEXT_MUTED,
                    );
                });
            });
        });
        ui.add_space(4.0);
        para(
            ui,
            "macOS requires every app that listens to global keys or synthesizes mouse events to be approved in Privacy & Security \u{2192} Accessibility. K2M uses it only to detect your hotkey, read the letters you type while the grid is open and perform the action you chose. Nothing is logged or sent anywhere.",
            theme::font_regular(12.5),
            theme::TEXT_MUTED,
        );
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing = vec2(10.0, 8.0);
            if !trusted {
                if widgets::button(
                    ui,
                    "Request access",
                    ButtonKind::Primary,
                    accent,
                    snap.backend_supported,
                )
                .clicked()
                {
                    platform::request_accessibility_prompt();
                }
                if widgets::button(
                    ui,
                    "Open System Settings",
                    ButtonKind::Secondary,
                    accent,
                    snap.backend_supported,
                )
                .clicked()
                {
                    platform::open_accessibility_settings();
                }
            } else if widgets::button(
                ui,
                "Open System Settings",
                ButtonKind::Secondary,
                accent,
                snap.backend_supported,
            )
            .clicked()
            {
                platform::open_accessibility_settings();
            }
            if widgets::button(
                ui,
                "Recheck",
                ButtonKind::Ghost,
                accent,
                snap.backend_supported,
            )
            .clicked()
            {
                app.recheck(ui.ctx());
            }
        });
        ui.add_space(4.0);
        callout(
            ui,
            "Running from a terminal with cargo run? macOS attributes the permission to your terminal app. Add Terminal, iTerm or your editor to the Accessibility list, then relaunch. A bundled K2M.app only needs to be added once.",
            accent,
            Icon::Info,
        );
    });

    group_label(ui, "INPUT BACKEND");
    card(ui, |ui| {
        let installed = snap.tap_installed;
        status_line(
            ui,
            "Keyboard event tap",
            if installed {
                "Installed"
            } else {
                "Not installed"
            },
            if installed {
                theme::SUCCESS
            } else if trusted {
                accent
            } else {
                theme::TEXT_MUTED
            },
        );
        hairline(ui);
        status_line(
            ui,
            "Backend",
            platform::backend_name(),
            theme::TEXT_SECONDARY,
        );
        hairline(ui);
        status_line(
            ui,
            "Hotkey",
            app.config.hotkey.label(),
            if app.config.enabled {
                accent
            } else {
                theme::TEXT_MUTED
            },
        );
        if let Some(err) = &snap.tap_error {
            ui.add_space(4.0);
            callout(ui, err, theme::DANGER, Icon::Warning);
        }
        if !snap.backend_supported {
            ui.add_space(4.0);
            callout(
                ui,
                "The settings window runs on this platform, but the keyboard and mouse backend is macOS-only for now. Windows, Linux/X11 and Linux/Wayland backends are on the roadmap.",
                theme::WARNING,
                Icon::Warning,
            );
        }
    });

    group_label(ui, "DISPLAYS");
    card(ui, |ui| {
        if snap.displays.is_empty() {
            para(
                ui,
                "No displays reported yet. K2M refreshes the list every couple of seconds.",
                theme::font_regular(12.5),
                theme::TEXT_MUTED,
            );
        } else {
            for (index, display) in snap.displays.iter().enumerate() {
                if index > 0 {
                    hairline(ui);
                }
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing = vec2(12.0, 6.0);
                    let (rect, _) = ui.allocate_exact_size(vec2(22.0, 22.0), Sense::hover());
                    widgets::paint_icon(
                        ui.painter(),
                        Rect::from_center_size(rect.center(), Vec2::splat(19.0)),
                        Icon::Display,
                        theme::TEXT_SECONDARY,
                        1.6,
                    );
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing = vec2(0.0, 2.0);
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing = vec2(6.0, 2.0);
                            para(ui, &display.name, theme::font_medium(13.5), theme::TEXT);
                            if display.is_main {
                                badge(ui, "Main", accent);
                            } else if display.is_builtin {
                                badge(ui, "Built-in", theme::TEXT_MUTED);
                            }
                            if snap.overlay_display.as_deref() == Some(display.name.as_str()) {
                                badge(ui, "Grid target", theme::SUCCESS);
                            }
                        });
                        let scale = if (display.scale - display.scale.round()).abs() < 0.01 {
                            format!("@{}x", display.scale.round() as i64)
                        } else {
                            format!("@{:.1}x", display.scale)
                        };
                        let origin = format!("origin {:.0}, {:.0}", display.rect.x, display.rect.y);
                        para(
                            ui,
                            &format!(
                                "{} points  \u{00B7}  {}  \u{00B7}  {origin}",
                                display.resolution_label(),
                                scale
                            ),
                            theme::font_regular(12.0),
                            theme::TEXT_MUTED,
                        );
                    });
                });
            }
            ui.add_space(4.0);
            para(
                ui,
                &format!(
                    "The grid opens on the display that contains the pointer when you press {}. Move the pointer to another display to target it.",
                    app.config.hotkey.label()
                ),
                theme::font_regular(12.5),
                theme::TEXT_MUTED,
            );
        }
    });
}

fn status_line(ui: &mut Ui, label: &str, value: &str, value_color: Color32) {
    ui.horizontal(|ui| {
        para(ui, label, theme::font_medium(13.0), theme::TEXT);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let (rect, _) = ui.allocate_exact_size(vec2(8.0, 18.0), Sense::hover());
            ui.painter().circle_filled(rect.center(), 3.2, value_color);
            para(ui, value, theme::font_medium(12.5), theme::TEXT_SECONDARY);
        });
    });
}

// ---------------------------------------------------------------------------
// About
// ---------------------------------------------------------------------------

fn page_about(ui: &mut Ui, app: &mut K2mApp) {
    let accent = accent_color(app.config.accent);

    card(ui, |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing = vec2(16.0, 8.0);
            let (rect, _) = ui.allocate_exact_size(vec2(58.0, 58.0), Sense::hover());
            widgets::paint_logo(ui.painter(), rect, accent, 1.0);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing = vec2(10.0, 4.0);
                    para(ui, "K2M", theme::font_bold(26.0), theme::TEXT);
                    badge(ui, &format!("v{}", env!("CARGO_PKG_VERSION")), accent);
                });
                para(ui, "keyboard two mouse", theme::font_medium(13.0), accent);
            });
        });
        ui.add_space(8.0);
        para(
            ui,
            "K2M is a pointer for people who would rather keep their hands on the keys. One tap opens a 26 \u{00D7} 26 grid on the display you are already looking at. Two letters pick the cell; a third key decides what happens there. It is small on purpose: quick to open, quick to read, and gone the moment you are done.",
            theme::font_regular(13.0),
            theme::TEXT_SECONDARY,
        );
        ui.add_space(8.0);
        hairline(ui);
        ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
        let legend: [(&str, &str, &str); 3] = [
            ("A", "A", "top-left cell \u{2014} column A, row A"),
            ("Z", "Z", "bottom-right cell"),
            (
                "M",
                "A",
                "column M, row A \u{2014} then press G, H or Space",
            ),
        ];
        for (col, row, desc) in legend {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                keycap(ui, col, 26.0, 26.0, accent, true);
                keycap(ui, row, 26.0, 26.0, accent, true);
                ui.add_space(4.0);
                para(ui, desc, theme::font_regular(12.5), theme::TEXT_MUTED);
            });
        }
    });

    group_label(ui, "ROADMAP");
    card(ui, |ui| {
        let items: [(&str, &str, &str, Color32); 5] = [
            (
                "Free mode",
                "Planned",
                "Move the pointer without opening the grid at all.",
                theme::TEXT_MUTED,
            ),
            (
                "Drag & drop and scrolling",
                "Planned",
                "Grab, drop and scroll from the keyboard, with a held-button layer.",
                theme::TEXT_MUTED,
            ),
            (
                "Windows",
                "Next",
                "A native hooks backend with Right Alt as the default hotkey.",
                accent,
            ),
            (
                "Linux \u{00B7} X11",
                "Next",
                "XTEST / XInput backend reusing the same grid and state machine.",
                accent,
            ),
            (
                "Linux \u{00B7} Wayland",
                "Research",
                "Portal and virtual-input protocols where the compositor allows them.",
                theme::TEXT_MUTED,
            ),
        ];
        for (index, (title, status, desc, color)) in items.iter().enumerate() {
            if index > 0 {
                hairline(ui);
            }
            ui.horizontal(|ui| {
                let text_w = (ui.available_width() - 90.0).max(160.0);
                ui.allocate_ui_with_layout(vec2(text_w, 0.0), Layout::top_down(Align::Min), |ui| {
                    ui.set_width(text_w);
                    ui.spacing_mut().item_spacing = vec2(0.0, 2.0);
                    para(ui, title, theme::font_medium(13.5), theme::TEXT);
                    para(ui, desc, theme::font_regular(12.5), theme::TEXT_MUTED);
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    badge(ui, status, *color);
                });
            });
        }
        ui.add_space(4.0);
        para(
            ui,
            "macOS is fully supported today. The grid layout, input state machine and settings are platform independent so the remaining backends plug into the same core.",
            theme::font_regular(12.0),
            theme::TEXT_FAINT,
        );
    });

    group_label(ui, "CREDITS & LICENSE");
    card(ui, |ui| {
        credit_row(ui, "License", "GPL-3.0-or-later");
        hairline(ui);
        credit_row(
            ui,
            "Built with",
            "Rust \u{00B7} egui & eframe \u{00B7} CoreGraphics",
        );
        hairline(ui);
        credit_row(ui, "Typefaces", "Inter & JetBrains Mono (SIL OFL 1.1)");
        hairline(ui);
        credit_row(
            ui,
            "Config file",
            &Config::path()
                .map(|p| p.display().to_string())
                .unwrap_or_else(|| "Unavailable".to_owned()),
        );
        let _ = app;
    });
}

fn credit_row(ui: &mut Ui, label: &str, value: &str) {
    ui.horizontal(|ui| {
        let label_w = 110.0;
        ui.allocate_ui_with_layout(vec2(label_w, 0.0), Layout::top_down(Align::Min), |ui| {
            ui.set_width(label_w);
            para(ui, label, theme::font_medium(12.5), theme::TEXT_MUTED);
        });
        let value_w = (ui.available_width() - 4.0).max(120.0);
        ui.allocate_ui_with_layout(vec2(value_w, 0.0), Layout::top_down(Align::Min), |ui| {
            ui.set_width(value_w);
            para(ui, value, theme::font_medium(12.5), theme::TEXT);
        });
    });
}
