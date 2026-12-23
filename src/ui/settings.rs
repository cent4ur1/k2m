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
use crate::config::{Accent, ClickButton, ClickMode, Config, Hotkey};
use crate::hover::{HoverBindings, HoverDirection};
use crate::overlay;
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
        pos2(logo.right() + 12.0, logo.top() + 6.0),
        Align2::LEFT_CENTER,
        "Keyboard",
        theme::font_bold(18.0),
        theme::TEXT,
    );
    painter.text(
        pos2(logo.right() + 12.0, logo.top() + 27.0),
        Align2::LEFT_CENTER,
        "to Mouse",
        theme::font_bold(18.0),
        theme::TEXT,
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
    painter.rect_filled(card, CornerRadius::ZERO, theme::SURFACE);
    painter.rect_stroke(
        card,
        CornerRadius::ZERO,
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
    } else if snap.input_paused {
        (
            "Input paused",
            "Quit and reopen Keyboard to Mouse",
            theme::WARNING,
        )
    } else if !app.config.enabled {
        ("Keyboard to Mouse", "Turn it on in General", theme::WARNING)
    } else if snap.accessibility && snap.tap_installed {
        (
            "Keyboard to Mouse",
            "Press the hotkey anywhere",
            theme::SUCCESS,
        )
    } else if snap.accessibility {
        ("Keyboard to Mouse", "Starting the key listener", accent)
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
        painter.rect_filled(
            Rect::from_center_size(dot_center, Vec2::splat((7.0 + pulse * 3.0) * 2.0)),
            CornerRadius::ZERO,
            theme::with_alpha(color, 0.16 * (1.0 - pulse * 0.6)),
        );
    }
    painter.rect_filled(
        Rect::from_center_size(dot_center, Vec2::splat(8.0)),
        CornerRadius::ZERO,
        color,
    );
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
        pos2(rail.left() + 24.0, rail.bottom() - 40.0),
        Align2::LEFT_CENTER,
        "Keyboard to Mouse",
        theme::font_regular(11.0),
        theme::TEXT_FAINT,
    );
    painter.text(
        pos2(rail.left() + 24.0, rail.bottom() - 23.0),
        Align2::LEFT_CENTER,
        format!("v{}  \u{00B7}  {platform}", env!("CARGO_PKG_VERSION")),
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
        painter.rect_filled(rect, CornerRadius::ZERO, theme::with_alpha(accent, 0.12));
        painter.rect_stroke(
            rect,
            CornerRadius::ZERO,
            Stroke::new(1.0, theme::with_alpha(accent, 0.35)),
            StrokeKind::Inside,
        );
        painter.rect_filled(
            Rect::from_center_size(pos2(rect.left() + 15.0, rect.center().y), Vec2::splat(6.4)),
            CornerRadius::ZERO,
            accent,
        );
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
            for error in displayed_errors(&app.config_error, &app.save_error) {
                callout(ui, error, theme::DANGER, Icon::Warning);
            }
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
        painter.rect_filled(track, CornerRadius::ZERO, theme::white(0.05));
        let visible = body.height() / (body.height() + app.max_scroll);
        let thumb_h = (body.height() * visible).max(36.0);
        let thumb_y = body.top() + (app.scroll / app.max_scroll) * (body.height() - thumb_h);
        let thumb = Rect::from_min_size(pos2(track_x, thumb_y), vec2(4.0, thumb_h));
        painter.rect_filled(thumb, CornerRadius::ZERO, theme::white(0.20));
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
        .corner_radius(CornerRadius::ZERO)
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

/// A small square tile holding a vector icon.
fn icon_tile(ui: &mut Ui, icon: Icon, tint: Color32) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(38.0, 38.0), Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::ZERO, theme::with_alpha(tint, 0.13));
    painter.rect_stroke(
        rect,
        CornerRadius::ZERO,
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
    painter.rect_filled(rect, CornerRadius::ZERO, theme::with_alpha(color, 0.12));
    painter.rect_stroke(
        rect,
        CornerRadius::ZERO,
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
// A pending save can fail while an unrelated draft is still invalid. Showing
// only the first error would hide the failed write until the draft is fixed.
fn displayed_errors<'a>(
    config_error: &'a Option<String>,
    save_error: &'a Option<String>,
) -> impl Iterator<Item = &'a str> {
    [config_error.as_deref(), save_error.as_deref()]
        .into_iter()
        .flatten()
}

