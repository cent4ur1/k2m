//! K2M application: hosts the settings window and the deferred overlay
//! viewport, schedules config saves, and drives the screenshot test harness.

mod capture;
pub mod page;
pub mod settings;
pub mod widgets;

use capture::{
    CaptureState, CaptureTicket, DriverAction, PixelAcceptance, ShotSpec, ShotTarget, ViewSignature,
};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use egui::{ViewportBuilder, ViewportCommand, ViewportId};

use crate::config::Config;
use crate::hover::{HoverBindings, HoverDirection};
use crate::input::Sequence;
use crate::overlay::{self, OverlayFrame};
use crate::platform::{self, Shared};
use crate::state::{DisplayInfo, LastAction, notify, overlay_viewport_id};
use crate::theme;
use page::Page;

/// Read-only view of runtime state that the settings pages render.
#[derive(Debug, Clone)]
pub struct Snapshot {
    pub accessibility: bool,
    pub tap_installed: bool,
    pub input_paused: bool,
    pub tap_error: Option<String>,
    pub displays: Vec<DisplayInfo>,
    pub backend_supported: bool,
    pub overlay_open: bool,
    pub overlay_display: Option<String>,
    pub overlay_preview: bool,
    pub sequence: Sequence,
    pub last_action: Option<LastAction>,
}

pub struct K2mApp {
    pub(crate) shared: Shared,
    pub(crate) config: Config,
    /// The last configuration accepted and published to the input thread.
    pub(crate) last_valid_config: Config,
    /// Editable hover text, kept separate from the committed bindings so an
    /// incomplete or invalid draft stays in its field without reaching input.
    pub(crate) hover_binding_drafts: [String; 4],
    pub(crate) page: Page,
    pub(crate) scroll: f32,
    pub(crate) max_scroll: f32,
    pub(crate) saved_at: Option<Instant>,
    pub(crate) save_error: Option<String>,
    pub(crate) config_error: Option<String>,
    save_due: Option<Instant>,
    last_refresh: Instant,
    capture: Option<Arc<Mutex<CaptureState>>>,
}

