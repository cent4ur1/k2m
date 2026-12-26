//! macOS platform backend implementing `PlatformBackend` using AppKit, CoreGraphics, and CGEventTap.

pub mod event_tap;
pub mod keymap;
pub mod mouse;
pub mod permissions;
pub mod windows;

use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;
use std::time::Instant;

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::{MainThreadMarker, msg_send};
use objc2_app_kit::{NSApplication, NSApplicationActivationPolicy, NSWindow};
use objc2_foundation::{NSPoint, NSRect, NSRunLoop, NSRunLoopCommonModes, NSSize, NSTimer};

use crate::core::config::Config;
use crate::core::grid::{Point, Rect, fade_in_factor};
use crate::core::keys::{LogicalKey, MouseAction, MouseButton, OsKind};
use crate::core::logging::{AppLogger, LogEvent};
use crate::core::state::{
    AppMode, EngineEffect, GridIntent, GridSession, InputEngine, KeyDisposition, ScrollPhase,
};
use crate::platform::macos::event_tap::{EventTapHandle, TapInput};
use crate::platform::macos::windows::{
    MenuBarTray, OverlayPanel, RgbaView, SettingsEventCallback, SettingsView, SettingsViewEvent,
    SettingsWindowDelegate, create_settings_window,
};
use crate::platform::{
    CapabilityReport, LaunchOptions, PlatformBackend, open_url_default, reveal_file_default,
};
use crate::render::canvas::RgbaBuffer;
use crate::render::egui_software::EguiSoftwareRenderer;
use crate::render::overlay::{
    OverlayRenderParams, hover_badge_rect, render_hover_badge, render_overlay,
};
use crate::ui::settings::{
    SETTINGS_HEIGHT_PTS, SETTINGS_WIDTH_PTS, SettingsAction, SettingsState, logical_to_egui_key,
};
use crate::ui::theme;

pub use permissions::macos_version_string;

struct FadeAnimation {
    started_at: Instant,
    duration_ms: u32,
}

/// Concrete macOS `PlatformBackend` managing the non-activating overlay panel and mouse synthesis.
pub struct MacOsBackend {
    mtm: MainThreadMarker,
    overlay_panel: Retained<OverlayPanel>,
    overlay_view: Retained<RgbaView>,
    hover_badge_panel: Retained<OverlayPanel>,
    hover_badge_view: Retained<RgbaView>,
    tray: Rc<RefCell<Option<MenuBarTray>>>,
    fade: Option<FadeAnimation>,
    overlay_visible: bool,
    hover_badge_visible: bool,
    hover_badge_display: Option<Rect>,
    last_session: Option<GridSession>,
    last_scale: f32,
}

impl MacOsBackend {
    fn new(mtm: MainThreadMarker, tray: Rc<RefCell<Option<MenuBarTray>>>) -> Self {
        let initial_frame = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(100.0, 100.0));
        let overlay_panel = OverlayPanel::new(mtm, initial_frame);
        let overlay_view = RgbaView::new(mtm, initial_frame);
        overlay_panel.setContentView(Some(&overlay_view));

        let hover_badge_panel = OverlayPanel::new(mtm, initial_frame);
        let hover_badge_view = RgbaView::new(mtm, initial_frame);
        hover_badge_panel.setContentView(Some(&hover_badge_view));

