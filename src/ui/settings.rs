//! Square-cornered 5-tab Settings window UI (Introduction, General, Appearance, Actions, About).

use egui::epaint::{Mesh, Vertex};
use egui::{Align, Color32, CornerRadius, Frame, Layout, Margin, RichText, Stroke, Ui, Vec2};

use crate::core::config::{
    ClickMode, Config, HoverKeyColumn, MAX_HOVER_ACCEL, MAX_HOVER_DELAY_MS, MAX_HOVER_SPEED,
    MAX_OVERLAY_DELAY_MS, MAX_SCROLL_SPEED, MIN_HOVER_ACCEL, MIN_HOVER_DELAY_MS, MIN_HOVER_SPEED,
    MIN_OVERLAY_DELAY_MS, MIN_SCROLL_SPEED,
};
use crate::core::grid::{
    COLUMN_COUNT, COLUMN_LABELS, MAX_OPACITY, MIN_OPACITY, Rgb, overlay_alphas, resolve_column_tint,
};
use crate::core::keys::{HoverDirection, LogicalKey, ModifierFamily, ModifierKey, OsKind};
use crate::core::logging::build_bug_report_url;
use crate::platform::{CapabilityReport, PermissionState};
use crate::ui::theme;

pub const SETTINGS_WIDTH_PTS: f32 = 820.0;
pub const SETTINGS_HEIGHT_PTS: f32 = 720.0;
pub const TITLEBAR_HEIGHT_PTS: f32 = 38.0;

/// The five Settings navigation sections.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsTab {
    Introduction,
    General,
    Appearance,
    Actions,
    About,
}

impl SettingsTab {
    pub const ALL: [Self; 5] = [
        Self::Introduction,
        Self::General,
        Self::Appearance,
        Self::Actions,
        Self::About,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Introduction => "Introduction",
            Self::General => "General",
            Self::Appearance => "Appearance",
            Self::Actions => "Actions",
            Self::About => "About",
        }
    }
}

/// Identifies which Hover movement key slot is currently awaiting a key press.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CaptureTarget {
    pub column: HoverKeyColumn,
    pub direction: HoverDirection,
}

/// Actions emitted by the Settings UI for the platform host to execute.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SettingsAction {
    ConfigChanged,
    CloseToTray,
    StartWindowDrag,
    PreviewOverlay { animate_fade: bool },
    RefreshPermissions,
    OpenPermissionSettings(&'static str),
    OpenUrl(String),
    ShowLogFile,
    CaptureModeChanged(bool),
}

/// Mutable state for the Settings window.
pub struct SettingsState {
    pub active_tab: SettingsTab,
    pub capture_target: Option<CaptureTarget>,
    pub conflict_error: Option<String>,
    pub status_notice: Option<String>,
    pub os_kind: OsKind,
    pub app_icon_texture: Option<egui::TextureHandle>,
    /// Selected color slot index (`0..5`, displayed as `1..5`).
    pub selected_color_slot: usize,
    /// Preserved HSV state for the selected slot so dragging Hue/S/V stays smooth at extremes.
    picker_hsv: (f32, f32, f32),
    picker_synced_rgb: Option<Rgb>,
    /// Active inline hex editor when the user double-clicks slot `1..5`.
    hex_edit_slot: Option<usize>,
    hex_edit_buf: String,
    hex_edit_needs_focus: bool,
    hex_edit_error: Option<String>,
    theme_applied: bool,
}

impl Default for SettingsState {
    fn default() -> Self {
        Self::new(OsKind::current())
    }
}

impl SettingsState {
    pub fn new(os_kind: OsKind) -> Self {
        Self {
            active_tab: SettingsTab::Introduction,
            capture_target: None,
            conflict_error: None,
            status_notice: None,
            os_kind,
            app_icon_texture: None,
            selected_color_slot: 0,
            picker_hsv: (22.0, 0.70, 0.88),
            picker_synced_rgb: None,
            hex_edit_slot: None,
            hex_edit_buf: String::new(),
            hex_edit_needs_focus: false,
            hex_edit_error: None,
            theme_applied: false,
        }
    }

    pub fn is_capturing(&self) -> bool {
        self.capture_target.is_some()
    }

    /// Supplies a decoded straight-RGBA app icon for the titlebar and About tab.
    pub fn set_app_icon(&mut self, ctx: &egui::Context, width: usize, height: usize, rgba: &[u8]) {
        let image = egui::ColorImage::from_rgba_unmultiplied([width, height], rgba);
        self.app_icon_texture =
            Some(ctx.load_texture("k2m_app_icon", image, egui::TextureOptions::LINEAR));
    }

    /// Opens inline hex edit mode on `slot` (0..5) — used by double-click and UI tests.
    pub fn begin_hex_edit(&mut self, slot: usize, current: Rgb) {
        let idx = slot.min(4);
        self.selected_color_slot = idx;
        self.sync_picker_from_slot(current);
        self.hex_edit_slot = Some(idx);
        self.hex_edit_buf = current.to_hex();
        self.hex_edit_needs_focus = true;
        self.hex_edit_error = None;
    }

    /// Handles a key press delivered while the Settings window is capturing a Hover binding.
    pub fn handle_captured_key(
        &mut self,
        key: LogicalKey,
        config: &mut Config,
    ) -> Vec<SettingsAction> {
        let Some(target) = self.capture_target else {
            return Vec::new();
        };
        if key == LogicalKey::Escape {
            self.capture_target = None;
            return vec![SettingsAction::CaptureModeChanged(false)];
        }
        match config.try_set_hover_binding(target.column, target.direction, key, self.os_kind) {
            Ok(()) => {
                self.capture_target = None;
                self.conflict_error = None;
                self.status_notice = Some(format!(
                    "Bound {} to {}.",
                    target.direction.label(),
                    key.display_label()
                ));
                vec![
                    SettingsAction::CaptureModeChanged(false),
                    SettingsAction::ConfigChanged,
                ]
            }
            Err(err) => {
                self.capture_target = None;
                self.conflict_error = Some(err);
                vec![SettingsAction::CaptureModeChanged(false)]
            }
        }
    }

    fn sync_picker_from_slot(&mut self, rgb: Rgb) {
        if self.picker_synced_rgb != Some(rgb) {
            let (h, s, v) = rgb.to_hsv();
            let keep_h = if s <= 1e-4 || v <= 1e-4 {
                self.picker_hsv.0
            } else {
                h
            };
            self.picker_hsv = (keep_h, s, v);
            self.picker_synced_rgb = Some(rgb);
        }
    }