fn callout(ui: &mut Ui, text: &str, color: Color32, icon: Icon) {
    Frame::new()
        .fill(theme::with_alpha(color, 0.08))
        .stroke(Stroke::new(1.0, theme::with_alpha(color, 0.22)))
        .corner_radius(CornerRadius::ZERO)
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

/// Validate a hover edit against every visible draft before committing it.
/// Invalid text stays in the field for correction and never reaches the live
/// config, shared state or the save queue.
fn commit_hover_draft(
    app: &mut K2mApp,
    ctx: &egui::Context,
    direction: HoverDirection,
    index: usize,
) {
    if stage_hover_draft_edit(app, direction, index) {
        // Restoring the accepted canonical text resolves the error without
        // publishing an edit or requesting a redundant save/input reset.
        if app.config == app.last_valid_config {
            if app.config_error.take().is_some() {
                ctx.request_repaint();
            }
        } else {
            app.config_changed(ctx, true);
        }
    } else {
        ctx.request_repaint();
    }
}

/// Stage a validated hover edit without publishing or scheduling persistence.
/// The caller decides how an accepted edit is saved.
fn stage_hover_draft_edit(app: &mut K2mApp, direction: HoverDirection, index: usize) -> bool {
    let mut candidate = HoverBindings::default();
    for (draft_index, candidate_direction) in HoverDirection::ALL.into_iter().enumerate() {
        candidate.set(
            candidate_direction,
            app.hover_binding_drafts[draft_index].clone(),
        );
    }
    if let Err(error) = candidate.replace_checked(direction, &app.hover_binding_drafts[index]) {
        app.config_error = Some(error);
        return false;
    }
    if let Err(error) = candidate.validate_all() {
        app.config_error = Some(error);
        return false;
    }

    let canonical = candidate.text(direction).to_owned();
    app.hover_binding_drafts[index] = canonical.clone();
    if let Err(error) = app.config.apply_checked(|config| {
        config.hover_bindings.set(direction, canonical);
    }) {
        app.config_error = Some(error);
        false
    } else {
        true
    }
}

fn apply_config_edit(app: &mut K2mApp, ui: &Ui, edit: impl FnOnce(&mut Config)) -> bool {
    if let Err(error) = app.config.apply_checked(edit) {
        app.config_error = Some(error);
        ui.ctx().request_repaint();
        false
    } else {
        app.config_changed(ui.ctx(), true)
    }
}

fn physical_hotkey_label(hotkey: Hotkey) -> String {
    let side = if hotkey.is_left() {
        "Left side"
    } else {
        "Right side"
    };
    format!("{side} · {}", hotkey.label())
}

/// Draw all six physical modifiers as two rows of three. The segmented
/// control always expands to its whole row, so one six-option row would be
/// unreadable. Returns the clicked index rather than mutating the config.
fn physical_hotkey_rows(
    ui: &mut Ui,
    id_salt: &str,
    selected: &mut usize,
    accent: Color32,
) -> Option<usize> {
    let labels: Vec<String> = Hotkey::ALL
        .iter()
        .copied()
        .map(physical_hotkey_label)
        .collect();
    let mut clicked = None;
    let gap = 12.0;
    for row in 0..2 {
        let width = ((ui.available_width() - gap) / 3.0).max(1.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap / 2.0;
            for column in 0..3 {
                let index = row * 3 + column;
                ui.allocate_ui_with_layout(vec2(width, 0.0), Layout::top_down(Align::Min), |ui| {
                    ui.set_width(width);
                    let mut marker = usize::from(*selected != index);
                    if widgets::segmented(
                        ui,
                        &format!("{id_salt}-{index}"),
                        &[labels[index].as_str()],
                        &mut marker,
                        accent,
                    ) {
                        clicked = Some(index);
                    }
                });
            }
        });
    }
    clicked
}