impl K2mApp {
    fn capture_guard(capture: &Arc<Mutex<CaptureState>>) -> MutexGuard<'_, CaptureState> {
        capture.lock().unwrap_or_else(|err| {
            log::error!("K2M screenshot state was poisoned; recovering its retained state");
            err.into_inner()
        })
    }

    pub fn new(
        cc: &eframe::CreationContext<'_>,
        shared: Shared,
        config: Config,
        capture: Option<Arc<Mutex<CaptureState>>>,
    ) -> Self {
        theme::setup(&cc.egui_ctx);

        let displays = platform::refresh_displays();
        let trusted = platform::accessibility_trusted();
        {
            let mut state = shared.lock().unwrap();
            state.ctx = Some(cc.egui_ctx.clone());
            state.config = config.clone();
            if !displays.is_empty() {
                state.set_displays(displays);
            }
            state.status.accessibility = trusted;
        }

        Self {
            shared,
            last_valid_config: config.clone(),
            hover_binding_drafts: std::array::from_fn(|index| {
                config
                    .hover_bindings
                    .text(HoverDirection::ALL[index])
                    .to_owned()
            }),
            config,
            page: Page::General,
            scroll: 0.0,
            max_scroll: 0.0,
            saved_at: None,
            save_error: None,
            config_error: None,
            save_due: None,
            last_refresh: Instant::now(),
            capture,
        }
    }

    /// True while the screenshot harness is running; settings are never
    /// persisted to disk in that mode.
    fn capturing(&self) -> bool {
        self.capture.is_some()
    }

    fn snapshot(&self) -> Snapshot {
        let state = self.shared.lock().unwrap();
        Snapshot {
            accessibility: state.status.accessibility,
            tap_installed: state.status.tap_installed,
            input_paused: state.status.input_paused,
            tap_error: state.status.tap_error.clone(),
            displays: state.status.displays.clone(),
            backend_supported: state.status.backend_supported,
            overlay_open: state.overlay.is_some(),
            overlay_display: state.overlay.as_ref().map(|o| o.display.name.clone()),
            overlay_preview: state.overlay.as_ref().map(|o| o.preview).unwrap_or(false),
            sequence: state.sequence,
            last_action: state.status.last_action.clone(),
        }
    }

    /// Called by settings pages whenever the user edits a preference. Updates
    /// the shared state (so the input thread sees it immediately) and either
    /// saves now or schedules a debounced save.
    pub(crate) fn config_changed(&mut self, ctx: &egui::Context, immediate: bool) -> bool {
        if let Err(error) = self
            .config
            .validate_edit()
            .and_then(|()| self.validate_hover_drafts())
        {
            log::warn!("Refusing invalid settings edit: {error}");
            self.config = self.last_valid_config.clone();
            self.config_error = Some(error);
            ctx.request_repaint();
            return false;
        }
        self.config_error = None;
        let previous = self.last_valid_config.clone();
        self.last_valid_config = self.config.clone();
        let ctx_opt = {
            let mut state = self.shared.lock().unwrap();
            state.config = self.config.clone();
            if previous.enabled && !self.config.enabled && state.overlay_is_open() {
                state.dismiss_overlay();
            }
            // Every accepted edit, including a preview/disable while already
            // paused, is a new input generation. Native consumers discard
            // held-motion and button-pairing state on the next event/tick.
            state.revoke_input();
            state.repaint_ctx()
        };
        if !self.capturing() {
            // The screenshot harness must never write preferences. Keep any
            // already-pending save intact instead of silently discarding it;
            // ordinary settings edits cannot run during capture.
            if immediate {
                self.flush_save();
            } else {
                self.save_due = Some(Instant::now() + Duration::from_millis(300));
            }
        }
        notify(&ctx_opt);
        ctx.request_repaint();
        true
    }

    /// Check the text currently visible in Settings, not just the last
    /// accepted bindings. This keeps an unrelated control from accepting an
    /// edit or clearing the validation error while a draft is still invalid.
    pub(crate) fn validate_hover_drafts(&self) -> Result<(), String> {
        HoverBindings {
            up: self.hover_binding_drafts[0].clone(),
            left: self.hover_binding_drafts[1].clone(),
            down: self.hover_binding_drafts[2].clone(),
            right: self.hover_binding_drafts[3].clone(),
        }
        .validate_all()
    }

    fn flush_save(&mut self) {
        self.save_due = None;
        match self.config.save() {
            Ok(()) => {
                self.saved_at = Some(Instant::now());
                self.save_error = None;
            }
            Err(err) => {
                log::error!("Could not save K2M settings: {err}");
                self.save_error = Some(err);
            }
        }
    }

    /// Open or close the preview overlay button on the General page.
    pub(crate) fn toggle_preview_overlay(&mut self, ctx: &egui::Context) {
        let pointer = platform::pointer_location();
        let ctx_opt = {
            let mut state = self.shared.lock().unwrap();
            if state.overlay_is_open() {
                state.dismiss_overlay();
            } else if state.config.enabled {
                state.open_overlay_at(pointer, true);
            }
            state.repaint_ctx()
        };
        notify(&ctx_opt);
        ctx.request_repaint();
    }

    /// Re-read Accessibility trust and the display list right now.
    pub(crate) fn recheck(&mut self, ctx: &egui::Context) {
        let displays = platform::refresh_displays();
        let trusted = platform::accessibility_trusted();
        let ctx_opt = {
            let mut state = self.shared.lock().unwrap();
            if !displays.is_empty() {
                state.set_displays(displays);
            }
            state.status.accessibility = trusted;
            state.repaint_ctx()
        };
        notify(&ctx_opt);
        ctx.request_repaint();
    }

    fn refresh_status(&mut self, ctx: &egui::Context) {
        if self.last_refresh.elapsed() < Duration::from_millis(1200) {
            return;
        }
        self.last_refresh = Instant::now();
        let displays = platform::refresh_displays();
        let trusted = platform::accessibility_trusted();
        let ctx_opt = {
            let mut state = self.shared.lock().unwrap();
            let mut changed = false;
            if !displays.is_empty() {
                changed |= state.set_displays(displays);
            }
            if state.status.accessibility != trusted {
                state.status.accessibility = trusted;
                changed = true;
            }
            if changed { state.repaint_ctx() } else { None }
        };
        if ctx_opt.is_some() {
            notify(&ctx_opt);
        } else {
            let _ = ctx;
        }
    }

    fn overlay_builder(
        visible: bool,
        display: &crate::grid::DisplayRect,
        title: &str,
    ) -> ViewportBuilder {
        ViewportBuilder::default()
            .with_title(title)
            .with_app_id("k2m-overlay")
            .with_decorations(false)
            .with_transparent(true)
            .with_resizable(false)
            .with_visible(visible)
            .with_active(false)
            .with_always_on_top()
            .with_mouse_passthrough(true)
            .with_has_shadow(false)
            .with_taskbar(false)
            .with_position([display.x as f32, display.y as f32])
            .with_inner_size([display.width as f32, display.height as f32])
    }

    fn drive_shots(&mut self, ctx: &egui::Context) {
        let Some(capture) = self.capture.clone() else {
            return;
        };
        let action = Self::capture_guard(&capture).poll(Instant::now());
        match action {
            DriverAction::None => {}
            DriverAction::Begin(spec) => {
                log::info!("K2M screenshot target: {}", spec.name());
                self.prepare_shot(&spec, ctx);
            }
            DriverAction::Close => {
                self.close_after_shots(ctx, &capture);
                return;
            }
        }
        // Saving is synchronous with respect to egui: encode without locks,
        // then make the result a state transition before requesting more work.
        let Some(frame) = Self::capture_guard(&capture).take_delivery() else {
            self.schedule_capture_paint(ctx, &capture);
            return;
        };
        let result = capture::save_verified_png(&frame.path, &frame.image, frame.expected_pixels);
        if let Err(err) = &result {
            log::error!("K2M screenshot failed: {err}");
        }
        let action = {
            let mut state = Self::capture_guard(&capture);
            state.complete_delivery(frame.token, result, Instant::now());
            state.poll(Instant::now())
        };
        match action {
            DriverAction::None => {}
            DriverAction::Begin(spec) => self.prepare_shot(&spec, ctx),
            DriverAction::Close => {
                self.close_after_shots(ctx, &capture);
                return;
            }
        }
        self.schedule_capture_paint(ctx, &capture);
    }

    fn close_after_shots(&mut self, ctx: &egui::Context, capture: &Arc<Mutex<CaptureState>>) {
        // Screenshot opacity is a transient preview. Never route it through
        // the accepted configuration or its last-valid snapshot.
        let mut preview_config = self.config.clone();
        preview_config.scrim_opacity = Self::capture_guard(capture).restore_opacity();
        let ctx_opt = {
            let mut state = self.shared.lock().unwrap_or_else(|err| err.into_inner());
            state.config = preview_config;
            state.dismiss_overlay();
            state.repaint_ctx()
        };
        notify(&ctx_opt);
        ctx.request_repaint();
        ctx.send_viewport_cmd_to(ViewportId::ROOT, ViewportCommand::Close);
    }

    fn schedule_capture_paint(&self, ctx: &egui::Context, capture: &Arc<Mutex<CaptureState>>) {
        if let Some(viewport) = Self::capture_guard(capture).pending_viewport() {
            // Poll deadlines and feed repaint requests while waiting for pixels.
            ctx.request_repaint_of(viewport);
            ctx.request_repaint_after(Duration::from_millis(16));
        }
    }

    fn prepare_shot(&mut self, spec: &ShotSpec, ctx: &egui::Context) {
        match &spec.target {
            ShotTarget::Settings(page) => {
                self.page = *page;
                self.scroll = 0.0;
                {
                    let mut state = self.shared.lock().unwrap_or_else(|err| err.into_inner());
                    state.config = self.config.clone();
                    state.dismiss_overlay();
                }
                ctx.request_repaint();
            }
            ShotTarget::Overlay(shot) => {
                // Platform queries must not run under the shared-state lock.
                let pointer = platform::pointer_location();
                let ctx_opt = {
                    let mut state = self.shared.lock().unwrap_or_else(|err| err.into_inner());
                    let mut preview_config = self.config.clone();
                    preview_config.scrim_opacity = shot.opacity;
                    state.config = preview_config;
                    if state.overlay.is_none() {
                        state.open_overlay_at(pointer, false);
                    }
                    state.sequence.column = shot.column;
                    state.sequence.row = shot.row;
                    state.sequence.subcell = shot.subcell;
                    state.feedback = None;
                    state.repaint_ctx()
                };
                notify(&ctx_opt);
                ctx.request_repaint();
            }
        }
    }

    /// Observe geometry after this viewport actually painted. Matching two
    /// geometry samples after a settle interval is necessary, not sufficient,
    /// for a compositor-visible result: the returned PNG is still checked.
    pub(crate) fn observe_rendered(&self, ui: &egui::Ui, viewport: ViewportId) {
        let Some(capture) = &self.capture else { return };
        let signature = ui.input(|input| {
            let info = input.viewport();
            match (info.inner_rect, info.native_pixels_per_point) {
                (Some(rect), Some(ppp)) => {
                    ViewSignature::new(viewport, [rect.width(), rect.height()], ppp)
                }
                _ => None,
            }
        });
        let ticket = Self::capture_guard(capture).observe(signature, Instant::now());
        if let Some(ticket) = ticket {
            self.request_delivery(ui.ctx(), ticket);
        }
    }

    fn request_delivery(&self, ctx: &egui::Context, ticket: CaptureTicket) {
        let Some(capture) = &self.capture else { return };
        request_capture_delivery(ctx, capture, ticket);
    }
}