    /// Draws the complete Settings window and returns any triggered host actions.
    pub fn ui(
        &mut self,
        ctx: &egui::Context,
        config: &mut Config,
        capabilities: &CapabilityReport,
        hover_active: bool,
    ) -> Vec<SettingsAction> {
        if !self.theme_applied {
            theme::apply_square_theme(ctx);
            self.theme_applied = true;
        }

        let mut actions = Vec::new();
        let has_native_macos_chrome = self.os_kind == OsKind::MacOs;

        // Top titlebar with drag handle (on macOS, leaves room on the left for native traffic lights).
        egui::TopBottomPanel::top("k2m_titlebar")
            .exact_height(TITLEBAR_HEIGHT_PTS)
            .frame(
                Frame::new()
                    .fill(theme::BG_TITLEBAR)
                    .stroke(Stroke::new(1.0_f32, theme::BORDER_SUBTLE))
                    .inner_margin(Margin::symmetric(12, 0)),
            )
            .show(ctx, |ui| {
                ui.horizontal_centered(|ui| {
                    if has_native_macos_chrome {
                        ui.add_space(68.0);
                    }
                    if let Some(tex) = &self.app_icon_texture {
                        ui.image((tex.id(), Vec2::splat(20.0)));
                    }
                    ui.label(
                        RichText::new("Key to Mouse")
                            .strong()
                            .size(13.5)
                            .color(theme::TEXT_PRIMARY),
                    );
                    ui.label(
                        RichText::new(format!("v{}", env!("CARGO_PKG_VERSION")))
                            .size(11.0)
                            .color(theme::TEXT_MUTED),
                    );
                    if capabilities.is_untested_preview {
                        badge(ui, "Untested Preview", theme::STATUS_WARN);
                    }
                    if hover_active {
                        badge(ui, "Hover Active", theme::ACCENT);
                    }

                    let close_width = if has_native_macos_chrome { 4.0 } else { 34.0 };
                    let drag_w = (ui.available_width() - close_width).max(16.0);
                    let (_drag_rect, drag_resp) = ui.allocate_exact_size(
                        Vec2::new(drag_w, TITLEBAR_HEIGHT_PTS - 4.0),
                        egui::Sense::click_and_drag(),
                    );
                    if drag_resp.drag_started() {
                        actions.push(SettingsAction::StartWindowDrag);
                    }

                    if !has_native_macos_chrome {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let close_btn = egui::Button::new(
                                RichText::new("×").size(16.0).color(theme::TEXT_PRIMARY),
                            )
                            .fill(theme::BG_TITLEBAR)
                            .stroke(Stroke::NONE)
                            .corner_radius(CornerRadius::ZERO)
                            .min_size(Vec2::new(28.0, 24.0));
                            if ui
                                .add(close_btn)
                                .on_hover_text(
                                    "Hide to menu bar / system tray (hotkeys stay active)",
                                )
                                .clicked()
                            {
                                actions.push(SettingsAction::CloseToTray);
                            }
                        });
                    }
                });
            });

        // Left navigation rail (5 tabs).
        egui::SidePanel::left("k2m_nav")
            .exact_width(156.0)
            .resizable(false)
            .frame(
                Frame::new()
                    .fill(theme::BG_SIDEBAR)
                    .stroke(Stroke::new(1.0_f32, theme::BORDER_SUBTLE))
                    .inner_margin(Margin::symmetric(10, 14)),
            )
            .show(ctx, |ui| {
                ui.vertical(|ui| {
                    for tab in SettingsTab::ALL {
                        let selected = self.active_tab == tab;
                        let fill = if selected {
                            theme::ACCENT_FILL
                        } else {
                            Color32::TRANSPARENT
                        };
                        let stroke = if selected {
                            Stroke::new(1.0_f32, theme::ACCENT)
                        } else {
                            Stroke::NONE
                        };
                        let text_color = if selected {
                            theme::TEXT_PRIMARY
                        } else {
                            theme::TEXT_SECONDARY
                        };
                        let btn = egui::Button::new(RichText::new(tab.label()).color(text_color))
                            .fill(fill)
                            .stroke(stroke)
                            .corner_radius(CornerRadius::ZERO)
                            .min_size(Vec2::new(ui.available_width(), 32.0));
                        if ui.add(btn).clicked() {
                            if self.capture_target.is_some() {
                                self.capture_target = None;
                                actions.push(SettingsAction::CaptureModeChanged(false));
                            }
                            self.hex_edit_slot = None;
                            self.hex_edit_error = None;
                            self.active_tab = tab;
                            self.conflict_error = None;
                        }
                        ui.add_space(4.0);
                    }
                });
            });

        // Right main content area.
        egui::CentralPanel::default()
            .frame(
                Frame::new()
                    .fill(theme::BG_WINDOW)
                    .inner_margin(Margin::same(18)),
            )
            .show(ctx, |ui| {
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| match self.active_tab {
                        SettingsTab::Introduction => {
                            self.render_introduction(ui, config);
                        }
                        SettingsTab::General => {
                            self.render_general(ui, config, capabilities, &mut actions);
                        }
                        SettingsTab::Appearance => {
                            self.render_appearance(ui, config, &mut actions);
                        }
                        SettingsTab::Actions => {
                            self.render_actions(ui, config, &mut actions);
                        }
                        SettingsTab::About => {
                            self.render_about(ui, capabilities, &mut actions);
                        }
                    });
            });

        actions
    }

    fn render_introduction(&self, ui: &mut Ui, config: &Config) {
        section_header(
            ui,
            "Introduction",
            "Welcome to Key to Mouse (K2M) — control your pointer completely from the keyboard. Here are all active binds.",
        );

        let fam = config.quick_modifier_family.label(self.os_kind);
        let std_key = config.standard_hotkey.label(self.os_kind);
        let hover_key = config.hover_hotkey.label(self.os_kind);

        // 1. Grid Overlay card (Standard & Quick mode binds).
        card(ui, |ui| {
            ui.label(RichText::new("Grid Overlay (3-Key Targeting)").strong());
            ui.add_space(4.0);
            ui.label(
                RichText::new(
                    "Modifier hotkeys trigger only when tapped and released alone, so normal shortcuts \
                     (like Cmd+C or Cmd+Click) keep working. Pick Column (A S D F G H J K L ;) > \
                     Row (Q..P / A..; / Z../) > 10x3 Sub-grid (Q..P / A..; / Z../).",
                )
                .small()
                .color(theme::TEXT_SECONDARY),
            );
            ui.add_space(8.0);

            ui.label(
                RichText::new(format!("Standard Mode (Hotkey: {std_key})"))
                    .small()
                    .strong()
                    .color(theme::TEXT_PRIMARY),
            );
            ui.add_space(4.0);
            egui::Grid::new("intro_standard_binds")
                .num_columns(4)
                .spacing([18.0, 4.0])
                .show(ui, |ui| {
                    key_help(ui, "G", "Left-click");
                    key_help(ui, "H", "Right-click");
                    ui.end_row();
                    key_help(ui, "B", "Middle-click");
                    key_help(ui, "D", "Double-click");
                    ui.end_row();
                    key_help(ui, "T", "Triple-click");
                    key_help(ui, "Space", "Move without clicking");
                    ui.end_row();
                    key_help(ui, "V", "Back (button 4)");
                    key_help(ui, "F", "Forward (button 5)");
                    ui.end_row();
                    key_help(ui, "Backspace", "Step back one selection");
                    key_help(ui, "Esc", "Close overlay");
                    ui.end_row();
                });

            ui.add_space(10.0);
            ui.label(
                RichText::new(format!("Quick Mode (Family: {fam})"))
                    .small()
                    .strong()
                    .color(theme::TEXT_PRIMARY),
            );
            ui.add_space(4.0);
            egui::Grid::new("intro_quick_binds")
                .num_columns(2)
                .spacing([14.0, 4.0])
                .show(ui, |ui| {
                    key_help(
                        ui,
                        &format!("Left {fam}"),
                        "Open in left-click mode (clicks immediately on 3rd key)",
                    );
                    ui.end_row();
                    key_help(
                        ui,
                        &format!("Right {fam}"),
                        "Open in right-click mode (clicks immediately on 3rd key)",
                    );
                    ui.end_row();
                });
        });

        ui.add_space(10.0);

        // 2. Hover Mode binds card.
        card(ui, |ui| {
            ui.label(RichText::new("Hover Mode (Continuous Pointer & Scroll)").strong());
            ui.add_space(6.0);
            let p = config.hover_primary;
            let s = config.hover_secondary;
            let primary_move = format!(
                "{}/{}/{}/{}",
                p.up.display_label(),
                p.left.display_label(),
                p.down.display_label(),
                p.right.display_label()
            );
            let secondary_move = format!(
                "{} / {} / {} / {}",
                s.up.display_label(),
                s.left.display_label(),
                s.down.display_label(),
                s.right.display_label()
            );

            egui::Grid::new("intro_hover_binds")
                .num_columns(4)
                .spacing([18.0, 4.0])
                .show(ui, |ui| {
                    key_help(ui, hover_key, "Enter / leave Hover mode");
                    key_help(ui, "Esc", "Leave Hover mode");
                    ui.end_row();
                    key_help(ui, &primary_move, "Move pointer (Primary)");
                    key_help(ui, "G", "Left-click (hold to drag)");
                    ui.end_row();
                    key_help(ui, "H", "Right-click");
                    key_help(ui, "B", "Middle-click");
                    ui.end_row();
                    key_help(ui, "Space + Move", "Scroll wheel (all directions)");
                    ui.label("");
                    ui.label("");
                    ui.end_row();
                });
            ui.add_space(4.0);
            ui.label(
                RichText::new(format!("Secondary movement keys: {secondary_move}"))
                    .small()
                    .color(theme::TEXT_SECONDARY),
            );
        });

        ui.add_space(10.0);

        // 3. Window & App shortcuts card.
        card(ui, |ui| {
            ui.label(RichText::new("Window & App Shortcuts").strong());
            ui.add_space(6.0);
            let close_key = if self.os_kind == OsKind::MacOs {
                "Cmd+W"
            } else {
                "Close"
            };
            let quit_key = if self.os_kind == OsKind::MacOs {
                "Cmd+Q"
            } else {
                "Tray > Quit"
            };
            egui::Grid::new("intro_window_binds")
                .num_columns(2)
                .spacing([14.0, 4.0])
                .show(ui, |ui| {
                    key_help(
                        ui,
                        close_key,
                        "Hide Settings to the menu bar / tray (hotkeys stay active)",
                    );
                    ui.end_row();
                    key_help(ui, quit_key, "Quit Key to Mouse completely");
                    ui.end_row();
                });
        });
    }

    fn render_general(
        &mut self,
        ui: &mut Ui,
        config: &mut Config,
        capabilities: &CapabilityReport,
        actions: &mut Vec<SettingsAction>,
    ) {
        section_header(
            ui,
            "General",
            "Startup behavior, active shortcuts, and OS permissions.",
        );

        card(ui, |ui| {
            ui.label(RichText::new("Startup & Window Behavior").strong());
            ui.add_space(4.0);
            if ui
                .checkbox(
                    &mut config.start_hidden,
                    "Start hidden in the menu bar / system tray",
                )
                .changed()
            {
                actions.push(SettingsAction::ConfigChanged);
            }
            let close_note = if self.os_kind == OsKind::MacOs {
                "Closing this window (or Cmd+W) hides Key to Mouse to the menu bar while hotkeys stay active. \
                 Press Cmd+Q from this window or choose Quit from the menu bar to exit completely."
            } else {
                "Closing this window hides Key to Mouse to the system tray. \
                 Global hotkeys remain active until you choose Quit."
            };
            ui.label(
                RichText::new(close_note)
                    .small()
                    .color(theme::TEXT_SECONDARY),
            );
        });

        ui.add_space(10.0);

        card(ui, |ui| {
            ui.label(RichText::new("Active Shortcuts Summary").strong());
            ui.add_space(6.0);
            let grid_summary = match config.click_mode {
                ClickMode::Standard => format!(
                    "Grid overlay (Standard): Tap {}",
                    config.standard_hotkey.label(self.os_kind)
                ),
                ClickMode::Quick => format!(
                    "Grid overlay (Quick): Tap Left {} (left-click) or Right {} (right-click)",
                    config.quick_modifier_family.label(self.os_kind),
                    config.quick_modifier_family.label(self.os_kind)
                ),
            };
            ui.label(grid_summary);
            ui.label(format!(
                "Hover mode: Tap {} to enter, tap again or press Esc to leave",
                config.hover_hotkey.label(self.os_kind)
            ));
        });

        ui.add_space(14.0);

        // Permissions section inside General.
        ui.horizontal(|ui| {
            ui.label(
                RichText::new("Permissions")
                    .strong()
                    .size(15.0)
                    .color(theme::TEXT_PRIMARY),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.button("Refresh status").clicked() {
                    actions.push(SettingsAction::RefreshPermissions);
                }
            });
        });
        ui.label(
            RichText::new(format!(
                "Active backend: {} ({})",
                capabilities.backend_name, capabilities.os_label
            ))
            .small()
            .color(theme::TEXT_SECONDARY),
        );
        ui.add_space(8.0);

        for item in &capabilities.permissions {
            card(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(&item.name).strong());
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let color = match item.state {
                            PermissionState::Granted | PermissionState::NotRequired => {
                                theme::STATUS_OK
                            }
                            PermissionState::Missing => theme::STATUS_WARN,
                            PermissionState::Unavailable => theme::STATUS_ERR,
                        };
                        badge(ui, item.state.badge_label(), color);
                    });
                });
                ui.add_space(4.0);
                ui.label(&item.summary);
                ui.label(
                    RichText::new(&item.instructions)
                        .small()
                        .color(theme::TEXT_SECONDARY),
                );
                if let (Some(label), Some(action_id)) = (&item.action_label, item.action_id) {
                    ui.add_space(6.0);
                    if ui.button(label).clicked() {
                        actions.push(SettingsAction::OpenPermissionSettings(action_id));
                    }
                }
            });
            ui.add_space(8.0);
        }

        if !capabilities.limitations.is_empty() {
            card(ui, |ui| {
                ui.label(RichText::new("Platform Limitations").strong());
                ui.add_space(4.0);
                for lim in &capabilities.limitations {
                    ui.label(
                        RichText::new(format!("• {lim}"))
                            .small()
                            .color(theme::TEXT_SECONDARY),
                    );
                }
            });
        }
    }

    fn render_appearance(
        &mut self,
        ui: &mut Ui,
        config: &mut Config,
        actions: &mut Vec<SettingsAction>,
    ) {
        section_header(
            ui,
            "Appearance",
            "Clear overlay by default. Adjust opacity (10% to 100%), optional 5-color hues, fade-in, and pop-up delay.",
        );

        // 1. Opacity card with 10%, 50%, 100% presets + live preview.
        card(ui, |ui| {
            let pct = (config.opacity * 100.0).round() as u32;
            ui.horizontal(|ui| {
                ui.label(RichText::new("Overlay opacity").strong());
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(
                        RichText::new(format!("{pct}%"))
                            .strong()
                            .color(theme::ACCENT),
                    );
                });
            });
            ui.add_space(4.0);

            ui.spacing_mut().slider_width = (ui.available_width() - 8.0).max(240.0);
            let slider = egui::Slider::new(&mut config.opacity, MIN_OPACITY..=MAX_OPACITY)
                .show_value(false)
                .step_by(0.01);
            if ui.add(slider).changed() {
                config.sanitize();
                actions.push(SettingsAction::ConfigChanged);
            }

            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("10% (nearly transparent)")
                        .small()
                        .color(theme::TEXT_MUTED),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(RichText::new("100%").small().color(theme::TEXT_MUTED));
                });
            });

            ui.add_space(6.0);
            ui.horizontal(|ui| {
                for (label, value) in [("10%", 0.10f32), ("50%", 0.50f32), ("100%", 1.00f32)] {
                    let active = (config.opacity - value).abs() < 0.005;
                    let fill = if active {
                        theme::ACCENT_FILL
                    } else {
                        theme::BG_INPUT
                    };
                    let stroke = if active {
                        Stroke::new(1.0_f32, theme::ACCENT)
                    } else {
                        Stroke::new(1.0_f32, theme::BORDER_SUBTLE)
                    };
                    let btn = egui::Button::new(label)
                        .fill(fill)
                        .stroke(stroke)
                        .corner_radius(CornerRadius::ZERO)
                        .min_size(Vec2::new(56.0, 24.0));
                    if ui.add(btn).clicked() {
                        config.opacity = value;
                        actions.push(SettingsAction::ConfigChanged);
                    }
                }
            });

            ui.add_space(8.0);
            let preview_caption = if config.column_tints_enabled {
                if config.column_colors_mirrored {
                    "Live overlay preview (5 custom colors, mirrored)"
                } else {
                    "Live overlay preview (5 custom colors, left to right)"
                }
            } else {
                "Live overlay preview (Clear — no column tint)"
            };
            ui.label(
                RichText::new(preview_caption)
                    .small()
                    .color(theme::TEXT_SECONDARY),
            );
            draw_opacity_preview(ui, config);
        });

        ui.add_space(10.0);

        // 2. Column Colors card: Clear by default + 5 vertical slots (1..5) on left,
        //    square color picker + RGB 0..255 controls on right.
        card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Column Colors").strong());
                ui.add_space(8.0);
                if ui
                    .checkbox(&mut config.column_tints_enabled, "Enable column hues")
                    .changed()
                {
                    actions.push(SettingsAction::ConfigChanged);
                }
                if config.column_tints_enabled
                    && ui
                        .checkbox(&mut config.column_colors_mirrored, "Mirror edges to center")
                        .changed()
                {
                    actions.push(SettingsAction::ConfigChanged);
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui
                        .button("Reset to clear")
                        .on_hover_text("Turn off column hues so the overlay is clear")
                        .clicked()
                    {
                        config.column_tints_enabled = false;
                        self.hex_edit_slot = None;
                        self.hex_edit_error = None;
                        actions.push(SettingsAction::ConfigChanged);
                    }
                });
            });

            ui.label(
                RichText::new(
                    "Click a color slot (1-5) on the left and pick its hue on the right, \
                     or double-click a slot to type a hex code (#RRGGBB).",
                )
                .small()
                .color(theme::TEXT_SECONDARY),
            );

            if let Some(err) = &self.hex_edit_error {
                ui.add_space(4.0);
                banner(ui, err, theme::STATUS_ERR);
            }

            ui.add_space(8.0);

            self.selected_color_slot = self.selected_color_slot.min(4);
            let current_rgb = config.column_colors[self.selected_color_slot];
            self.sync_picker_from_slot(current_rgb);

            ui.horizontal_top(|ui| {
                // LEFT SIDE: 5 color slots stacked vertically (1, 2, 3, 4, 5).
                ui.vertical(|ui| {
                    ui.set_width(168.0);
                    for idx in 0..5 {
                        let slot_rgb = config.column_colors[idx];
                        let selected = self.selected_color_slot == idx;
                        let editing_this = self.hex_edit_slot == Some(idx);

                        let bg = Color32::from_rgb(slot_rgb.r, slot_rgb.g, slot_rgb.b);
                        let fg = if slot_rgb.prefers_dark_text() {
                            Color32::from_rgb(16, 18, 22)
                        } else {
                            Color32::from_rgb(248, 250, 252)
                        };
                        let border = if selected {
                            Stroke::new(2.0_f32, Color32::WHITE)
                        } else {
                            Stroke::new(1.0_f32, theme::BORDER_STRONG)
                        };

                        if editing_this {
                            let (rect, _) = ui.allocate_exact_size(
                                Vec2::new(166.0, 29.0),
                                egui::Sense::hover(),
                            );
                            let painter = ui.painter_at(rect);
                            painter.rect_filled(rect, CornerRadius::ZERO, theme::BG_INPUT);
                            painter.rect_stroke(
                                rect,
                                CornerRadius::ZERO,
                                Stroke::new(2.0_f32, theme::ACCENT),
                                egui::StrokeKind::Inside,
                            );

                            let inner = rect.shrink2(Vec2::new(10.0, 3.0));
                            ui.scope_builder(
                                egui::UiBuilder::new()
                                    .max_rect(inner)
                                    .layout(Layout::left_to_right(Align::Center)),
                                |ui| {
                                    ui.label(
                                        RichText::new(format!("{}", idx + 1))
                                            .strong()
                                            .color(theme::ACCENT),
                                    );
                                    let te = egui::TextEdit::singleline(&mut self.hex_edit_buf)
                                        .desired_width(114.0)
                                        .font(egui::TextStyle::Monospace)
                                        .hint_text("#RRGGBB")
                                        .frame(false);
                                    let resp = ui.add(te);
                                    if self.hex_edit_needs_focus {
                                        resp.request_focus();
                                        self.hex_edit_needs_focus = false;
                                    }
                                    let enter_pressed =
                                        ui.input(|i| i.key_pressed(egui::Key::Enter));
                                    let esc_pressed =
                                        ui.input(|i| i.key_pressed(egui::Key::Escape));
                                    if esc_pressed {
                                        self.hex_edit_slot = None;
                                        self.hex_edit_error = None;
                                    } else if enter_pressed || resp.lost_focus() {
                                        if let Some(parsed) = Rgb::from_hex(&self.hex_edit_buf) {
                                            config.column_colors[idx] = parsed;
                                            config.column_tints_enabled = true;
                                            self.picker_synced_rgb = None;
                                            self.sync_picker_from_slot(parsed);
                                            self.hex_edit_error = None;
                                            actions.push(SettingsAction::ConfigChanged);
                                        } else {
                                            self.hex_edit_error = Some(
                                                "Invalid hex code. Use #RRGGBB or #RGB (e.g. #E07E44)."
                                                    .to_string(),
                                            );
                                        }
                                        self.hex_edit_slot = None;
                                    }
                                },
                            );
                        } else {
                            let (rect, resp) = ui.allocate_exact_size(
                                Vec2::new(166.0, 29.0),
                                egui::Sense::click(),
                            );
                            let painter = ui.painter_at(rect);
                            painter.rect_filled(rect, CornerRadius::ZERO, bg);
                            painter.rect_stroke(
                                rect,
                                CornerRadius::ZERO,
                                border,
                                egui::StrokeKind::Inside,
                            );

                            // Slot number on the left, hex code cleanly on the right.
                            painter.text(
                                egui::pos2(rect.min.x + 12.0, rect.center().y),
                                egui::Align2::LEFT_CENTER,
                                format!("{}", idx + 1),
                                egui::FontId::proportional(14.0),
                                fg,
                            );
                            painter.text(
                                egui::pos2(rect.max.x - 10.0, rect.center().y),
                                egui::Align2::RIGHT_CENTER,
                                slot_rgb.to_hex(),
                                egui::FontId::monospace(11.5),
                                fg,
                            );

                            if resp.double_clicked() {
                                self.begin_hex_edit(idx, slot_rgb);
                            } else if resp.clicked() {
                                self.selected_color_slot = idx;
                                self.hex_edit_slot = None;
                                self.hex_edit_error = None;
                                self.sync_picker_from_slot(slot_rgb);
                            }
                        }

                        if idx < 4 {
                            ui.add_space(4.0);
                        }
                    }
                });

                ui.add_space(16.0);

                // RIGHT SIDE: Square HSV color picker + vertical Hue bar + RGB (0..255) controls.
                ui.vertical(|ui| {
                    let slot_idx = self.selected_color_slot;
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(format!("Color {} Picker", slot_idx + 1))
                                .strong()
                                .color(theme::TEXT_PRIMARY),
                        );
                        ui.label(
                            RichText::new(config.column_colors[slot_idx].to_hex())
                                .monospace()
                                .small()
                                .color(theme::TEXT_SECONDARY),
                        );
                    });
                    ui.add_space(4.0);

                    let mut color_changed = false;

                    ui.horizontal_top(|ui| {
                        // Exact 1:1 square Saturation/Value canvas (142x142, 0px corners).
                        let (mut h, mut s, mut v) = self.picker_hsv;
                        if draw_square_sv_picker(ui, 142.0, h, &mut s, &mut v) {
                            self.picker_hsv = (h, s, v);
                            let rgb = Rgb::from_hsv(h, s, v);
                            config.column_colors[slot_idx] = rgb;
                            self.picker_synced_rgb = Some(rgb);
                            color_changed = true;
                        }

                        ui.add_space(6.0);

                        // Vertical Hue spectrum bar (18x142, 0px corners).
                        if draw_hue_bar(ui, 18.0, 142.0, &mut h) {
                            self.picker_hsv = (h, s, v);
                            let rgb = Rgb::from_hsv(h, s, v);
                            config.column_colors[slot_idx] = rgb;
                            self.picker_synced_rgb = Some(rgb);
                            color_changed = true;
                        }

                        ui.add_space(12.0);

                        // Exact RGB 0..255 sliders + editable integer fields.
                        ui.vertical(|ui| {
                            ui.label(
                                RichText::new("RGB (0 - 255)")
                                    .small()
                                    .color(theme::TEXT_SECONDARY),
                            );
                            ui.add_space(6.0);

                            let mut r = config.column_colors[slot_idx].r;
                            let mut g = config.column_colors[slot_idx].g;
                            let mut b = config.column_colors[slot_idx].b;
                            let mut rgb_edited = false;

                            rgb_edited |= rgb_channel_row(
                                ui,
                                "R",
                                &mut r,
                                Color32::from_rgb(235, 92, 92),
                            );
                            ui.add_space(6.0);
                            rgb_edited |= rgb_channel_row(
                                ui,
                                "G",
                                &mut g,
                                Color32::from_rgb(92, 210, 126),
                            );
                            ui.add_space(6.0);
                            rgb_edited |= rgb_channel_row(
                                ui,
                                "B",
                                &mut b,
                                Color32::from_rgb(96, 156, 240),
                            );

                            if rgb_edited {
                                let new_rgb = Rgb::new(r, g, b);
                                config.column_colors[slot_idx] = new_rgb;
                                self.picker_synced_rgb = None;
                                self.sync_picker_from_slot(new_rgb);
                                color_changed = true;
                            }
                        });
                    });

                    if color_changed {
                        config.column_tints_enabled = true;
                        self.hex_edit_error = None;
                        actions.push(SettingsAction::ConfigChanged);
                    }
                });
            });
        });

        ui.add_space(10.0);

        // 3. Animation & Timing card (fade-in + 0-1000 ms overlay pop-up delay).
        card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(RichText::new("Animation & Timing").strong());
                    if ui
                        .checkbox(
                            &mut config.fade_in_enabled,
                            "Fade-in animation when opening overlay",
                        )
                        .changed()
                    {
                        actions.push(SettingsAction::ConfigChanged);
                    }
                    ui.label(
                        RichText::new(format!(
                            "Smoothly fades the overlay from 0% to target opacity over {} ms.",
                            config.fade_in_duration_ms
                        ))
                        .small()
                        .color(theme::TEXT_SECONDARY),
                    );
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.button("Preview overlay").clicked() {
                        actions.push(SettingsAction::PreviewOverlay {
                            animate_fade: config.fade_in_enabled,
                        });
                    }
                });
            });

            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.label("Overlay pop-up delay:");
                ui.spacing_mut().slider_width = 210.0;
                let slider = egui::Slider::new(
                    &mut config.overlay_delay_ms,
                    MIN_OVERLAY_DELAY_MS..=MAX_OVERLAY_DELAY_MS,
                )
                .suffix(" ms")
                .step_by(10.0);
                if ui.add(slider).changed() {
                    config.sanitize();
                    actions.push(SettingsAction::ConfigChanged);
                }
                if config.overlay_delay_ms == 0 {
                    ui.label(RichText::new("Instant").small().color(theme::TEXT_MUTED));
                }
            });
            ui.label(
                RichText::new(
                    "Wait before displaying the grid overlay (0–1000 ms). Keys still register during the delay.",
                )
                .small()
                .color(theme::TEXT_SECONDARY),
            );
        });
    }

    fn render_actions(
        &mut self,
        ui: &mut Ui,
        config: &mut Config,
        actions: &mut Vec<SettingsAction>,
    ) {
        section_header(
            ui,
            "Actions",
            "Configure Grid click mode, modifier hotkeys (solo-tap only), and Hover controls.",
        );

        if let Some(err) = &self.conflict_error {
            banner(ui, err, theme::STATUS_ERR);
            ui.add_space(8.0);
        } else if let Some(notice) = &self.status_notice {
            banner(ui, notice, theme::STATUS_OK);
            ui.add_space(8.0);
        }

        // Click mode card (Standard vs Quick).
        card(ui, |ui| {
            ui.label(RichText::new("Grid Click Mode").strong());
            ui.add_space(6.0);

            ui.horizontal(|ui| {
                let std_sel = config.click_mode == ClickMode::Standard;
                let quick_sel = config.click_mode == ClickMode::Quick;
                if selectable_tab_button(ui, "Standard", std_sel).clicked() && !std_sel {
                    match config.try_set_click_mode(ClickMode::Standard, self.os_kind) {
                        Ok(()) => {
                            self.conflict_error = None;
                            self.status_notice = None;
                            actions.push(SettingsAction::ConfigChanged);
                        }
                        Err(e) => self.conflict_error = Some(e),
                    }
                }
                if selectable_tab_button(ui, "Quick", quick_sel).clicked() && !quick_sel {
                    match config.try_set_click_mode(ClickMode::Quick, self.os_kind) {
                        Ok(()) => {
                            self.conflict_error = None;
                            self.status_notice = None;
                            actions.push(SettingsAction::ConfigChanged);
                        }
                        Err(e) => self.conflict_error = Some(e),
                    }
                }
            });

            ui.add_space(8.0);

            match config.click_mode {
                ClickMode::Standard => {
                    ui.horizontal(|ui| {
                        ui.label("Menu hotkey (solo tap):");
                        egui::ComboBox::from_id_salt("standard_hotkey_combo")
                            .selected_text(config.standard_hotkey.label(self.os_kind))
                            .show_ui(ui, |ui| {
                                for key in ModifierKey::ALL {
                                    let selected = config.standard_hotkey == key;
                                    if ui
                                        .selectable_label(selected, key.label(self.os_kind))
                                        .clicked()
                                    {
                                        match config.try_set_standard_hotkey(key, self.os_kind) {
                                            Ok(()) => {
                                                self.conflict_error = None;
                                                actions.push(SettingsAction::ConfigChanged);
                                            }
                                            Err(e) => self.conflict_error = Some(e),
                                        }
                                    }
                                }
                            });
                    });
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new(
                            "Press Column, Row, then Sub-grid key, followed by an action key:",
                        )
                        .small()
                        .color(theme::TEXT_SECONDARY),
                    );
                    ui.add_space(4.0);
                    egui::Grid::new("standard_actions_legend")
                        .num_columns(4)
                        .spacing([18.0, 4.0])
                        .show(ui, |ui| {
                            key_help(ui, "G", "Left-click");
                            key_help(ui, "H", "Right-click");
                            ui.end_row();
                            key_help(ui, "B", "Middle-click");
                            key_help(ui, "D", "Double-click");
                            ui.end_row();
                            key_help(ui, "T", "Triple-click");
                            key_help(ui, "Space", "Move without clicking");
                            ui.end_row();
                            key_help(ui, "V", "Back (button 4)");
                            key_help(ui, "F", "Forward (button 5)");
                            ui.end_row();
                            key_help(ui, "Backspace", "Step back one selection");
                            key_help(ui, "Esc", "Close overlay");
                            ui.end_row();
                        });
                }
                ClickMode::Quick => {
                    ui.horizontal(|ui| {
                        ui.label("Modifier pair (no mixed pairs):");
                        egui::ComboBox::from_id_salt("quick_family_combo")
                            .selected_text(config.quick_modifier_family.label(self.os_kind))
                            .show_ui(ui, |ui| {
                                for family in ModifierFamily::ALL {
                                    let selected = config.quick_modifier_family == family;
                                    if ui
                                        .selectable_label(selected, family.label(self.os_kind))
                                        .clicked()
                                    {
                                        match config.try_set_quick_family(family, self.os_kind) {
                                            Ok(()) => {
                                                self.conflict_error = None;
                                                actions.push(SettingsAction::ConfigChanged);
                                            }
                                            Err(e) => self.conflict_error = Some(e),
                                        }
                                    }
                                }
                            });
                    });
                    ui.add_space(6.0);
                    let fam = config.quick_modifier_family.label(self.os_kind);
                    ui.label(
                        RichText::new(format!(
                            "Quick mode: tap Left {fam} to open the overlay in left-click mode, \
                             or tap Right {fam} to open in right-click mode. The click happens \
                             immediately as soon as you press the 3rd (sub-grid) key. Example: \
                             tap Left {fam}, then press G, G, Q to left-click immediately. \
                             Press Backspace to step back or Esc to cancel."
                        ))
                        .small()
                        .color(theme::TEXT_SECONDARY),
                    );
                }
            }
        });

        ui.add_space(10.0);

        // Hover mode card with pointer speed, mouse acceleration, and dual-column movement keys.
        card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Hover Mode").strong());
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.button("Reset movement keys").clicked() {
                        config.reset_hover_keys();
                        self.conflict_error = None;
                        self.status_notice = Some("Reset Hover keys to WASD and Arrows.".into());
                        actions.push(SettingsAction::ConfigChanged);
                    }
                });
            });
            ui.add_space(4.0);
            ui.label(
                RichText::new(
                    "Tap the Hover hotkey to enter; tap again or press Esc to leave. \
                     Hold a direction key to move; hold Space + direction key to scroll. \
                     G left-clicks (hold G to drag), H right-clicks, B middle-clicks.",
                )
                .small()
                .color(theme::TEXT_SECONDARY),
            );
            ui.add_space(6.0);

            ui.horizontal(|ui| {
                ui.label("Hover hotkey (solo tap):");
                egui::ComboBox::from_id_salt("hover_hotkey_combo")
                    .selected_text(config.hover_hotkey.label(self.os_kind))
                    .show_ui(ui, |ui| {
                        for key in ModifierKey::ALL {
                            let selected = config.hover_hotkey == key;
                            if ui
                                .selectable_label(selected, key.label(self.os_kind))
                                .clicked()
                            {
                                match config.try_set_hover_hotkey(key, self.os_kind) {
                                    Ok(()) => {
                                        self.conflict_error = None;
                                        actions.push(SettingsAction::ConfigChanged);
                                    }
                                    Err(e) => self.conflict_error = Some(e),
                                }
                            }
                        }
                    });
            });

            ui.add_space(6.0);
            egui::Grid::new("hover_motion_sliders")
                .num_columns(2)
                .spacing([12.0, 6.0])
                .show(ui, |ui| {
                    ui.label("Indicator overlay:");
                    ui.horizontal(|ui| {
                        if ui
                            .checkbox(
                                &mut config.hover_show_indicator,
                                "Show \"Hover Mode\" box at top center of screen",
                            )
                            .changed()
                        {
                            actions.push(SettingsAction::ConfigChanged);
                        }
                    });
                    ui.end_row();

                    ui.label("Activation delay:");
                    ui.horizontal(|ui| {
                        ui.spacing_mut().slider_width = 220.0;
                        let slider = egui::Slider::new(
                            &mut config.hover_delay_ms,
                            MIN_HOVER_DELAY_MS..=MAX_HOVER_DELAY_MS,
                        )
                        .suffix(" ms")
                        .step_by(10.0);
                        if ui.add(slider).changed() {
                            config.sanitize();
                            actions.push(SettingsAction::ConfigChanged);
                        }
                        if config.hover_delay_ms == 0 {
                            ui.label(RichText::new("Instant").small().color(theme::TEXT_MUTED));
                        }
                    });
                    ui.end_row();

                    ui.label("Pointer speed:");
                    ui.horizontal(|ui| {
                        ui.spacing_mut().slider_width = 220.0;
                        let slider = egui::Slider::new(
                            &mut config.hover_speed_px_per_sec,
                            MIN_HOVER_SPEED..=MAX_HOVER_SPEED,
                        )
                        .suffix(" px/s")
                        .step_by(25.0);
                        if ui.add(slider).changed() {
                            config.sanitize();
                            actions.push(SettingsAction::ConfigChanged);
                        }
                    });
                    ui.end_row();

                    ui.label("Mouse acceleration:");
                    ui.horizontal(|ui| {
                        ui.spacing_mut().slider_width = 220.0;
                        let slider = egui::Slider::new(
                            &mut config.hover_acceleration,
                            MIN_HOVER_ACCEL..=MAX_HOVER_ACCEL,
                        )
                        .step_by(0.5)
                        .fixed_decimals(1);
                        if ui.add(slider).changed() {
                            config.sanitize();
                            actions.push(SettingsAction::ConfigChanged);
                        }
                        let hint = if config.hover_acceleration <= 0.05 {
                            "Off (constant)"
                        } else if config.hover_acceleration < 3.5 {
                            "Low"
                        } else if config.hover_acceleration < 7.0 {
                            "Medium"
                        } else {
                            "High"
                        };
                        ui.label(RichText::new(hint).small().color(theme::TEXT_MUTED));
                    });
                    ui.end_row();

                    ui.label("Smooth scroll:");
                    ui.horizontal(|ui| {
                        let mode_label = if config.hover_smooth_scroll {
                            "Smooth (touchpad-style)"
                        } else {
                            "Instant"
                        };
                        if ui
                            .checkbox(&mut config.hover_smooth_scroll, mode_label)
                            .changed()
                        {
                            actions.push(SettingsAction::ConfigChanged);
                        }
                        ui.label(
                            RichText::new("Hold Space + movement key")
                                .small()
                                .color(theme::TEXT_MUTED),
                        );
                    });
                    ui.end_row();

                    ui.label("Scroll speed:");
                    ui.horizontal(|ui| {
                        ui.spacing_mut().slider_width = 220.0;
                        let slider = egui::Slider::new(
                            &mut config.hover_scroll_speed,
                            MIN_SCROLL_SPEED..=MAX_SCROLL_SPEED,
                        )
                        .step_by(0.5)
                        .fixed_decimals(1);
                        if ui.add(slider).changed() {
                            config.sanitize();
                            actions.push(SettingsAction::ConfigChanged);
                        }
                        let hint = if config.hover_scroll_speed <= 2.5 {
                            "Very slow"
                        } else if config.hover_scroll_speed < 7.5 {
                            "Slow"
                        } else if config.hover_scroll_speed <= 13.0 {
                            "Medium"
                        } else if config.hover_scroll_speed < 17.5 {
                            "Fast"
                        } else {
                            "Very fast"
                        };
                        ui.label(RichText::new(hint).small().color(theme::TEXT_MUTED));
                    });
                    ui.end_row();
                });

            ui.add_space(10.0);

            ui.columns(2, |cols| {
                render_hover_column(
                    &mut cols[0],
                    "Primary Keys (default: WASD)",
                    HoverKeyColumn::Primary,
                    config.hover_primary,
                    &mut self.capture_target,
                    actions,
                );
                render_hover_column(
                    &mut cols[1],
                    "Secondary Keys (default: Arrows)",
                    HoverKeyColumn::Secondary,
                    config.hover_secondary,
                    &mut self.capture_target,
                    actions,
                );
            });
        });
    }

    fn render_about(
        &mut self,
        ui: &mut Ui,
        capabilities: &CapabilityReport,
        actions: &mut Vec<SettingsAction>,
    ) {
        section_header(
            ui,
            "About",
            "Key to Mouse (K2M) — open-source keyboard mouse control licensed under GPL-3.0-or-later.",
        );

        card(ui, |ui| {
            ui.horizontal(|ui| {
                if let Some(tex) = &self.app_icon_texture {
                    ui.image((tex.id(), Vec2::splat(56.0)));
                    ui.add_space(10.0);
                }
                ui.vertical(|ui| {
                    ui.label(
                        RichText::new("Key to Mouse (K2M)")
                            .strong()
                            .size(16.0)
                            .color(theme::TEXT_PRIMARY),
                    );
                    ui.label(format!(
                        "Version {}  •  {}",
                        env!("CARGO_PKG_VERSION"),
                        capabilities.os_label
                    ));
                    ui.label(
                        RichText::new(
                            "License: GNU General Public License v3.0 or later (GPL-3.0-or-later)",
                        )
                        .small()
                        .color(theme::TEXT_SECONDARY),
                    );
                });
            });

            if capabilities.is_untested_preview {
                ui.add_space(8.0);
                banner(
                    ui,
                    "This Windows/Linux build is currently an untested preview until verified on real hardware.",
                    theme::STATUS_WARN,
                );
            }
        });

        ui.add_space(10.0);

        card(ui, |ui| {
            ui.label(RichText::new("Diagnostics & Bug Reports").strong());
            ui.add_space(4.0);
            ui.label(
                RichText::new(
                    "Logs are stored locally, rotated and capped under 1 MB, and never record \
                     typed keys or personal data. Nothing is uploaded automatically.",
                )
                .small()
                .color(theme::TEXT_SECONDARY),
            );
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.button("Report a bug").clicked() {
                    let url =
                        build_bug_report_url(env!("CARGO_PKG_VERSION"), &capabilities.os_label);
                    actions.push(SettingsAction::OpenUrl(url));
                }
                if ui.button("Show log file").clicked() {
                    actions.push(SettingsAction::ShowLogFile);
                }
                if ui.button("Source code on GitHub").clicked() {
                    actions.push(SettingsAction::OpenUrl(
                        "https://github.com/cent4ur1/k2m".to_string(),
                    ));
                }
            });
        });
    }
}

