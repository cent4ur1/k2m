//! K2M application: hosts the settings window and the deferred overlay
//! viewport, schedules config saves, and drives the screenshot test harness.

pub mod page;
pub mod settings;
pub mod widgets;

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use egui::{ViewportBuilder, ViewportCommand, ViewportId};

use crate::config::Config;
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
    pub tap_error: Option<String>,
    pub displays: Vec<DisplayInfo>,
    pub backend_supported: bool,
    pub overlay_open: bool,
    pub overlay_display: Option<String>,
    pub overlay_preview: bool,
    pub sequence: Sequence,
    pub last_action: Option<LastAction>,
}

/// Runs the app through every page and several overlay states, saving a PNG
/// for each, then closes the app. Enabled with `--screenshot <dir>` or the
/// `K2M_SHOT_DIR` environment variable.
struct ShotRunner {
    dir: PathBuf,
    step: usize,
    entered: bool,
    requested: bool,
    step_started: Instant,
    restore_sidebar: bool,
}

impl ShotRunner {
    fn advance(&mut self) {
        self.step += 1;
        self.entered = false;
        self.requested = false;
        self.step_started = Instant::now();
    }
}

pub struct K2mApp {
    pub(crate) shared: Shared,
    pub(crate) config: Config,
    pub(crate) page: Page,
    pub(crate) scroll: f32,
    pub(crate) max_scroll: f32,
    pub(crate) saved_at: Option<Instant>,
    pub(crate) save_error: Option<String>,
    save_due: Option<Instant>,
    last_refresh: Instant,
    shot: Option<ShotRunner>,
    overlay_capture: Arc<Mutex<Option<PathBuf>>>,
}

impl K2mApp {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        shared: Shared,
        config: Config,
        shot_dir: Option<PathBuf>,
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

        let shot = shot_dir.map(|dir| ShotRunner {
            dir,
            step: 0,
            entered: false,
            requested: false,
            step_started: Instant::now(),
            restore_sidebar: config.show_sidebar,
        });

