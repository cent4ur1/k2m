//! Square-cornered 5-tab Settings window UI (General, Appearance, Actions, Permissions, About).

use egui::{Align, Color32, CornerRadius, Frame, Layout, Margin, RichText, Stroke, Ui, Vec2};

use crate::core::config::{ClickMode, Config, HoverKeyColumn, MAX_HOVER_SPEED, MIN_HOVER_SPEED};
use crate::core::grid::{
    COLUMN_COUNT, COLUMN_LABELS, MAX_OPACITY, MIN_OPACITY, column_tint_rgb, overlay_alphas,
};
use crate::core::keys::{HoverDirection, LogicalKey, ModifierFamily, ModifierKey, OsKind};
use crate::core::logging::build_bug_report_url;
use crate::platform::{CapabilityReport, PermissionState};
use crate::ui::theme;

pub const SETTINGS_WIDTH_PTS: f32 = 800.0;
pub const SETTINGS_HEIGHT_PTS: f32 = 660.0;
pub const TITLEBAR_HEIGHT_PTS: f32 = 38.0;

/// The five Settings navigation sections.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsTab {
    General,
    Appearance,
    Actions,
    Permissions,
    About,
}

impl SettingsTab {
    pub const ALL: [Self; 5] = [
        Self::General,
        Self::Appearance,
        Self::Actions,
        Self::Permissions,
        Self::About,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::General => "General",
            Self::Appearance => "Appearance",
            Self::Actions => "Actions",
            Self::Permissions => "Permissions",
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
            active_tab: SettingsTab::General,
            capture_target: None,
            conflict_error: None,
            status_notice: None,
            os_kind,
            app_icon_texture: None,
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

    /// Draws the complete square-cornered Settings window and returns any triggered host actions.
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

        // Top square-cornered titlebar with drag handle and hide-to-tray close button.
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

                    // Middle drag area.
                    let close_width = 34.0;
                    let drag_w = (ui.available_width() - close_width).max(16.0);
                    let (drag_rect, drag_resp) = ui.allocate_exact_size(
                        Vec2::new(drag_w, TITLEBAR_HEIGHT_PTS - 4.0),
                        egui::Sense::click_and_drag(),
                    );
                    if drag_resp.drag_started() {
                        actions.push(SettingsAction::StartWindowDrag);
                    }
                    let _ = drag_rect;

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
                            .on_hover_text("Hide to menu bar / system tray (hotkeys stay active)")
                            .clicked()
                        {
                            actions.push(SettingsAction::CloseToTray);
                        }
                    });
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
                        SettingsTab::General => {
                            self.render_general(ui, config, capabilities, &mut actions);
                        }
                        SettingsTab::Appearance => {
                            self.render_appearance(ui, config, &mut actions);
                        }
                        SettingsTab::Actions => {
                            self.render_actions(ui, config, &mut actions);
                        }
                        SettingsTab::Permissions => {
                            self.render_permissions(ui, capabilities, &mut actions);
                        }
                        SettingsTab::About => {
                            self.render_about(ui, capabilities, &mut actions);
                        }
                    });
            });

        actions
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
            "Control the pointer from your keyboard using a 10x30 grid and smooth Hover mode.",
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
            ui.label(
                RichText::new(
                    "Closing this window hides Key to Mouse to the menu bar or system tray. \
                     Global hotkeys remain active until you choose Quit.",
                )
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
            ui.add_space(6.0);
            if ui.button("Preview overlay on active display").clicked() {
                actions.push(SettingsAction::PreviewOverlay {
                    animate_fade: config.fade_in_enabled,
                });
            }
        });

        if let Some(note) = &capabilities.workspace_note {
            ui.add_space(10.0);
            card(ui, |ui| {
                ui.label(RichText::new("Tiling Window Managers").strong());
                ui.add_space(4.0);
                ui.label(RichText::new(note).small().color(theme::TEXT_SECONDARY));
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
            "Adjust overlay opacity and fade-in animation. Corners are always square with no sidebar.",
        );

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
                    ui.label(RichText::new("96%").small().color(theme::TEXT_MUTED));
                });
            });

            ui.add_space(6.0);
            ui.horizontal(|ui| {
                for (label, value) in [("10%", 0.10f32), ("55%", 0.55f32), ("96%", 0.96f32)] {
                    if ui.button(label).clicked() {
                        config.opacity = value;
                        actions.push(SettingsAction::ConfigChanged);
                    }
                }
            });

            ui.add_space(10.0);
            ui.label(
                RichText::new("Live tint & opacity preview")
                    .small()
                    .color(theme::TEXT_SECONDARY),
            );
            draw_opacity_preview(ui, config.opacity);
        });

        ui.add_space(10.0);

        card(ui, |ui| {
            ui.label(RichText::new("Animation").strong());
            ui.add_space(4.0);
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
            ui.add_space(6.0);
            if ui.button("Preview overlay with fade-in").clicked() {
                actions.push(SettingsAction::PreviewOverlay {
                    animate_fade: config.fade_in_enabled,
                });
            }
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
                            key_help(ui, "D", "Double-click");
                            key_help(ui, "T", "Triple-click");
                            ui.end_row();
                            key_help(ui, "M", "Middle-click");
                            key_help(ui, "Space", "Move without clicking");
                            ui.end_row();
                            key_help(ui, "B", "Back (button 4)");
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

        // Hover mode card with two side-by-side movement key columns (WASD + Arrows).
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
                     Hold a direction key to move smoothly; release to stop. G left-clicks, H right-clicks.",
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
            ui.horizontal(|ui| {
                ui.label("Pointer speed:");
                ui.spacing_mut().slider_width = 210.0;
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

            ui.add_space(10.0);

            // Side-by-side two-column movement key bindings (WASD & Arrows).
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

    fn render_permissions(
        &mut self,
        ui: &mut Ui,
        capabilities: &CapabilityReport,
        actions: &mut Vec<SettingsAction>,
    ) {
        section_header(
            ui,
            "Permissions",
            "Key to Mouse needs OS permission to observe solo-tap hotkeys and move/click the pointer.",
        );

        ui.horizontal(|ui| {
            ui.label(
                RichText::new(format!(
                    "Active backend: {} ({})",
                    capabilities.backend_name, capabilities.os_label
                ))
                .small()
                .color(theme::TEXT_SECONDARY),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.button("Refresh status").clicked() {
                    actions.push(SettingsAction::RefreshPermissions);
                }
            });
        });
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

fn draw_opacity_preview(ui: &mut Ui, opacity: f32) {
    let desired = Vec2::new(ui.available_width(), 92.0);
    let (rect, _) = ui.allocate_exact_size(desired, egui::Sense::hover());
    let painter = ui.painter_at(rect);

    // Checkerboard / sample desktop backdrop so 10% transparency is unmistakably visible.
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

    // 10 mirrored tinted columns with thin white lines & sample labels at live opacity.
    let alphas = overlay_alphas(opacity, 1.0);
    let col_w = rect.width() / COLUMN_COUNT as f32;
    let row_count_preview = 3;
    let row_h = rect.height() / row_count_preview as f32;
    let sample_rows = ["Q", "A", "Z"];

    for (col, col_label) in COLUMN_LABELS.iter().enumerate() {
        let tint = column_tint_rgb(col);
        let a = (alphas.column_tint * 255.0).round() as u8;
        let fill = Color32::from_rgba_unmultiplied(tint.r, tint.g, tint.b, a);
        let x0 = rect.min.x + col as f32 * col_w;
        let col_rect =
            egui::Rect::from_min_size(egui::pos2(x0, rect.min.y), Vec2::new(col_w, rect.height()));
        painter.rect_filled(col_rect, CornerRadius::ZERO, fill);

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
    ui.add_space(12.0);
}

fn card(ui: &mut Ui, content: impl FnOnce(&mut Ui)) {
    Frame::new()
        .fill(theme::BG_CARD)
        .stroke(Stroke::new(1.0_f32, theme::BORDER_SUBTLE))
        .corner_radius(CornerRadius::ZERO)
        .inner_margin(Margin::same(14))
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
}
