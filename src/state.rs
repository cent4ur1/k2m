//! Shared runtime state between the UI thread and the platform input backend.

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;

use egui::ViewportId;

use crate::action::Action;
use crate::config::Config;
use crate::grid::{DisplayRect, find_display};
use crate::input::Sequence;
use crate::platform;

// Serializes a native posting call with revoke_input. This is independent of
// SharedState so an action worker never makes a native call under that lock.
static ACTION_POST_GATE: std::sync::Mutex<()> = std::sync::Mutex::new(());
static POSTABLE_INPUT_EPOCH: AtomicU64 = AtomicU64::new(0);
#[cfg(test)]
static TEST_INPUT_EPOCH_GATE: std::sync::Mutex<()> = std::sync::Mutex::new(());

pub(crate) fn action_post_gate() -> std::sync::MutexGuard<'static, ()> {
    ACTION_POST_GATE
        .lock()
        .unwrap_or_else(|error| error.into_inner())
}

pub(crate) fn postable_input_epoch() -> u64 {
    POSTABLE_INPUT_EPOCH.load(Ordering::Acquire)
}

/// Tests that create independent shared states still share this process-wide
/// posting epoch. Serialize those tests and start each from the default epoch.
#[cfg(test)]
pub(crate) fn lock_test_input_epoch() -> std::sync::MutexGuard<'static, ()> {
    let guard = TEST_INPUT_EPOCH_GATE
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    POSTABLE_INPUT_EPOCH.store(0, Ordering::Release);
    guard
}

/// One physical display as reported by the platform layer.
#[derive(Debug, Clone, PartialEq)]
pub struct DisplayInfo {
    pub id: u32,
    pub name: String,
    /// Global bounds in CoreGraphics points (top-left origin).
    pub rect: DisplayRect,
    pub scale: f64,
    pub is_main: bool,
    pub is_builtin: bool,
}

impl DisplayInfo {
    pub fn resolution_label(&self) -> String {
        format!(
            "{} × {}",
            self.rect.width.round() as i64,
            self.rect.height.round() as i64
        )
    }
}

/// An open overlay, pinned to one display.
#[derive(Debug, Clone)]
pub struct OverlaySession {
    pub display: DisplayInfo,
    pub opened_at: Instant,
    /// True when opened from the "Open grid now" button rather than the hotkey.
    pub preview: bool,
}

/// Transient feedback for the shared input state.
#[allow(dead_code)]
#[derive(Debug, Clone)]
pub struct Feedback {
    pub message: String,
    pub created_at: Instant,
}

impl Feedback {
    pub fn is_fresh(&self) -> bool {
        self.created_at.elapsed().as_secs_f32() < 1.8
    }
}

/// The most recent successful action recorded by the native backend, surfaced
/// in the settings window so the user can see the hotkey pipeline working.
#[allow(dead_code)] // Read by the macOS backend; no actions are dispatched on stubs.
#[derive(Debug, Clone)]
pub struct LastAction {
    pub action: Action,
    pub coordinate: String,
    pub target: (f64, f64),
    pub display_name: String,
}

/// Live diagnostics shown on the General and Permissions settings pages.
#[derive(Debug, Clone)]
pub struct RuntimeStatus {
    pub accessibility: bool,
    pub tap_installed: bool,
    /// The event tap stopped after the system disabled it or trust was lost.
    /// The current runtime cannot reinstall it; a fresh process is required.
    pub input_paused: bool,
    pub tap_error: Option<String>,
    pub displays: Vec<DisplayInfo>,
    pub last_action: Option<LastAction>,
    pub backend_supported: bool,
}

impl Default for RuntimeStatus {
    fn default() -> Self {
        Self {
            accessibility: false,
            tap_installed: false,
            input_paused: false,
            tap_error: None,
            displays: Vec::new(),
            last_action: None,
            backend_supported: platform::BACKEND_SUPPORTED,
        }
    }
}

/// Everything shared behind one mutex. Callbacks lock this for as short as
/// possible and never call into egui while holding the lock.
pub struct SharedState {
    pub config: Config,
    pub overlay: Option<OverlaySession>,
    pub sequence: Sequence,
    pub feedback: Option<Feedback>,
    pub status: RuntimeStatus,
    pub ctx: Option<egui::Context>,
    /// The paired button that opened this grid in Quick mode, if any.
    pub quick_click: Option<crate::config::ClickButton>,
    /// Directional hover is independent from the coordinate overlay session.
    pub hover_active: bool,
    /// Monotonic revocation counter observed by native input workers. Local
    /// key/button chases and motion must not outlive a settings, permission,
    /// tap or shutdown boundary.
    pub input_epoch: u64,
}

impl SharedState {
    pub fn new(config: Config) -> Self {
        Self {
            config: config.sanitized(),
            overlay: None,
            sequence: Sequence::default(),
            feedback: None,
            status: RuntimeStatus::default(),
            ctx: None,
            quick_click: None,
            hover_active: false,
            input_epoch: 0,
        }
    }

    /// Clear coordinate input and any hint.
    pub fn reset_input(&mut self) {
        self.sequence.clear();
        self.feedback = None;
    }

    /// Open the overlay on the display that contains `pointer`, or on the
    /// primary display if the pointer is not over any known display.
    pub fn open_overlay_at(&mut self, pointer: Option<(f64, f64)>, preview: bool) -> bool {
        if !self.config.enabled {
            self.dismiss_overlay();
            return false;
        }
        self.revoke_input();
        let display = self.display_for_pointer(pointer);
        self.reset_input();
        self.overlay = Some(OverlaySession {
            display,
            opened_at: Instant::now(),
            preview,
        });
        true
    }