        Self {
            shared,
            config,
            page: Page::General,
            scroll: 0.0,
            max_scroll: 0.0,
            saved_at: None,
            save_error: None,
            save_due: None,
            last_refresh: Instant::now(),
            shot,
            overlay_capture: Arc::new(Mutex::new(None)),
        }
    }

    /// True while the screenshot harness is running; settings are never
    /// persisted to disk in that mode.
    fn capturing(&self) -> bool {
        self.shot.is_some()
    }

    fn snapshot(&self) -> Snapshot {
        let state = self.shared.lock().unwrap();
        Snapshot {
            accessibility: state.status.accessibility,
            tap_installed: state.status.tap_installed,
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
    pub(crate) fn config_changed(&mut self, ctx: &egui::Context, immediate: bool) {
        self.config = self.config.clone().sanitized();
        let ctx_opt = {
            let mut state = self.shared.lock().unwrap();
            state.config = self.config.clone();
            if !state.config.enabled && state.overlay_is_open() {
                state.dismiss_overlay();
            }
            state.repaint_ctx()
        };
        if self.capturing() {
            self.save_due = None;
        } else if immediate {
            self.flush_save();
        } else {
            self.save_due = Some(Instant::now() + Duration::from_millis(300));
        }
        notify(&ctx_opt);
        ctx.request_repaint();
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
            } else {
                state.open_overlay_at(pointer, true);
            }
            state.repaint_ctx()
        };
        notify(&ctx_opt);
        ctx.request_repaint();
    }

    pub(crate) fn dismiss_overlay(&mut self) {
        let ctx_opt = {
            let mut state = self.shared.lock().unwrap();
            state.dismiss_overlay();
            state.repaint_ctx()
        };
        notify(&ctx_opt);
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
        let Some(mut runner) = self.shot.take() else {
            return;
        };
        let elapsed = runner.step_started.elapsed().as_secs_f32();
        let dir = runner.dir.clone();
        let mut finished = false;

        match runner.step {
            // Settings pages -------------------------------------------------
            0..=4 => {
                let page = Page::ALL[runner.step];
                if !runner.entered {
                    self.page = page;
                    self.scroll = 0.0;
                    runner.entered = true;
                }
                if !runner.requested && elapsed >= 0.55 {
                    runner.requested = true;
                    let path = dir.join(format!("settings-{}.png", page.slug()));
                    ctx.request_screenshot(move |image| save_png(&path, &image));
                    ctx.request_repaint();
                }
                if elapsed >= 0.9 {
                    runner.advance();
                }
            }
            // Overlay: empty grid ---------------------------------------------
            5 => {
                if !runner.entered {
                    let pointer = platform::pointer_location();
                    let ctx_opt = {
                        let mut state = self.shared.lock().unwrap();
                        state.config = self.config.clone();
                        state.open_overlay_at(pointer, false);
                        state.repaint_ctx()
                    };
                    notify(&ctx_opt);
                    ctx.request_repaint();
                    runner.entered = true;
                }
                if !runner.requested && elapsed >= 0.7 {
                    runner.requested = true;
                    *self.overlay_capture.lock().unwrap() = Some(dir.join("overlay-empty.png"));
                    notify(&Some(ctx.clone()));
                    ctx.request_repaint();
                }
                if elapsed >= 1.25 {
                    runner.advance();
                }
            }
            // Overlay: column chosen -------------------------------------------
            6 => {
                if !runner.entered {
                    self.set_sequence(Some(12), None, ctx);
                    runner.entered = true;
                }
                if !runner.requested && elapsed >= 0.4 {
                    runner.requested = true;
                    *self.overlay_capture.lock().unwrap() = Some(dir.join("overlay-column.png"));
                    notify(&Some(ctx.clone()));
                    ctx.request_repaint();
                }
                if elapsed >= 0.9 {
                    runner.advance();
                }
            }
            // Overlay: full coordinate selected ---------------------------------
            7 => {
                if !runner.entered {
                    self.set_sequence(Some(12), Some(0), ctx);
                    runner.entered = true;
                }
                if !runner.requested && elapsed >= 0.4 {
                    runner.requested = true;
                    *self.overlay_capture.lock().unwrap() = Some(dir.join("overlay-selected.png"));
                    notify(&Some(ctx.clone()));
                    ctx.request_repaint();
                }
                if elapsed >= 1.0 {
                    runner.advance();
                }
            }
            // Overlay: sidebar hidden, bottom-right cell ---------------------------
            8 => {
                if !runner.entered {
                    self.config.show_sidebar = false;
                    self.shared.lock().unwrap().config = self.config.clone();
                    self.set_sequence(Some(25), Some(25), ctx);
                    runner.entered = true;
                }
                if !runner.requested && elapsed >= 0.55 {
                    runner.requested = true;
                    *self.overlay_capture.lock().unwrap() = Some(dir.join("overlay-compact.png"));
                    notify(&Some(ctx.clone()));
                    ctx.request_repaint();
                }
                if elapsed >= 1.1 {
                    runner.advance();
                }
            }
            // Done: restore state, close the overlay, quit -------------------------
            _ => {
                if !runner.entered {
                    self.config.show_sidebar = runner.restore_sidebar;
                    let ctx_opt = {
                        let mut state = self.shared.lock().unwrap();
                        state.config = self.config.clone();
                        state.dismiss_overlay();
                        state.repaint_ctx()
                    };
                    notify(&ctx_opt);
                    ctx.request_repaint();
                    runner.entered = true;
                }
                if elapsed >= 0.45 {
                    finished = true;
                    ctx.send_viewport_cmd_to(ViewportId::ROOT, ViewportCommand::Close);
                }
            }
        }

        if !finished {
            self.shot = Some(runner);
        }
    }

    fn set_sequence(&mut self, column: Option<u8>, row: Option<u8>, ctx: &egui::Context) {
        let ctx_opt = {
            let mut state = self.shared.lock().unwrap();
            state.sequence.column = column;
            state.sequence.row = row;
            state.feedback = None;
            state.repaint_ctx()
        };
        notify(&ctx_opt);
        ctx.request_repaint();
    }
}

fn save_png(path: &std::path::Path, image: &egui::ColorImage) {
    let [w, h] = image.resolution();
    match image::save_buffer(
        path,
        image.as_raw(),
        w as u32,
        h as u32,
        image::ColorType::Rgba8,
    ) {
        Ok(()) => log::info!("K2M screenshot saved to {}", path.display()),
        Err(err) => log::error!("Could not save {}: {err}", path.display()),
    }
}

impl eframe::App for K2mApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let ctx = &ctx;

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
        let capture = self.overlay_capture.clone();
        let hotkey = self.config.hotkey;
        let session_for_view = session.clone();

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
                preview: session.preview,
                config,
                hotkey,
                sequence,
                feedback: feedback.clone(),
            };
            let animating = overlay::show(ui, &frame);
            let feedback_fresh = feedback.as_ref().is_some_and(|f| f.is_fresh());

            if let Some(path) = capture.lock().unwrap().take() {
                let callback = egui::ScreenshotCallback::new(move |image| save_png(&path, &image));
                ui.ctx()
                    .send_viewport_cmd(ViewportCommand::Screenshot(callback));
            }

            if animating || feedback_fresh {
                ui.ctx().request_repaint_after(Duration::from_millis(16));
            }
        });

        // AppKit window glue: raise the overlay above full-screen apps and keep
        // it click-through. Runs on the main thread, right where we are.
        platform::configure_overlay_window(visible, session.as_ref().map(|s| s.display.rect));

        // While the overlay is open, keep the grace period of its fade-in fed.
        if let Some(session) = &session {
            if session.opened_at.elapsed() < Duration::from_millis(260) {
                ctx.request_repaint_after(Duration::from_millis(16));
            }
        }
    }

    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        // Root window: opaque black beneath our painted background. Overlay
        // window (transparent): fully transparent except for the scrim.
        [0.0, 0.0, 0.0, 0.0]
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        if self.save_due.is_some() && !self.capturing() {
            self.flush_save();
        }
    }
}