        Self {
            mtm,
            overlay_panel,
            overlay_view,
            hover_badge_panel,
            hover_badge_view,
            tray,
            fade: None,
            overlay_visible: false,
            hover_badge_visible: false,
            hover_badge_display: None,
            last_session: None,
            last_scale: 2.0,
        }
    }

    fn position_hover_badge(&mut self, force_render: bool) {
        let (visible_display, scale) = mouse::active_display_visible_under_pointer(self.mtm);
        if !force_render && self.hover_badge_display == Some(visible_display) {
            return;
        }
        let badge_rect = hover_badge_rect(visible_display);
        let ns_frame = mouse::cg_rect_to_ns_rect(badge_rect);
        self.hover_badge_panel.setFrame_display(ns_frame, false);
        self.hover_badge_view
            .setFrame(NSRect::new(NSPoint::new(0.0, 0.0), ns_frame.size));
        self.hover_badge_view.set_buffer(render_hover_badge(scale));
        self.hover_badge_panel.setAlphaValue(1.0);
        // Order front WITHOUT activating K2M so focus and AeroSpace workspaces never change.
        self.hover_badge_panel.orderFrontRegardless();
        self.hover_badge_visible = true;
        self.hover_badge_display = Some(visible_display);
    }

    fn update_hover_badge(&mut self, active: bool, show_enabled: bool) {
        if active && show_enabled {
            self.position_hover_badge(!self.hover_badge_visible);
        } else if self.hover_badge_visible {
            self.hover_badge_panel.orderOut(None);
            self.hover_badge_visible = false;
            self.hover_badge_display = None;
        }
    }

    fn sync_hover_badge_monitor(&mut self) {
        if self.hover_badge_visible {
            self.position_hover_badge(false);
        }
    }

    fn tick_fade(&mut self) {
        let Some(anim) = &self.fade else {
            return;
        };
        let elapsed_ms = anim.started_at.elapsed().as_secs_f32() * 1000.0;
        let factor = fade_in_factor(elapsed_ms, anim.duration_ms, true);
        self.overlay_panel.setAlphaValue(f64::from(factor));
        if factor >= 1.0 {
            self.fade = None;
        }
    }

    fn rerender_current_overlay(&mut self, config: &Config) {
        if !self.overlay_visible {
            return;
        }
        let Some(session) = self.last_session else {
            return;
        };
        let phys_w = (session.display.width * f64::from(self.last_scale))
            .round()
            .max(1.0) as u32;
        let phys_h = (session.display.height * f64::from(self.last_scale))
            .round()
            .max(1.0) as u32;
        let buf = render_overlay(OverlayRenderParams::from_session(
            &session,
            phys_w,
            phys_h,
            self.last_scale,
            config,
            1.0,
        ));
        self.overlay_view.set_buffer(buf);
    }
}

impl PlatformBackend for MacOsBackend {
    fn capabilities(&self) -> CapabilityReport {
        permissions::build_capability_report()
    }

    fn open_permission_settings(&self, action_id: &str) {
        permissions::open_permission_pane(action_id);
    }

    fn open_url(&self, url: &str) {
        open_url_default(url);
    }

    fn reveal_file(&self, path: &Path) {
        reveal_file_default(path);
    }

    fn active_display_under_pointer(&self) -> (Rect, f32) {
        mouse::active_display_under_pointer(self.mtm)
    }

    fn show_overlay(&mut self, session: GridSession, config: &Config, animate_fade: bool) {
        let (display, scale) = mouse::active_display_under_pointer(self.mtm);
        let session = GridSession { display, ..session };
        self.last_session = Some(session);
        self.last_scale = scale;

        let ns_frame = mouse::cg_rect_to_ns_rect(session.display);
        self.overlay_panel.setFrame_display(ns_frame, false);
        self.overlay_view
            .setFrame(NSRect::new(NSPoint::new(0.0, 0.0), ns_frame.size));

        let phys_w = (session.display.width * f64::from(scale)).round().max(1.0) as u32;
        let phys_h = (session.display.height * f64::from(scale)).round().max(1.0) as u32;
        let buf = render_overlay(OverlayRenderParams::from_session(
            &session, phys_w, phys_h, scale, config, 1.0,
        ));
        self.overlay_view.set_buffer(buf);

        if animate_fade && config.fade_in_enabled {
            self.overlay_panel.setAlphaValue(0.0);
            self.fade = Some(FadeAnimation {
                started_at: Instant::now(),
                duration_ms: config.fade_in_duration_ms,
            });
        } else {
            self.fade = None;
            self.overlay_panel.setAlphaValue(1.0);
        }

        // Order front WITHOUT activating K2M so focus and AeroSpace workspaces never change.
        self.overlay_panel.orderFrontRegardless();
        self.overlay_visible = true;
    }

    fn update_overlay(&mut self, session: GridSession, config: &Config) {
        self.last_session = Some(session);
        self.rerender_current_overlay(config);
    }

