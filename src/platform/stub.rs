//! Explicitly unsupported, no-input backend for non-macOS targets.
//!
//! These builds provide a UI preview only. Keyboard capture, pointer actions,
//! hover and Quick click are unavailable until a native backend exists.

use super::Shared;
use crate::action::Action;
use crate::grid::DisplayRect;
use crate::state::DisplayInfo;

pub const BACKEND_SUPPORTED: bool = false;
pub const BACKEND_NAME: &str = "Unsupported operating system";
pub const OVERLAY_TITLE: &str = "K2M Overlay";

pub fn start(shared: Shared) {
    let ctx = {
        let mut state = shared.lock().unwrap();
        state.status.tap_installed = false;
        state.status.accessibility = false;
        state.status.tap_error = Some(
            "Keyboard to Mouse native input is supported on macOS only. This operating system has no input backend."
                .to_owned(),
        );
        state.repaint_ctx()
    };
    crate::state::notify(&ctx);
}

/// No native worker owns resources in the preview-only stub.
pub fn shutdown() {}
pub fn take_quit_request() -> bool { false }

pub fn pointer_location() -> Option<(f64, f64)> {
    None
}

pub fn refresh_displays() -> Vec<DisplayInfo> {
    Vec::new()
}

pub fn primary_display_info() -> DisplayInfo {
    DisplayInfo {
        id: 0,
        name: "Primary display".to_owned(),
        rect: DisplayRect::new(0.0, 0.0, 1440.0, 900.0),
        scale: 1.0,
        is_main: true,
        is_builtin: false,
    }
}

pub fn accessibility_trusted() -> bool {
    false
}

pub fn request_accessibility_prompt() {}

pub fn open_accessibility_settings() {}

pub fn perform_action(_action: Action, _x: f64, _y: f64) -> Result<(), String> {
    Err("Keyboard to Mouse native input is unavailable on this operating system.".to_owned())
}

pub fn configure_overlay_window(_visible: bool, _target: Option<crate::grid::DisplayRect>) {}

pub fn bring_app_to_front() {}

pub fn backend_name() -> &'static str {
    BACKEND_NAME
}