fn quick_hotkey_on_side(config: &Config, left: bool) -> Hotkey {
    let candidates = if left {
        [Hotkey::LeftCommand, Hotkey::LeftOption, Hotkey::LeftControl]
    } else {
        [
            Hotkey::RightCommand,
            Hotkey::RightOption,
            Hotkey::RightControl,
        ]
    };
    candidates
        .into_iter()
        .find(|hotkey| *hotkey != config.hotkey && *hotkey != config.hover_hotkey)
        .unwrap_or(candidates[0])
}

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
        if let Some(index) = physical_hotkey_rows(ui, "hotkey", &mut selected, accent) {
            let hotkey = Hotkey::ALL[index];
            apply_config_edit(app, ui, |config| config.hotkey = hotkey);
        }
        ui.add_space(2.0);
        para(
            ui,
            app.config.hotkey.description(),
            theme::font_regular(12.0),
            theme::TEXT_MUTED,
        );
        hairline(ui);
        let mut enabled = app.config.enabled;
        if setting_toggle(
            ui,
            "Enable Keyboard to Mouse",
            "When off, the hotkey is ignored and the grid stays closed.",
            &mut enabled,
            accent,
        ) {
            apply_config_edit(app, ui, |config| config.enabled = enabled);
        }
    });

    group_label(ui, "CLICK MODE");
    card(ui, |ui| {
        let mut mode = usize::from(app.config.click_mode == ClickMode::Quick);
        if widgets::segmented(ui, "click_mode", &["Standard", "Quick"], &mut mode, accent) {
            let click_mode = if mode == 0 {
                ClickMode::Standard
            } else {
                ClickMode::Quick
            };
            apply_config_edit(app, ui, |config| config.click_mode = click_mode);
        }
        para(
            ui,
            match app.config.click_mode {
                ClickMode::Standard => {
                    "Standard: G left-click / H right-click happen immediately on their third press. Other third keys highlight a subcell and need a fourth key: D double, T triple, M middle, B back, F forward."
                }
                ClickMode::Quick => {
                    "Quick: with the grid closed, hold the configured Quick modifier and press its paired mouse button to open the grid. Pick a column, row and subcell; the third selection clicks with the configured button immediately."
                }
            },
            theme::font_regular(12.5),
            theme::TEXT_MUTED,
        );
        if app.config.click_mode == ClickMode::Quick {
            hairline(ui);
            para(ui, "Quick modifier", theme::font_medium(13.0), theme::TEXT);
            let mut selected = Hotkey::ALL
                .iter()
                .position(|hotkey| *hotkey == app.config.quick_hotkey)
                .unwrap_or(0);
            if let Some(index) = physical_hotkey_rows(ui, "quick_hotkey", &mut selected, accent) {
                let quick_hotkey = Hotkey::ALL[index];
                apply_config_edit(app, ui, |config| {
                    config.quick_hotkey = quick_hotkey;
                    config.quick_button = if quick_hotkey.is_left() {
                        ClickButton::Left
                    } else {
                        ClickButton::Right
                    };
                });
            }
            ui.add_space(4.0);
            para(
                ui,
                "Quick mouse button",
                theme::font_medium(13.0),
                theme::TEXT,
            );
            let mut button = ClickButton::ALL
                .iter()
                .position(|candidate| *candidate == app.config.quick_button)
                .unwrap_or(0);
            let button_labels: Vec<&str> = ClickButton::ALL
                .iter()
                .map(|button| button.label())
                .collect();
            if widgets::segmented(ui, "quick_button", &button_labels, &mut button, accent) {
                let quick_button = ClickButton::ALL[button];
                apply_config_edit(app, ui, |config| {
                    config.quick_button = quick_button;
                    let left = quick_button == ClickButton::Left;
                    if config.quick_hotkey.is_left() != left {
                        config.quick_hotkey = quick_hotkey_on_side(config, left);
                    }
                });
            }
            let quick_hint = format!(
                "Hold {} and press {} to open the grid. They are paired on the same side. Once it is open, the third selection clicks with this button.",
                physical_hotkey_label(app.config.quick_hotkey),
                app.config.quick_button.label()
            );
            para(
                ui,
                &quick_hint,
                theme::font_regular(12.0),
                theme::TEXT_MUTED,
            );
        }
    });

    group_label(ui, "HOVER");
    card(ui, |ui| {
        let mut hover_enabled = app.config.hover_enabled;
        if setting_toggle(
            ui,
            "Hover",
            "Tap the Hover modifier to activate directional movement. A fresh mapped direction press starts moving three points per due motion tick. Press the active direction again to stop and revoke input; releasing it leaves motion on until another fresh press or another stop. Another direction switches without revoking, and repeats do not retrigger motion. Esc or tapping the Hover modifier again also stops and revokes input. G and H click only in an open grid.",
            &mut hover_enabled,
            accent,
        ) {
            apply_config_edit(app, ui, |config| config.hover_enabled = hover_enabled);
        }
        if app.config.hover_enabled {
            hairline(ui);
            para(ui, "Hover modifier", theme::font_medium(13.0), theme::TEXT);
            let mut selected = Hotkey::ALL
                .iter()
                .position(|hotkey| *hotkey == app.config.hover_hotkey)
                .unwrap_or(0);
            if let Some(index) = physical_hotkey_rows(ui, "hover_hotkey", &mut selected, accent) {
                let hover_hotkey = Hotkey::ALL[index];
                apply_config_edit(app, ui, |config| config.hover_hotkey = hover_hotkey);
            }
            ui.add_space(4.0);
            let gap = 14.0;
            let column_width = ((ui.available_width() - gap) / 2.0).max(140.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                for directions in [
                    [HoverDirection::Up, HoverDirection::Left],
                    [HoverDirection::Down, HoverDirection::Right],
                ] {
                    ui.allocate_ui_with_layout(
                        vec2(column_width, 0.0),
                        Layout::top_down(Align::Min),
                        |ui| {
                            ui.set_width(column_width);
                            for direction in directions {
                                para(ui, direction.label(), theme::font_medium(12.5), theme::TEXT);
                                let index = HoverDirection::ALL
                                    .iter()
                                    .position(|candidate| *candidate == direction)
                                    .expect("every hover direction has a draft");
                                let response = ui.add(
                                    egui::TextEdit::multiline(&mut app.hover_binding_drafts[index])
                                        .id(ui.make_persistent_id((
                                            "hover_binding",
                                            direction.label(),
                                        )))
                                        .desired_rows(1)
                                        .desired_width(f32::INFINITY),
                                );
                                if response.changed() {
                                    commit_hover_draft(app, ui.ctx(), direction, index);
                                }
                            }
                        },
                    );
                }
            });
        }
    });

    group_label(ui, "QUICK START");
    card(ui, |ui| {
        card_title(ui, "Column, row, then subcell");
        let steps: [(&str, &str); 3] = [
            (
                "Summon the grid",
                "Press the hotkey once. The grid opens on the display under your pointer; your first key picks a column across A\u{2013};.",
            ),
            (
                "Narrow with a row, then a subcell",
                "Rows run Q\u{2013}/ top to bottom. After the row, the chosen cell opens into a 3 \u{00D7} 10 subgrid. Your third key picks one subcell.",
            ),
            (
                "Act after the third selection",
                "In Standard mode, G left-click and H right-click act immediately on their third press. Other third keys highlight a subcell, then D double, T triple, M middle, B back and F forward act on a fourth press. In Quick mode, the third selection clicks with the configured button immediately. Space or Enter moves to the subcell without clicking. Backspace steps back subcell, row, then column; Esc closes.",
            ),
        ];
        for (index, (title, desc)) in steps.iter().enumerate() {
            ui.horizontal(|ui| {
                let (rect, _) = ui.allocate_exact_size(vec2(24.0, 24.0), Sense::hover());
                let painter = ui.painter();
                painter.rect_filled(rect, CornerRadius::ZERO, theme::with_alpha(accent, 0.15));
                painter.rect_stroke(
                    rect,
                    CornerRadius::ZERO,
                    Stroke::new(1.0, theme::with_alpha(accent, 0.45)),
                    StrokeKind::Inside,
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
            keycap(ui, "Q", 24.0, 24.0, accent, true);
            para(ui, "top-left", theme::font_regular(12.0), theme::TEXT_MUTED);
            para(ui, "\u{00B7}", theme::font_regular(12.0), theme::TEXT_FAINT);
            keycap(ui, ";", 24.0, 24.0, accent, true);
            keycap(ui, "/", 24.0, 24.0, accent, true);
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
                    } else if !app.config.enabled {
                        "Keyboard to Mouse is paused. Turn on Enable Keyboard to Mouse above to open the grid."
                    } else {
                        "Open the grid on the display under your pointer. It is intended to stay click-through and non-activating; press Esc to close."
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
                clicked = widgets::button(ui, label, kind, accent, open || app.config.enabled).clicked();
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
                ui.painter().rect_filled(
                    Rect::from_center_size(rect.center(), Vec2::splat(6.4)),
                    CornerRadius::ZERO,
                    accent,
                );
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
                    accent,
                    1.7,
                );
                let text = format!(
                    "Last queued action: {} at {} on {} (pointer at {:.0}, {:.0})",
                    last.action.label(),
                    last.coordinate,
                    last.display_name,
                    last.target.0,
                    last.target.1
                );
                para(ui, &text, theme::font_regular(12.5), theme::TEXT_MUTED);
            });
        }

        if snap.backend_supported && snap.input_paused {
            ui.add_space(4.0);
            callout(
                ui,
                snap.tap_error.as_deref().unwrap_or(
                    "Input is paused. Quit and reopen Keyboard to Mouse to resume input.",
                ),
                theme::WARNING,
                Icon::Warning,
            );
        } else if snap.backend_supported && !snap.accessibility {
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
                "Accessibility is granted. The keyboard listener is starting up or awaiting installation; active input handling is not yet confirmed.",
                accent,
                Icon::Info,
            );
        }
    });
}