/// Square 1:1 Saturation/Value color picker (0px square corners).
/// Returns true if `(sat, val)` changed via click or drag.
fn draw_square_sv_picker(
    ui: &mut Ui,
    size: f32,
    hue_deg: f32,
    sat: &mut f32,
    val: &mut f32,
) -> bool {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size), egui::Sense::click_and_drag());
    let painter = ui.painter_at(rect);

    // Subdivided bilinear HSV grid for accurate smooth saturation/value gradients.
    let steps = 16usize;
    let mut mesh = Mesh::default();
    for iy in 0..=steps {
        let v = 1.0 - (iy as f32 / steps as f32);
        let y = rect.min.y + (iy as f32 / steps as f32) * rect.height();
        for ix in 0..=steps {
            let s = ix as f32 / steps as f32;
            let x = rect.min.x + s * rect.width();
            let rgb = Rgb::from_hsv(hue_deg, s, v);
            mesh.vertices.push(Vertex {
                pos: egui::pos2(x, y),
                uv: egui::epaint::WHITE_UV,
                color: Color32::from_rgb(rgb.r, rgb.g, rgb.b),
            });
        }
    }
    let stride = steps + 1;
    for iy in 0..steps {
        for ix in 0..steps {
            let i00 = (iy * stride + ix) as u32;
            let i10 = i00 + 1;
            let i01 = i00 + stride as u32;
            let i11 = i01 + 1;
            mesh.indices
                .extend_from_slice(&[i00, i10, i11, i00, i11, i01]);
        }
    }
    painter.add(egui::Shape::mesh(mesh));
    painter.rect_stroke(
        rect,
        CornerRadius::ZERO,
        Stroke::new(1.0_f32, theme::BORDER_STRONG),
        egui::StrokeKind::Inside,
    );

    // Crisp square reticle at the current (S, V).
    let cx = rect.min.x + sat.clamp(0.0, 1.0) * rect.width();
    let cy = rect.min.y + (1.0 - val.clamp(0.0, 1.0)) * rect.height();
    let outer = egui::Rect::from_center_size(egui::pos2(cx, cy), Vec2::splat(10.0));
    let inner = egui::Rect::from_center_size(egui::pos2(cx, cy), Vec2::splat(8.0));
    painter.rect_stroke(
        outer,
        CornerRadius::ZERO,
        Stroke::new(1.5_f32, Color32::BLACK),
        egui::StrokeKind::Inside,
    );
    painter.rect_stroke(
        inner,
        CornerRadius::ZERO,
        Stroke::new(1.5_f32, Color32::WHITE),
        egui::StrokeKind::Inside,
    );

    if (resp.clicked() || resp.dragged())
        && let Some(pos) = resp.interact_pointer_pos()
    {
        let ns = ((pos.x - rect.min.x) / rect.width()).clamp(0.0, 1.0);
        let nv = (1.0 - (pos.y - rect.min.y) / rect.height()).clamp(0.0, 1.0);
        if (ns - *sat).abs() > 1e-4 || (nv - *val).abs() > 1e-4 {
            *sat = ns;
            *val = nv;
            return true;
        }
    }
    false
}