    /// Close the overlay without performing an action.
    pub fn dismiss_overlay(&mut self) {
        self.overlay = None;
        self.reset_input();
        self.revoke_input();
    }

    /// Close an overlay after its action was accepted by the posting queue.
    /// This is not a cancellation boundary: the accepted action keeps the
    /// epoch it was authorized under, and an outstanding Quick release must
    /// still be consumed rather than leaking through to the app underneath.
    pub fn finish_overlay_action(&mut self) {
        self.overlay = None;
        self.reset_input();
    }

    /// Revoke logical input ownership without changing the user's Hover
    /// preference. Native posting is serialized with the increment; an already
    /// posted HID event cannot be recalled. The tap individually cancels its
    /// gesture candidate and native motion, but retains physical holds so their
    /// late releases can never become fresh gestures.
    pub fn revoke_input(&mut self) {
        let _gate = action_post_gate();
        self.quick_click = None;
        self.hover_active = false;
        self.input_epoch = self.input_epoch.wrapping_add(1);
        POSTABLE_INPUT_EPOCH.store(self.input_epoch, Ordering::Release);
    }

    pub fn stop_hover(&mut self) {
        self.hover_active = false;
    }

    pub fn overlay_is_open(&self) -> bool {
        self.overlay.is_some()
    }

    /// Pick a display from the cached list, asking the backend for a fallback
    /// only when the cache has not been populated yet.
    pub fn display_for_pointer(&self, pointer: Option<(f64, f64)>) -> DisplayInfo {
        let displays = &self.status.displays;
        let index = find_display(
            displays,
            pointer,
            |display| display.rect,
            |display| display.is_main,
        );
        match index {
            Some(index) => displays[index].clone(),
            None => platform::primary_display_info(),
        }
    }

    /// Replace the cached display list, returning true when anything changed.
    pub fn set_displays(&mut self, displays: Vec<DisplayInfo>) -> bool {
        if self.status.displays == displays {
            return false;
        }
        self.status.displays = displays;
        true
    }

    /// Snapshot the context so callers can request a repaint after unlocking.
    pub fn repaint_ctx(&self) -> Option<egui::Context> {
        self.ctx.clone()
    }
}

/// Viewport id for the overlay window. Kept in one place so the input backend,
/// the settings UI and the app update loop all ask for the same viewport.
pub fn overlay_viewport_id() -> ViewportId {
    ViewportId::from_hash_of("k2m-overlay")
}

/// Ask egui to repaint the settings window and the overlay. Call this *after*
/// releasing the shared-state mutex.
pub fn notify(ctx: &Option<egui::Context>) {
    if let Some(ctx) = ctx {
        ctx.request_repaint_of(ViewportId::ROOT);
        ctx.request_repaint_of(overlay_viewport_id());
    }
}

/// Convenience: clone the context, drop the lock, then request repaints.
#[allow(dead_code)]
pub fn notify_after_unlock(ctx: Option<egui::Context>) {
    notify(&ctx);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_displays() -> Vec<DisplayInfo> {
        vec![
            DisplayInfo {
                id: 1,
                name: "Built-in".into(),
                rect: DisplayRect::new(0.0, 0.0, 1470.0, 956.0),
                scale: 2.0,
                is_main: true,
                is_builtin: true,
            },
            DisplayInfo {
                id: 2,
                name: "Desk monitor".into(),
                rect: DisplayRect::new(-1920.0, -124.0, 1920.0, 1080.0),
                scale: 1.0,
                is_main: false,
                is_builtin: false,
            },
        ]
    }

    #[test]
    fn overlay_opens_on_display_under_pointer() {
        let _epoch = crate::state::lock_test_input_epoch();
        let mut state = SharedState::new(Config::default());
        state.set_displays(test_displays());

        assert!(state.open_overlay_at(Some((-1500.0, 200.0)), false));
        let overlay = state.overlay.as_ref().unwrap();
        assert_eq!(overlay.display.name, "Desk monitor");
        assert!(overlay.display.rect.contains(-1500.0, 200.0));

        state.dismiss_overlay();
        assert!(state.overlay.is_none());
    }

    #[test]
    fn overlay_falls_back_to_primary_display() {
        let _epoch = crate::state::lock_test_input_epoch();
        let mut state = SharedState::new(Config::default());
        state.set_displays(test_displays());
        state.open_overlay_at(Some((9999.0, 9999.0)), false);
        assert_eq!(state.overlay.as_ref().unwrap().display.name, "Built-in");
    }

    #[test]
    fn opening_resets_previous_sequence() {
        let _epoch = crate::state::lock_test_input_epoch();
        let mut state = SharedState::new(Config::default());
        state.set_displays(test_displays());
        state.sequence.column = Some(3);
        state.sequence.row = Some(7);
        state.sequence.subcell = Some((4, 1));
        state.feedback = Some(Feedback {
            message: "oops".into(),
            created_at: Instant::now(),
        });
        state.open_overlay_at(None, false);
        assert_eq!(state.sequence, Sequence::default());
        assert!(state.feedback.is_none());
    }

    #[test]
    fn disabled_configuration_refuses_opening() {
        let _epoch = crate::state::lock_test_input_epoch();
        let config = Config {
            enabled: false,
            ..Config::default()
        };
        let mut state = SharedState::new(config);
        state.open_overlay_at(None, true);
        assert!(state.overlay.is_none());
    }
}