// ---------------------------------------------------------------------------
// Appearance
// ---------------------------------------------------------------------------

fn page_appearance(ui: &mut Ui, app: &mut K2mApp, _snap: &Snapshot) {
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
            "Sets the colour of settings buttons, the envelope slider and the accent swatches. The overlay keeps its own mirrored staging tints.",
            theme::font_regular(12.5),
            theme::TEXT_MUTED,
        );
        ui.add_space(6.0);
        let mut selected = app.config.accent;
        if widgets::swatches(ui, &mut selected, accent) {
            apply_config_edit(app, ui, |config| config.accent = selected);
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
        // Backdrop opacity slider ---------------------------------------------
        ui.horizontal(|ui| {
            para(
                ui,
                "Backdrop opacity",
                theme::font_medium(13.5),
                theme::TEXT,
            );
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
            "How strongly the configured backdrop colour and mirrored tints cover the desktop behind the grid.",
            theme::font_regular(12.5),
            theme::TEXT_MUTED,
        );
        ui.add_space(4.0);
        let mut opacity = app.config.scrim_opacity;
        if widgets::slider(ui, &mut opacity, 0.10..=0.96, accent) {
            if let Err(error) = app.config.apply_checked(|config| {
                config.scrim_opacity = opacity;
            }) {
                app.config_error = Some(error);
                ui.ctx().request_repaint();
            } else {
                app.config_changed(ui.ctx(), false);
            }
        }
        hairline(ui);
        let mut animate = app.config.animate;
        if setting_toggle(
            ui,
            "Fade-in animation",
            "Gently fade the whole overlay in when it opens. Backdrop opacity stays independent.",
            &mut animate,
            accent,
        ) {
            apply_config_edit(app, ui, |config| config.animate = animate);
        }
    });

    group_label(ui, "ILLUSTRATION");
    card(ui, |ui| {
        para(ui, "Overlay styling", theme::font_medium(13.5), theme::TEXT);
        para(
            ui,
            "Illustrative preview: D / D, subcell (4,1). It does not follow your keyboard selection.",
            theme::font_regular(12.5),
            theme::TEXT_MUTED,
        );
        ui.add_space(4.0);
        let aspect = 0.58;
        let width = (ui.available_width() * 0.42)
            .clamp(170.0, 300.0)
            .min(ui.available_width().max(1.0))
            .min(ui.available_height().max(1.0) / aspect);
        let (rect, _) = ui.allocate_exact_size(vec2(width, width * aspect), Sense::hover());
        overlay::preview(ui.painter(), rect, &app.config);
    });
}