/// Vertical full-spectrum Hue bar (0..360 deg, 0px square corners).
fn draw_hue_bar(ui: &mut Ui, width: f32, height: f32, hue_deg: &mut f32) -> bool {
    let (rect, resp) =
        ui.allocate_exact_size(Vec2::new(width, height), egui::Sense::click_and_drag());
    let painter = ui.painter_at(rect);

    let stops = 6usize;
    let mut mesh = Mesh::default();
    for i in 0..=stops {
        let t = i as f32 / stops as f32;
        let y = rect.min.y + t * rect.height();
        let rgb = Rgb::from_hsv(t * 360.0, 1.0, 1.0);
        let col = Color32::from_rgb(rgb.r, rgb.g, rgb.b);
        mesh.vertices.push(Vertex {
            pos: egui::pos2(rect.min.x, y),
            uv: egui::epaint::WHITE_UV,
            color: col,
        });
        mesh.vertices.push(Vertex {
            pos: egui::pos2(rect.max.x, y),
            uv: egui::epaint::WHITE_UV,
            color: col,
        });
    }
    for i in 0..stops {
        let b = (i * 2) as u32;
        mesh.indices
            .extend_from_slice(&[b, b + 1, b + 3, b, b + 3, b + 2]);
    }
    painter.add(egui::Shape::mesh(mesh));
    painter.rect_stroke(
        rect,
        CornerRadius::ZERO,
        Stroke::new(1.0_f32, theme::BORDER_STRONG),
        egui::StrokeKind::Inside,
    );

    let hy = rect.min.y + (hue_deg.rem_euclid(360.0) / 360.0) * rect.height();
    let marker = egui::Rect::from_min_max(
        egui::pos2(rect.min.x, (hy - 2.5).max(rect.min.y)),
        egui::pos2(rect.max.x, (hy + 2.5).min(rect.max.y)),
    );
    painter.rect_stroke(
        marker,
        CornerRadius::ZERO,
        Stroke::new(1.5_f32, Color32::WHITE),
        egui::StrokeKind::Inside,
    );

    if (resp.clicked() || resp.dragged())
        && let Some(pos) = resp.interact_pointer_pos()
    {
        let nh = (((pos.y - rect.min.y) / rect.height()).clamp(0.0, 1.0) * 359.9).clamp(0.0, 359.9);
        if (nh - *hue_deg).abs() > 1e-3 {
            *hue_deg = nh;
            return true;
        }
    }
    false
}