    fn hide_overlay(&mut self) {
        self.fade = None;
        self.overlay_visible = false;
        self.last_session = None;
        self.overlay_panel.orderOut(None);
    }

    fn move_pointer(&self, point: Point) {
        mouse::move_pointer(point);
    }

    fn move_pointer_relative(&self, dx: f64, dy: f64, dragging: bool) {
        mouse::move_pointer_relative(self.mtm, dx, dy, dragging);
    }

    fn set_mouse_button(&self, button: MouseButton, pressed: bool) {
        mouse::set_mouse_button(button, pressed);
    }

    fn scroll(&self, dx: i32, dy: i32, smooth: bool, phase: ScrollPhase) {
        mouse::scroll(dx, dy, smooth, phase);
    }

    fn perform_mouse_action(&self, action: MouseAction, point: Option<Point>) {
        mouse::perform_mouse_action(action, point);
    }

    fn set_hover_indicator(&mut self, active: bool, show_badge: bool) {
        if let Some(tray) = self.tray.borrow().as_ref() {
            tray.set_hover_active(self.mtm, active);
        }
        self.update_hover_badge(active, show_badge);
    }
}

struct RuntimeController {
    mtm: MainThreadMarker,
    started_at: Instant,
    config: Config,
    logger: AppLogger,
    engine: InputEngine,
    backend: MacOsBackend,
    settings_window: Option<Retained<NSWindow>>,
    _settings_delegate: Option<Retained<SettingsWindowDelegate>>,
    settings_view: Option<Retained<SettingsView>>,
    settings_state: SettingsState,
    egui_ctx: egui::Context,
    egui_renderer: EguiSoftwareRenderer,
    egui_events: Vec<egui::Event>,
    capabilities: CapabilityReport,
    event_tap: Option<EventTapHandle>,
    last_tick: Instant,
    last_perm_poll: Instant,
    settings_visible: bool,
}

impl RuntimeController {
    fn apply_effects(&mut self, effects: Vec<EngineEffect>) {
        for effect in effects {
            match effect {
                EngineEffect::ShowOverlay {
                    session,
                    animate_fade,
                } => {
                    self.backend
                        .show_overlay(session, &self.config, animate_fade);
                    self.logger.log(LogEvent::OverlayShown);
                }
                EngineEffect::UpdateOverlay { session } => {
                    self.backend.update_overlay(session, &self.config);
                }
                EngineEffect::HideOverlay => {
                    self.backend.hide_overlay();
                    self.logger.log(LogEvent::OverlayHidden);
                }
                EngineEffect::MovePointer { point } => {
                    self.backend.move_pointer(point);
                }
                EngineEffect::MovePointerRelative { dx, dy, dragging } => {
                    self.backend.move_pointer_relative(dx, dy, dragging);
                }
                EngineEffect::SetMouseButton { button, pressed } => {
                    self.backend.set_mouse_button(button, pressed);
                }
                EngineEffect::Scroll {
                    dx,
                    dy,
                    smooth,
                    phase,
                } => {
                    self.backend.scroll(dx, dy, smooth, phase);
                }
                EngineEffect::PerformAction { action, point } => {
                    self.backend.perform_mouse_action(action, point);
                }
                EngineEffect::HoverStateChanged { active } => {
                    self.backend
                        .set_hover_indicator(active, self.config.hover_show_indicator);
                    self.logger.log(LogEvent::ModeChanged {
                        mode: if active { "hover" } else { "idle" },
                    });
                    if self.settings_visible {
                        self.repaint_settings();
                    }
                }
            }
        }
    }

    fn handle_tap_input(&mut self, input: TapInput) -> KeyDisposition {
        match input {
            TapInput::Modifier {
                key,
                pressed,
                now_ms,
            } => {
                let (display, _) = self.backend.active_display_under_pointer();
                let effects =
                    self.engine
                        .on_modifier_event(key, pressed, now_ms, display, &self.config);
                self.apply_effects(effects);
                KeyDisposition::PassThrough
            }
            TapInput::Key { key, pressed } => {
                let (disposition, effects) = self.engine.on_key_event(key, pressed, &self.config);
                self.apply_effects(effects);
                disposition
            }
            TapInput::MouseButtonDown => {
                self.engine.on_mouse_button_down();
                KeyDisposition::PassThrough
            }
        }
    }