// ---------------------------------------------------------------------------
// Actions
// ---------------------------------------------------------------------------

fn page_actions(ui: &mut Ui, app: &mut K2mApp) {
    let accent = accent_color(app.config.accent);

    group_label(
        ui,
        "CLICK ACTIONS \u{2014} PRESS AFTER A SUBCELL IS HIGHLIGHTED",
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
                    "Glide the pointer to the centre of the highlighted subcell without clicking. Enter works too, and both only work when an action is ready.",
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
                "Clears the subcell highlight first, then the row, then the column.",
            ),
            (
                "Esc",
                "Close",
                "Dismisses the grid without moving the pointer or clicking.",
            ),
            (
                "A; Q/ G",
                "Coordinates & actions share keys",
                "The letters A\u{2013}; choose the column, then Q\u{2013}/ choose the row. In Standard mode G left-click and H right-click act immediately on their third press, so they can also serve as a column or row key first. Other third keys highlight a subcell; D double, T triple, M middle, B back and F forward act on a fourth press. In Quick mode, the third selection clicks with the configured button immediately. In Hover mode G and H click.",
            ),
            (
                "Hold",
                "No key repeat",
                "Holding a key down registers once, not repeatedly. Auto-repeat from keys consumed while open is ignored as the grid closes, so it cannot leak into the app underneath.",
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
                            "Keyboard to Mouse can watch the hotkey and move the pointer."
                        } else {
                            "Keyboard to Mouse cannot see keys or click until this is on."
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
            "macOS requires every app that listens to global keys or synthesizes mouse events to be approved in Privacy & Security \u{2192} Accessibility. Keyboard to Mouse uses it only to detect your hotkey, read the letters you type while the grid is open and perform the action you chose. Nothing is logged or sent anywhere.",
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
            "Running from a terminal with cargo run? macOS attributes the permission to your terminal app. Add Terminal, iTerm or your editor to the Accessibility list, then relaunch. A bundled Keyboard to Mouse.app only needs to be added once.",
            accent,
            Icon::Info,
        );
    });

    group_label(ui, "INPUT BACKEND");
    card(ui, |ui| {
        let installed = snap.tap_installed && !snap.input_paused;
        status_line(
            ui,
            "Keyboard event tap",
            if snap.input_paused {
                "Paused"
            } else if installed {
                "Installed"
            } else {
                "Not installed"
            },
            if installed {
                theme::SUCCESS
            } else if snap.input_paused {
                theme::WARNING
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
                "No displays reported yet. Keyboard to Mouse refreshes the list every couple of seconds.",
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
            ui.painter().rect_filled(
                Rect::from_center_size(rect.center(), Vec2::splat(6.4)),
                CornerRadius::ZERO,
                value_color,
            );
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
                    para(ui, "Keyboard to Mouse", theme::font_bold(26.0), theme::TEXT);
                    badge(ui, &format!("v{}", env!("CARGO_PKG_VERSION")), accent);
                });
                para(
                    ui,
                    "Point. Click. Without leaving the keyboard.",
                    theme::font_medium(13.0),
                    accent,
                );
            });
        });
        ui.add_space(8.0);
        para(
            ui,
            "Keyboard to Mouse is a pointer for people who would rather keep their hands on the keys. One tap opens a 10 \u{00D7} 30 grid across the display under your pointer. A column, then a row, opens a 3 \u{00D7} 10 subgrid. In Standard mode G and H click on their third press; other third keys highlight a subcell, then act on a fourth press. In Quick mode, hold the configured Quick modifier and press its paired mouse button to open the grid; the third selection clicks with the configured button immediately. In Hover mode, tap the Hover modifier to activate movement, then press a mapped direction to move three points per due motion tick. Press the active direction again to stop and revoke input; releasing it leaves motion on until another fresh press or another stop. Another direction switches without revoking, and repeats do not retrigger motion. Esc or tapping the Hover modifier again also stops and revokes input. The grid stays out of the way: no sidebar, legend, glow or badges.",
            theme::font_regular(13.0),
            theme::TEXT_SECONDARY,
        );
        ui.add_space(8.0);
        hairline(ui);
        ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
        let legend: [(&str, &str, &str); 5] = [
            ("A", "Q", "top-left of the full grid: column A, row Q"),
            (";", "/", "bottom-right: the tenth column, thirtieth row"),
            (
                "D",
                "D",
                "that cell opens a 3 \u{00D7} 10 subgrid; a third key highlights a subcell",
            ),
            (
                "G",
                "H",
                "in Standard mode G/H click on the third press; in Quick the third selection clicks with the paired button; other actions need a fourth key",
            ),
            (
                "Space",
                "\u{21B5}",
                "action-ready moves to the highlighted subcell centre; Backspace steps back subcell, row, column",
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
            "macOS has a native backend implemented, but its event tap, hotkey handling, click-through, nonactivation and physical targeting still need live validation on real displays. The grid, input state machine and settings are shared across platforms. Windows and X11 are planned; Wayland is research.",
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

#[cfg(test)]
mod tests {
    use super::{commit_hover_draft, displayed_errors, stage_hover_draft_edit};
    use crate::config::Config;
    use crate::hover::{HoverBindings, HoverDirection};
    use crate::state::SharedState;
    use crate::ui::{K2mApp, Page};
    use std::sync::{Arc, Mutex};
    use std::time::Instant;

    fn synthetic_app() -> K2mApp {
        let config = Config::default();
        K2mApp {
            shared: Arc::new(Mutex::new(SharedState::new(config.clone()))),
            hover_binding_drafts: [
                config.hover_bindings.up.clone(),
                config.hover_bindings.left.clone(),
                config.hover_bindings.down.clone(),
                config.hover_bindings.right.clone(),
            ],
            last_valid_config: config.clone(),
            config,
            page: Page::General,
            scroll: 0.0,
            max_scroll: 0.0,
            saved_at: None,
            save_error: None,
            config_error: None,
            save_due: None,
            last_refresh: Instant::now(),
            capture: None,
        }
    }

    #[test]
    fn invalid_visible_hover_draft_blocks_unrelated_edit_without_publishing_it() {
        let mut app = synthetic_app();
        let original = Config::default();
        app.hover_binding_drafts[0] = "W, not-a-key".into();
        assert!(!stage_hover_draft_edit(&mut app, HoverDirection::Up, 0));
        let invalid_error = app
            .config_error
            .clone()
            .expect("invalid token must be reported");
        assert!(invalid_error.contains("not-a-key"), "{invalid_error}");

        app.hover_binding_drafts[1] = "J".into();
        assert!(
            !stage_hover_draft_edit(&mut app, HoverDirection::Left, 1),
            "a valid edit must not commit while Up remains invalid"
        );
        assert_eq!(app.hover_binding_drafts[0], "W, not-a-key");
        assert_eq!(app.hover_binding_drafts[1], "J");
        assert_eq!(
            app.config, original,
            "invalid drafts must not reach live config"
        );
        assert_eq!(app.last_valid_config, original);
        assert_eq!(app.shared.lock().unwrap().config, original);
        assert_eq!(app.config_error, Some(invalid_error));
        assert!(app.save_due.is_none() && app.saved_at.is_none()); // staging cannot queue a save
    }

    #[test]
    fn unrelated_setting_cannot_clear_or_publish_past_an_invalid_hover_draft() {
        let mut app = synthetic_app();
        let original = Config::default();
        app.hover_binding_drafts[0] = "W, not-a-key".into();
        assert!(!stage_hover_draft_edit(&mut app, HoverDirection::Up, 0));
        let invalid_error = app
            .config_error
            .clone()
            .expect("invalid token must be reported");

        let ctx = egui::Context::default();
        app.config.enabled = false;
        assert!(!app.config_changed(&ctx, true));
        assert!(ctx.has_requested_repaint());
        assert_eq!(app.hover_binding_drafts[0], "W, not-a-key");
        assert_eq!(app.config, original);
        assert_eq!(app.last_valid_config, original);
        assert_eq!(app.shared.lock().unwrap().config, original);
        assert_eq!(app.config_error, Some(invalid_error));
        assert!(app.save_due.is_none() && app.saved_at.is_none());
    }

    #[test]
    fn restoring_accepted_hover_text_clears_the_error_without_saving_or_revoking_input() {
        let mut app = synthetic_app();
        let original = Config::default();
        let input_epoch = app.shared.lock().unwrap().input_epoch;
        app.hover_binding_drafts[1] = "A, not-a-key".into();
        commit_hover_draft(&mut app, &egui::Context::default(), HoverDirection::Left, 1);
        assert!(app.config_error.is_some());

        // Canonicalize different casing to the exact accepted binding.
        app.hover_binding_drafts[1] = "a, left".into();
        let ctx = egui::Context::default();
        commit_hover_draft(&mut app, &ctx, HoverDirection::Left, 1);
        assert_eq!(app.hover_binding_drafts[1], "A, Left");
        assert_eq!(app.config_error, None);
        assert!(ctx.has_requested_repaint());
        assert_eq!(app.config, original);
        assert_eq!(app.last_valid_config, original);
        assert_eq!(app.shared.lock().unwrap().config, original);
        assert_eq!(app.shared.lock().unwrap().input_epoch, input_epoch);
        assert!(app.save_due.is_none() && app.saved_at.is_none());
    }

    #[test]
    fn valid_hover_draft_is_canonicalized_without_publishing_before_its_caller() {
        let mut app = synthetic_app();
        let original = Config::default();
        app.hover_binding_drafts[1] = "j".into();
        assert!(stage_hover_draft_edit(&mut app, HoverDirection::Left, 1));
        assert_eq!(app.hover_binding_drafts[1], "J");
        assert_eq!(app.config.hover_bindings.left, "J");
        assert_eq!(app.config.hover_bindings.up, original.hover_bindings.up);
        assert_eq!(app.shared.lock().unwrap().config, original);
        assert!(app.save_due.is_none() && app.saved_at.is_none());
    }

    #[test]
    fn hover_drafts_start_from_their_live_bindings() {
        assert_eq!(HoverBindings::default(), Config::default().hover_bindings);
    }

    #[test]
    fn validation_and_persistence_errors_are_both_visible() {
        let validation = Some("invalid opacity".to_owned());
        let persistence = Some("permission denied".to_owned());
        assert_eq!(
            displayed_errors(&validation, &persistence).collect::<Vec<_>>(),
            vec!["invalid opacity", "permission denied"]
        );
        assert_eq!(
            displayed_errors(&validation, &None).collect::<Vec<_>>(),
            vec!["invalid opacity"]
        );
        assert_eq!(
            displayed_errors(&None, &persistence).collect::<Vec<_>>(),
            vec!["permission denied"]
        );
        assert_eq!(
            displayed_errors(&None, &None).collect::<Vec<_>>(),
            Vec::<&str>::new()
        );
    }
}