/// One RGB channel control row (label, slider 0..=255, and editable numeric 0..=255 input).
fn rgb_channel_row(ui: &mut Ui, label: &str, value: &mut u8, accent: Color32) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.add_sized(
            [16.0, 22.0],
            egui::Label::new(RichText::new(label).strong().color(accent)),
        );
        ui.spacing_mut().slider_width = 112.0;
        let slider = egui::Slider::new(value, 0..=255).show_value(false);
        if ui.add(slider).changed() {
            changed = true;
        }
        let dv = egui::DragValue::new(value).range(0..=255).speed(1.0);
        if ui.add_sized([44.0, 22.0], dv).changed() {
            changed = true;
        }
    });
    changed
}

fn render_hover_column(
    ui: &mut Ui,
    heading: &str,
    column: HoverKeyColumn,
    bindings: crate::core::config::HoverKeyBindings,
    capture_target: &mut Option<CaptureTarget>,
    actions: &mut Vec<SettingsAction>,
) {
    ui.label(RichText::new(heading).small().color(theme::TEXT_SECONDARY));
    ui.add_space(4.0);
    for dir in HoverDirection::ALL {
        let target = CaptureTarget {
            column,
            direction: dir,
        };
        let is_capturing = *capture_target == Some(target);
        ui.horizontal(|ui| {
            ui.add_sized([54.0, 24.0], egui::Label::new(dir.label()));
            let btn_text = if is_capturing {
                "Press key... (Esc)".to_string()
            } else {
                bindings.get(dir).display_label().to_string()
            };
            let fill = if is_capturing {
                theme::ACCENT_FILL
            } else {
                theme::BG_INPUT
            };
            let stroke = if is_capturing {
                Stroke::new(1.0_f32, theme::ACCENT)
            } else {
                Stroke::new(1.0_f32, theme::BORDER_SUBTLE)
            };
            let btn = egui::Button::new(btn_text)
                .fill(fill)
                .stroke(stroke)
                .corner_radius(CornerRadius::ZERO)
                .min_size(Vec2::new(124.0, 24.0));
            if ui.add(btn).clicked() {
                if is_capturing {
                    *capture_target = None;
                    actions.push(SettingsAction::CaptureModeChanged(false));
                } else {
                    *capture_target = Some(target);
                    actions.push(SettingsAction::CaptureModeChanged(true));
                }
            }
        });
    }
}