fn request_capture_delivery(
    ctx: &egui::Context,
    capture: &Arc<Mutex<CaptureState>>,
    ticket: CaptureTicket,
) {
    let token = ticket.token();
    let viewport = ticket.viewport();
    let wake = ctx.clone();
    let capture = capture.clone();
    let callback = egui::ScreenshotCallback::new(move |image| {
        let result = K2mApp::capture_guard(&capture).accept_pixels(token, &image);
        if result == PixelAcceptance::ProtocolError {
            wake.request_repaint();
        }
    });
    ctx.send_viewport_cmd_to(viewport, ViewportCommand::Screenshot(callback));
    ctx.request_repaint_of(viewport);
    ctx.request_repaint();
}

pub(crate) fn prepare_capture_directory(dir: &std::path::Path) -> Result<(), String> {
    capture::prepare_directory(dir)
}

pub(crate) fn new_capture(dir: &std::path::Path, restore_opacity: f32) -> CaptureState {
    CaptureState::new(dir, restore_opacity)
}

impl eframe::App for K2mApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let ctx = &ctx;

        #[cfg(target_os = "macos")]
        if platform::take_open_settings_request() {
            ctx.send_viewport_cmd(ViewportCommand::Visible(true));
            ctx.send_viewport_cmd(ViewportCommand::Focus);
        }
        if ctx.viewport_id() == ViewportId::ROOT && platform::take_quit_request() {
            self.flush_save();
            platform::shutdown();
            ctx.send_viewport_cmd(ViewportCommand::Close);
            return;
        }
        if ctx.viewport_id() == ViewportId::ROOT
            && ctx.input(|input| input.viewport().close_requested())
            && self.capture.is_none()
        {
            // The close button hides the settings window. Native input remains
            // alive and the status item is the way back to this window.
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            ctx.send_viewport_cmd(ViewportCommand::Visible(false));
        }

        // Keep the shared context fresh (the input thread notifies through it).
        {
            let mut state = self.shared.lock().unwrap();
            if state.ctx.is_none() {
                state.ctx = Some(ctx.clone());
            }
        }

        self.refresh_status(ctx);

        // Debounced settings save (slider drags etc.).
        if let Some(due) = self.save_due {
            let now = Instant::now();
            if now >= due {
                self.flush_save();
            } else {
                ctx.request_repaint_after(due.duration_since(now) + Duration::from_millis(4));
            }
        }
        // Let the "Saved" chip fade out on its own.
        if let Some(saved_at) = self.saved_at {
            let age = saved_at.elapsed();
            if age > Duration::from_secs(2) {
                self.saved_at = None;
            } else {
                ctx.request_repaint_after(Duration::from_millis(100));
            }
        }

        self.drive_shots(ctx);

        let snap = self.snapshot();

        settings::show(ui, self, &snap);

        // Only the root's own UI pass may observe the settings viewport.
        if ctx.viewport_id() == ViewportId::ROOT {
            self.observe_rendered(ui, ViewportId::ROOT);
        }

        // Overlay viewport ------------------------------------------------------
        let session = self.shared.lock().unwrap().overlay.clone();
        let visible = session.is_some();
        let hidden_display = snap
            .displays
            .iter()
            .find(|d| d.is_main)
            .or_else(|| snap.displays.first())
            .map(|d| d.rect)
            .unwrap_or_else(|| platform::primary_display_info().rect);
        let target = session
            .as_ref()
            .map(|s| s.display.rect)
            .unwrap_or(hidden_display);

        let builder = Self::overlay_builder(visible, &target, platform::OVERLAY_TITLE);
        let shared = self.shared.clone();
        let capture_handle = self.capture.clone();
        let session_for_view = session.clone();
        let alpha = session
            .as_ref()
            .map(|session| {
                let config = shared.lock().unwrap().config.clone();
                overlay::window_alpha(&config, session.opened_at, Instant::now())
            })
            .unwrap_or(1.0);

        ctx.show_viewport_deferred(overlay_viewport_id(), builder, move |ui, _class| {
            let Some(session) = &session_for_view else {
                return;
            };
            let (config, sequence, feedback) = {
                let state = shared.lock().unwrap();
                (state.config.clone(), state.sequence, state.feedback.clone())
            };
            let frame = OverlayFrame {
                display: session.display.rect,
                opened_at: session.opened_at,
                config,
                sequence,
            };
            let animating = overlay::show(ui, &frame);
            if let Some(capture) = &capture_handle {
                let signature = ui.input(|input| {
                    let info = input.viewport();
                    match (info.inner_rect, info.native_pixels_per_point) {
                        (Some(rect), Some(ppp)) => ViewSignature::new(
                            overlay_viewport_id(),
                            [rect.width(), rect.height()],
                            ppp,
                        ),
                        _ => None,
                    }
                });
                let ticket = K2mApp::capture_guard(capture).observe(signature, Instant::now());
                if let Some(ticket) = ticket {
                    request_capture_delivery(ui.ctx(), capture, ticket);
                }
            }
            let feedback_fresh = feedback.as_ref().is_some_and(|f| f.is_fresh());

            if animating || feedback_fresh {
                ui.ctx().request_repaint_after(Duration::from_millis(16));
            }
        });

        // AppKit window glue: raise the overlay above full-screen apps, keep it
        // click-through, and apply the whole-window fade during its entrance.
        // Backdrop opacity is already part of the painted egui frame.
        platform::configure_overlay_window(
            visible,
            session.as_ref().map(|s| s.display.rect),
            alpha,
        );

        // While the overlay is open, keep the grace period of its fade-in fed.
        let capture_running = self
            .capture
            .as_ref()
            .is_none_or(|capture| Self::capture_guard(capture).outcome().is_none());
        if capture_running
            && let Some(session) = &session
            && session.opened_at.elapsed() < Duration::from_millis(260)
        {
            ctx.request_repaint_after(Duration::from_millis(16));
        }
    }

    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        // Root window: opaque black beneath our painted background. Overlay
        // window (transparent): fully transparent except for the backdrop
        // and the grid painted over it.
        [0.0, 0.0, 0.0, 0.0]
    }

    fn on_exit(&mut self) {
        if let Some(capture) = &self.capture {
            Self::capture_guard(capture).cancel_if_running();
        } else {
            // A native close bypasses the tray and may arrive outside the
            // debounce window. Persist the last accepted config either way.
            self.flush_save();
            platform::shutdown();
        }
    }
}