    fn show_settings(&mut self) {
        self.capabilities = self.backend.capabilities();
        let app = NSApplication::sharedApplication(self.mtm);
        // Switch to Regular policy while Settings is open so AeroSpace recognizes our
        // AXStandardWindow NSWindow and keeps it strictly on the workspace where it lives.
        app.setActivationPolicy(NSApplicationActivationPolicy::Regular);

        if let Some(win) = self.settings_window.clone() {
            if !self.settings_visible {
                let (display, _) = self.backend.active_display_under_pointer();
                let center_x = display.x + (display.width - f64::from(SETTINGS_WIDTH_PTS)) * 0.5;
                let center_y = display.y + (display.height - f64::from(SETTINGS_HEIGHT_PTS)) * 0.5;
                let cg_rect = Rect::new(
                    center_x,
                    center_y,
                    f64::from(SETTINGS_WIDTH_PTS),
                    f64::from(SETTINGS_HEIGHT_PTS),
                );
                let ns_frame = mouse::cg_rect_to_ns_rect(cg_rect);
                win.setFrame_display(ns_frame, false);
            }
            self.settings_visible = true;
            self.repaint_settings();
            win.makeKeyAndOrderFront(None);
            if let Some(view) = &self.settings_view {
                win.makeFirstResponder(Some(view));
            }
        }

        #[allow(deprecated)]
        app.activateIgnoringOtherApps(true);
        self.logger.log(LogEvent::SettingsOpened);
    }