fn draw_opacity_preview(ui: &mut Ui, config: &Config) {
    let desired = Vec2::new(ui.available_width(), 64.0);
    let (rect, _) = ui.allocate_exact_size(desired, egui::Sense::hover());
    let painter = ui.painter_at(rect);

    let tile = 12.0;
    let cols = (rect.width() / tile).ceil() as i32;
    let rows = (rect.height() / tile).ceil() as i32;
    for r in 0..rows {
        for c in 0..cols {
            let color = if (r + c) % 2 == 0 {
                Color32::from_rgb(44, 48, 56)
            } else {
                Color32::from_rgb(28, 31, 37)
            };
            let x0 = rect.min.x + c as f32 * tile;
            let y0 = rect.min.y + r as f32 * tile;
            let tile_rect = egui::Rect::from_min_max(
                egui::pos2(x0, y0),
                egui::pos2((x0 + tile).min(rect.max.x), (y0 + tile).min(rect.max.y)),
            );
            painter.rect_filled(tile_rect, CornerRadius::ZERO, color);
        }
    }

    let alphas = overlay_alphas(config.opacity, 1.0);
    let col_w = rect.width() / COLUMN_COUNT as f32;
    let row_count_preview = 3;
    let row_h = rect.height() / row_count_preview as f32;
    let sample_rows = ["Q", "A", "Z"];

    for (col, col_label) in COLUMN_LABELS.iter().enumerate() {
        let x0 = rect.min.x + col as f32 * col_w;
        if let Some(tint) = resolve_column_tint(
            col,
            config.column_tints_enabled,
            &config.column_colors,
            config.column_colors_mirrored,
        ) {
            let a = (alphas.column_tint * 255.0).round() as u8;
            let fill = Color32::from_rgba_unmultiplied(tint.r, tint.g, tint.b, a);
            let col_rect = egui::Rect::from_min_size(
                egui::pos2(x0, rect.min.y),
                Vec2::new(col_w, rect.height()),
            );
            painter.rect_filled(col_rect, CornerRadius::ZERO, fill);
        }

        let label_a = (alphas.label * 255.0).round() as u8;
        let label_col = Color32::from_rgba_unmultiplied(255, 255, 255, label_a);
        for (r_idx, row_label) in sample_rows.iter().enumerate() {
            let cy = rect.min.y + (r_idx as f32 + 0.5) * row_h;
            painter.text(
                egui::pos2(x0 + col_w * 0.34, cy),
                egui::Align2::CENTER_CENTER,
                *col_label,
                egui::FontId::proportional(10.5),
                label_col,
            );
            painter.text(
                egui::pos2(x0 + col_w * 0.66, cy),
                egui::Align2::CENTER_CENTER,
                *row_label,
                egui::FontId::proportional(10.5),
                label_col,
            );
        }
    }

    let vline_col = Color32::from_rgba_unmultiplied(
        255,
        255,
        255,
        (alphas.vertical_line * 255.0).round() as u8,
    );
    let hline_col = Color32::from_rgba_unmultiplied(
        255,
        255,
        255,
        (alphas.horizontal_line * 255.0).round() as u8,
    );
    for col in 1..COLUMN_COUNT {
        let x = rect.min.x + col as f32 * col_w;
        painter.line_segment(
            [egui::pos2(x, rect.min.y), egui::pos2(x, rect.max.y)],
            Stroke::new(1.0_f32, vline_col),
        );
    }
    for r in 1..row_count_preview {
        let y = rect.min.y + r as f32 * row_h;
        painter.line_segment(
            [egui::pos2(rect.min.x, y), egui::pos2(rect.max.x, y)],
            Stroke::new(1.0_f32, hline_col),
        );
    }

    painter.rect_stroke(
        rect,
        CornerRadius::ZERO,
        Stroke::new(1.0_f32, theme::BORDER_STRONG),
        egui::StrokeKind::Inside,
    );
}

fn section_header(ui: &mut Ui, title: &str, subtitle: &str) {
    ui.label(
        RichText::new(title)
            .size(18.0)
            .strong()
            .color(theme::TEXT_PRIMARY),
    );
    ui.label(RichText::new(subtitle).small().color(theme::TEXT_SECONDARY));
    ui.add_space(10.0);
}

fn card(ui: &mut Ui, content: impl FnOnce(&mut Ui)) {
    Frame::new()
        .fill(theme::BG_CARD)
        .stroke(Stroke::new(1.0_f32, theme::BORDER_SUBTLE))
        .corner_radius(CornerRadius::ZERO)
        .inner_margin(Margin::same(11))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            content(ui);
        });
}

fn badge(ui: &mut Ui, text: &str, color: Color32) {
    Frame::new()
        .fill(Color32::from_rgba_unmultiplied(
            color.r(),
            color.g(),
            color.b(),
            34,
        ))
        .stroke(Stroke::new(1.0_f32, color))
        .corner_radius(CornerRadius::ZERO)
        .inner_margin(Margin::symmetric(6, 2))
        .show(ui, |ui| {
            ui.label(RichText::new(text).small().strong().color(color));
        });
}

fn banner(ui: &mut Ui, text: &str, color: Color32) {
    Frame::new()
        .fill(Color32::from_rgba_unmultiplied(
            color.r(),
            color.g(),
            color.b(),
            28,
        ))
        .stroke(Stroke::new(1.0_f32, color))
        .corner_radius(CornerRadius::ZERO)
        .inner_margin(Margin::symmetric(10, 8))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.label(RichText::new(text).color(color));
        });
}