    fn hide_settings(&mut self) {
        if self.settings_state.is_capturing() {
            self.settings_state.capture_target = None;
            let eff = self.engine.set_suspended_for_capture(false);
            self.apply_effects(eff);
        }
        self.settings_visible = false;
        if let Some(win) = &self.settings_window {
            win.orderOut(None);
        }
        // Return to Accessory policy when hidden to the menu bar so K2M stays out of Dock/AeroSpace.
        let app = NSApplication::sharedApplication(self.mtm);
        app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);
        self.logger.log(LogEvent::SettingsHidden);
    }

    fn quit_app(&mut self) {
        let eff = self.engine.cancel();
        self.apply_effects(eff);
        windows::terminate_app(self.mtm);
    }

    fn handle_settings_event(&mut self, event: SettingsViewEvent) {
        match event {
            SettingsViewEvent::PointerMoved { x, y } => {
                self.egui_events
                    .push(egui::Event::PointerMoved(egui::pos2(x, y)));
            }
            SettingsViewEvent::PointerButton {
                x,
                y,
                primary,
                pressed,
            } => {
                self.egui_events.push(egui::Event::PointerButton {
                    pos: egui::pos2(x, y),
                    button: if primary {
                        egui::PointerButton::Primary
                    } else {
                        egui::PointerButton::Secondary
                    },
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                });
            }
            SettingsViewEvent::Scroll { dx, dy } => {
                self.egui_events.push(egui::Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: egui::vec2(dx, dy),
                    modifiers: egui::Modifiers::NONE,
                });
            }
            SettingsViewEvent::KeyDown { key, text, command } => {
                if command && key == LogicalKey::Q {
                    self.quit_app();
                    return;
                }
                if self.settings_state.is_capturing() {
                    let actions = self
                        .settings_state
                        .handle_captured_key(key, &mut self.config);
                    self.process_settings_actions(actions);
                } else if command && key == LogicalKey::W {
                    self.hide_settings();
                    return;
                } else {
                    let modifiers = egui::Modifiers {
                        command,
                        mac_cmd: command,
                        ..Default::default()
                    };
                    if let Some(ekey) = logical_to_egui_key(key) {
                        self.egui_events.push(egui::Event::Key {
                            key: ekey,
                            physical_key: None,
                            pressed: true,
                            repeat: false,
                            modifiers,
                        });
                    }
                    if !command && let Some(chars) = text {
                        self.egui_events.push(egui::Event::Text(chars));
                    }
                }
            }
            SettingsViewEvent::WindowResized => {
                if self.settings_visible {
                    self.repaint_settings();
                }
                return;
            }
            SettingsViewEvent::WindowCloseRequested => {
                self.hide_settings();
                return;
            }
            SettingsViewEvent::QuitRequested => {
                self.quit_app();
                return;
            }
            SettingsViewEvent::DragRequested => {
                if let Some(view) = &self.settings_view {
                    view.begin_window_drag();
                }
                return;
            }
        }
        self.repaint_settings();
    }

    fn repaint_settings(&mut self) {
        let Some(win) = &self.settings_window else {
            return;
        };
        let scale = win.backingScaleFactor() as f32;
        let ppp = scale.max(1.0);
        // Use actual live content bounds so AeroSpace tiling / resizing reflows UI crisply.
        let (width_pts, height_pts) = self
            .settings_view
            .as_ref()
            .map(|v| {
                let b = v.bounds();
                (
                    (b.size.width as f32).max(320.0),
                    (b.size.height as f32).max(240.0),
                )
            })
            .unwrap_or((SETTINGS_WIDTH_PTS, SETTINGS_HEIGHT_PTS));

        let events = std::mem::take(&mut self.egui_events);
        let raw_input = egui::RawInput {
            time: Some(self.started_at.elapsed().as_secs_f64()),
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(width_pts, height_pts),
            )),
            events,
            ..Default::default()
        };

        let hover_active = matches!(self.engine.mode(), AppMode::Hover(_));
        let mut actions = Vec::new();
        self.egui_ctx.set_pixels_per_point(ppp);
        let full_output = self.egui_ctx.run(raw_input, |ctx| {
            actions =
                self.settings_state
                    .ui(ctx, &mut self.config, &self.capabilities, hover_active);
        });

        self.egui_renderer
            .update_textures(&full_output.textures_delta);
        let primitives = self.egui_ctx.tessellate(full_output.shapes, ppp);
        let phys_w = (width_pts * ppp).round().max(1.0) as u32;
        let phys_h = (height_pts * ppp).round().max(1.0) as u32;
        let mut buf = RgbaBuffer::new_transparent(phys_w, phys_h);
        self.egui_renderer
            .paint(&mut buf, ppp, &primitives, theme::CLEAR_PREMUL);
        self.egui_renderer
            .free_textures(&full_output.textures_delta);

        if let Some(view) = &self.settings_view {
            view.set_buffer(buf);
        }

        if !actions.is_empty() {
            self.process_settings_actions(actions);
        }
    }

    fn process_settings_actions(&mut self, actions: Vec<SettingsAction>) {
        let mut need_repaint = false;
        for action in actions {
            match action {
                SettingsAction::ConfigChanged => {
                    if self.config.save().is_ok() {
                        self.logger.log(LogEvent::ConfigSaved);
                    }
                    self.backend.rerender_current_overlay(&self.config);
                    let hover_active = matches!(self.engine.mode(), AppMode::Hover(_));
                    self.backend
                        .update_hover_badge(hover_active, self.config.hover_show_indicator);
                    need_repaint = true;
                }
                SettingsAction::CloseToTray => {
                    self.hide_settings();
                    return;
                }
                SettingsAction::StartWindowDrag => {
                    if let Some(view) = &self.settings_view {
                        view.begin_window_drag();
                    }
                }
                SettingsAction::PreviewOverlay { animate_fade } => {
                    let (display, _) = self.backend.active_display_under_pointer();
                    let intent = match self.config.click_mode {
                        crate::core::config::ClickMode::Standard => GridIntent::Standard,
                        crate::core::config::ClickMode::Quick => GridIntent::QuickLeft,
                    };
                    let mut cfg_preview = self.config.clone();
                    cfg_preview.fade_in_enabled = animate_fade;
                    let eff = self.engine.toggle_grid(intent, display, &cfg_preview);
                    self.apply_effects(eff);
                }
                SettingsAction::RefreshPermissions => {
                    self.capabilities = self.backend.capabilities();
                    need_repaint = true;
                }
                SettingsAction::OpenPermissionSettings(action_id) => {
                    self.backend.open_permission_settings(action_id);
                }
                SettingsAction::OpenUrl(url) => {
                    self.backend.open_url(&url);
                }
                SettingsAction::ShowLogFile => {
                    self.logger.ensure_exists();
                    self.backend.reveal_file(self.logger.path());
                }
                SettingsAction::CaptureModeChanged(capturing) => {
                    let eff = self.engine.set_suspended_for_capture(capturing);
                    self.apply_effects(eff);
                    need_repaint = true;
                }
            }
        }
        if need_repaint && self.settings_visible {
            self.repaint_settings();
        }
    }

    fn on_tick(&mut self) {
        let now = Instant::now();
        let dt = now.duration_since(self.last_tick).as_secs_f32();
        self.last_tick = now;

        // 1. Show delayed Grid overlay or activate delayed Hover mode once timers expire.
        if let Some(effect) = self.engine.tick_overlay_delay(dt) {
            self.apply_effects(vec![effect]);
        }
        if let Some(effect) = self.engine.tick_hover_delay(dt) {
            self.apply_effects(vec![effect]);
        }

        // 2. Advance overlay fade-in animation smoothly.
        self.backend.tick_fade();

        // 3. Advance smooth Hover movement & trackpad-style glide scrolling while keys are held.
        let hover_effects = self.engine.tick_hover(dt);
        if !hover_effects.is_empty() {
            self.apply_effects(hover_effects);
        }

        // 4. Keep the "Hover Mode" box on whichever display currently holds the cursor.
        self.backend.sync_hover_badge_monitor();
    }
}