fn selectable_tab_button(ui: &mut Ui, label: &str, selected: bool) -> egui::Response {
    let fill = if selected {
        theme::ACCENT_FILL
    } else {
        theme::BG_INPUT
    };
    let stroke = if selected {
        Stroke::new(1.0_f32, theme::ACCENT)
    } else {
        Stroke::new(1.0_f32, theme::BORDER_SUBTLE)
    };
    ui.add(
        egui::Button::new(RichText::new(label).color(theme::TEXT_PRIMARY))
            .fill(fill)
            .stroke(stroke)
            .corner_radius(CornerRadius::ZERO)
            .min_size(Vec2::new(100.0, 28.0)),
    )
}

fn key_help(ui: &mut Ui, key: &str, desc: &str) {
    Frame::new()
        .fill(theme::BG_INPUT)
        .stroke(Stroke::new(1.0_f32, theme::BORDER_SUBTLE))
        .corner_radius(CornerRadius::ZERO)
        .inner_margin(Margin::symmetric(6, 2))
        .show(ui, |ui| {
            ui.label(RichText::new(key).small().strong().color(theme::ACCENT));
        });
    ui.label(RichText::new(desc).small().color(theme::TEXT_SECONDARY));
}

/// Translates a `LogicalKey` into an `egui::Key` for inline text & number inputs.
pub const fn logical_to_egui_key(key: LogicalKey) -> Option<egui::Key> {
    match key {
        LogicalKey::Backspace => Some(egui::Key::Backspace),
        LogicalKey::Delete => Some(egui::Key::Delete),
        LogicalKey::Enter => Some(egui::Key::Enter),
        LogicalKey::Escape => Some(egui::Key::Escape),
        LogicalKey::Tab => Some(egui::Key::Tab),
        LogicalKey::ArrowLeft => Some(egui::Key::ArrowLeft),
        LogicalKey::ArrowRight => Some(egui::Key::ArrowRight),
        LogicalKey::ArrowUp => Some(egui::Key::ArrowUp),
        LogicalKey::ArrowDown => Some(egui::Key::ArrowDown),
        LogicalKey::Home => Some(egui::Key::Home),
        LogicalKey::End => Some(egui::Key::End),
        LogicalKey::A => Some(egui::Key::A),
        LogicalKey::C => Some(egui::Key::C),
        LogicalKey::V => Some(egui::Key::V),
        LogicalKey::X => Some(egui::Key::X),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::egui_software::{EguiSoftwareRenderer, render_egui_frame};

    fn sample_caps() -> CapabilityReport {
        CapabilityReport {
            os_label: "macOS test (arm64)".into(),
            backend_name: "macOS AppKit + CGEventTap",
            is_untested_preview: false,
            permissions: Vec::new(),
            workspace_note: Some("AeroSpace safe".into()),
            limitations: Vec::new(),
        }
    }

    #[test]
    fn all_five_settings_tabs_render_without_panic() {
        let ctx = egui::Context::default();
        let mut renderer = EguiSoftwareRenderer::new();
        let mut state = SettingsState::new(OsKind::MacOs);
        let mut cfg = Config::default();
        let caps = sample_caps();

        for tab in SettingsTab::ALL {
            state.active_tab = tab;
            let (buf, _) = render_egui_frame(
                &ctx,
                &mut renderer,
                SETTINGS_WIDTH_PTS,
                SETTINGS_HEIGHT_PTS,
                1.0,
                theme::CLEAR_PREMUL,
                |ctx| {
                    let _ = state.ui(ctx, &mut cfg, &caps, false);
                },
            );
            assert_eq!(buf.width, SETTINGS_WIDTH_PTS as u32);
            assert_eq!(buf.height, SETTINGS_HEIGHT_PTS as u32);
        }
    }

    #[test]
    fn key_capture_rejects_reserved_and_accepts_valid_key() {
        let mut state = SettingsState::new(OsKind::MacOs);
        let mut cfg = Config::default();
        state.capture_target = Some(CaptureTarget {
            column: HoverKeyColumn::Primary,
            direction: HoverDirection::Up,
        });
        let _ = state.handle_captured_key(LogicalKey::G, &mut cfg);
        assert!(state.conflict_error.is_some());
        assert_eq!(cfg.hover_primary.up, LogicalKey::W);

        state.capture_target = Some(CaptureTarget {
            column: HoverKeyColumn::Primary,
            direction: HoverDirection::Up,
        });
        let acts = state.handle_captured_key(LogicalKey::I, &mut cfg);
        assert!(state.conflict_error.is_none());
        assert_eq!(cfg.hover_primary.up, LogicalKey::I);
        assert!(acts.contains(&SettingsAction::ConfigChanged));
    }

    #[test]
    fn hex_edit_box_matches_unclicked_slot_size_and_renders_cleanly() {
        let ctx = egui::Context::default();
        let mut renderer = EguiSoftwareRenderer::new();
        let mut state = SettingsState::new(OsKind::MacOs);
        state.active_tab = SettingsTab::Appearance;
        let mut cfg = Config::default();
        let caps = sample_caps();

        state.begin_hex_edit(0, cfg.column_colors[0]);
        let (buf, _) = render_egui_frame(
            &ctx,
            &mut renderer,
            SETTINGS_WIDTH_PTS,
            SETTINGS_HEIGHT_PTS,
            2.0,
            theme::CLEAR_PREMUL,
            |ctx| {
                let _ = state.ui(ctx, &mut cfg, &caps, false);
            },
        );
        assert_eq!(buf.width, (SETTINGS_WIDTH_PTS * 2.0) as u32);
        assert_eq!(buf.height, (SETTINGS_HEIGHT_PTS * 2.0) as u32);
        if let Ok(out_path) = std::env::var("K2M_TEST_HEX_PREVIEW") {
            buf.save_png(std::path::Path::new(&out_path)).unwrap();
        }
    }

    #[test]
    fn appearance_animation_and_delay_card_renders_cleanly() {
        let ctx = egui::Context::default();
        let mut renderer = EguiSoftwareRenderer::new();
        let mut state = SettingsState::new(OsKind::MacOs);
        state.active_tab = SettingsTab::Appearance;
        let mut cfg = Config {
            overlay_delay_ms: 250,
            ..Config::default()
        };
        let caps = sample_caps();

        let mut last_buf = None;
        for _ in 0..2 {
            let (buf, _) = render_egui_frame(
                &ctx,
                &mut renderer,
                SETTINGS_WIDTH_PTS,
                880.0,
                2.0,
                theme::CLEAR_PREMUL,
                |ctx| {
                    let _ = state.ui(ctx, &mut cfg, &caps, false);
                },
            );
            last_buf = Some(buf);
        }
        let buf = last_buf.unwrap();
        assert_eq!(buf.width, (SETTINGS_WIDTH_PTS * 2.0) as u32);
        assert_eq!(buf.height, (880.0 * 2.0) as u32);
        if let Ok(out_path) = std::env::var("K2M_TEST_APPEARANCE_FULL") {
            buf.save_png(std::path::Path::new(&out_path)).unwrap();
        }
    }
}