/// Runs the native macOS AppKit application loop.
pub fn run(config: Config, logger: AppLogger, options: LaunchOptions) -> Result<(), String> {
    let mtm = MainThreadMarker::new().ok_or("macOS UI must run on the main thread")?;
    let app = NSApplication::sharedApplication(mtm);
    app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);
    windows::install_main_menu(mtm);

    logger.log(LogEvent::AppStarted {
        version: env!("CARGO_PKG_VERSION"),
        os: "macos",
        arch: std::env::consts::ARCH,
    });
    logger.log(LogEvent::BackendInitialized {
        backend: "macos_appkit_cgeventtap",
    });

    let tray_slot: Rc<RefCell<Option<MenuBarTray>>> = Rc::new(RefCell::new(None));
    let backend = MacOsBackend::new(mtm, Rc::clone(&tray_slot));
    let capabilities = backend.capabilities();

    let start_hidden = options.start_hidden_override.unwrap_or(config.start_hidden)
        && !options.open_settings_immediately;

    let controller = Rc::new(RefCell::new(RuntimeController {
        mtm,
        started_at: Instant::now(),
        config,
        logger,
        engine: InputEngine::new(),
        backend,
        settings_window: None,
        _settings_delegate: None,
        settings_view: None,
        settings_state: SettingsState::new(OsKind::MacOs),
        egui_ctx: egui::Context::default(),
        egui_renderer: EguiSoftwareRenderer::new(),
        egui_events: Vec::new(),
        capabilities,
        event_tap: None,
        last_tick: Instant::now(),
        last_perm_poll: Instant::now(),
        settings_visible: false,
    }));

    load_embedded_ui_icon(&controller);

    let init_frame = NSRect::new(
        NSPoint::new(200.0, 200.0),
        NSSize::new(
            f64::from(SETTINGS_WIDTH_PTS),
            f64::from(SETTINGS_HEIGHT_PTS),
        ),
    );

    let ctrl_for_events = Rc::clone(&controller);
    let event_cb: SettingsEventCallback = Rc::new(RefCell::new(Box::new(move |ev| {
        if let Ok(mut ctrl) = ctrl_for_events.try_borrow_mut() {
            ctrl.handle_settings_event(ev);
        }
    })));

    let delegate = SettingsWindowDelegate::new(mtm, Rc::clone(&event_cb));
    let settings_window = create_settings_window(mtm, init_frame, &delegate);
    let settings_view = SettingsView::new(
        mtm,
        NSRect::new(NSPoint::new(0.0, 0.0), init_frame.size),
        event_cb,
    );
    settings_window.setContentView(Some(&settings_view));

    {
        let mut ctrl = controller.borrow_mut();
        ctrl.settings_window = Some(settings_window);
        ctrl._settings_delegate = Some(delegate);
        ctrl.settings_view = Some(settings_view);
    }

    // Install menu bar tray ("Open settings" and "Quit").
    let ctrl_open = Rc::clone(&controller);
    let tray_icon_decoded = decode_tray_icon();
    let tray_icon_ref = tray_icon_decoded
        .as_ref()
        .map(|(w, h, data)| (*w, *h, data.as_slice()));
    let tray = MenuBarTray::new(
        mtm,
        tray_icon_ref,
        Box::new(move || {
            if let Ok(mut ctrl) = ctrl_open.try_borrow_mut() {
                ctrl.show_settings();
            }
        }),
        Box::new(move || {
            windows::terminate_app(mtm);
        }),
    );
    *tray_slot.borrow_mut() = Some(tray);

    // Install CGEventTap (auto-retries once Accessibility is granted).
    try_install_event_tap(&controller);

    // 120 Hz zero-tolerance timer on NSRunLoopCommonModes for butter-smooth glide scrolling,
    // Hover pointer movement, overlay fade-in, and permission polling.
    let ctrl_tick = Rc::clone(&controller);
    let timer_block = RcBlock::new(move |_timer: std::ptr::NonNull<NSTimer>| {
        let should_retry_tap = {
            let Ok(mut ctrl) = ctrl_tick.try_borrow_mut() else {
                return;
            };
            ctrl.on_tick();
            if ctrl.event_tap.is_none() && ctrl.last_perm_poll.elapsed().as_secs_f32() >= 1.0 {
                ctrl.last_perm_poll = Instant::now();
                permissions::is_accessibility_granted()
            } else {
                false
            }
        };
        if should_retry_tap {
            try_install_event_tap(&ctrl_tick);
            if let Ok(mut ctrl) = ctrl_tick.try_borrow_mut() {
                ctrl.capabilities = ctrl.backend.capabilities();
                if ctrl.settings_visible {
                    ctrl.repaint_settings();
                }
            }
        }
    });
    // SAFETY: Creating a repeating NSTimer and attaching it to the main run loop in CommonModes
    // with zero coalescing tolerance so smooth scrolling glides without frame stutter.
    let _timer: Retained<NSTimer> = unsafe {
        let timer: Retained<NSTimer> = msg_send![
            objc2::class!(NSTimer),
            timerWithTimeInterval: 1.0f64 / 120.0,
            repeats: true,
            block: &*timer_block
        ];
        timer.setTolerance(0.0);
        let run_loop = NSRunLoop::mainRunLoop();
        run_loop.addTimer_forMode(&timer, NSRunLoopCommonModes);
        timer
    };

    if !start_hidden {
        controller.borrow_mut().show_settings();
    }

    app.run();
    Ok(())
}

fn try_install_event_tap(controller: &Rc<RefCell<RuntimeController>>) {
    let ctrl_for_tap = Rc::clone(controller);
    let tap = EventTapHandle::install(Box::new(move |input| {
        if let Ok(mut ctrl) = ctrl_for_tap.try_borrow_mut() {
            ctrl.handle_tap_input(input)
        } else {
            KeyDisposition::PassThrough
        }
    }));
    let mut ctrl = controller.borrow_mut();
    let granted = tap.is_some();
    ctrl.event_tap = tap;
    ctrl.logger.log(LogEvent::PermissionStatus {
        name: "accessibility_event_tap",
        granted,
    });
}

fn load_embedded_ui_icon(controller: &Rc<RefCell<RuntimeController>>) {
    if let Some((w, h, rgba)) = crate::icons::decode_app_icon_128() {
        let mut ctrl = controller.borrow_mut();
        let ctx = ctrl.egui_ctx.clone();
        ctrl.settings_state
            .set_app_icon(&ctx, w as usize, h as usize, &rgba);
    }
}

fn decode_tray_icon() -> Option<(u32, u32, Vec<u8>)> {
    crate::icons::decode_tray_template()
}
