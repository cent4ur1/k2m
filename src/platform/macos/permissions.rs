//! macOS Accessibility & Input Monitoring checks and System Settings deep links.

use std::ffi::c_void;
use std::process::Command;

use objc2_core_foundation::{CFBoolean, CFDictionary, CFString};

use crate::platform::{CapabilityReport, PermissionItem, PermissionState};

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    fn AXIsProcessTrusted() -> bool;
    fn AXIsProcessTrustedWithOptions(options: *const c_void) -> bool;
}

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGPreflightListenEventAccess() -> bool;
    fn CGRequestListenEventAccess() -> bool;
}

pub fn is_accessibility_granted() -> bool {
    // SAFETY: AXIsProcessTrusted takes no pointers and is thread-safe.
    unsafe { AXIsProcessTrusted() }
}

pub fn prompt_accessibility() -> bool {
    let key = CFString::from_static_str("AXTrustedCheckOptionPrompt");
    let val = CFBoolean::new(true);
    let keys = [key.as_ref()];
    let vals = [val];
    let dict = CFDictionary::from_slices(&keys, &vals);
    let ptr = (&*dict as *const CFDictionary<CFString, CFBoolean>).cast::<c_void>();
    // SAFETY: dict is a valid CFDictionary containing kAXTrustedCheckOptionPrompt -> true.
    unsafe { AXIsProcessTrustedWithOptions(ptr) }
}

pub fn is_input_monitoring_granted() -> bool {
    // SAFETY: CoreGraphics preflight check has no preconditions.
    unsafe { CGPreflightListenEventAccess() }
}

pub fn request_input_monitoring() -> bool {
    // SAFETY: CoreGraphics permission request has no preconditions.
    unsafe { CGRequestListenEventAccess() }
}

pub fn open_permission_pane(action_id: &str) {
    match action_id {
        "macos_accessibility" => {
            let _ = prompt_accessibility();
            let _ = Command::new("open")
                .arg(
                    "x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility",
                )
                .spawn();
        }
        "macos_input_monitoring" => {
            let _ = request_input_monitoring();
            let _ = Command::new("open")
                .arg("x-apple.systempreferences:com.apple.preference.security?Privacy_ListenEvent")
                .spawn();
        }
        _ => {}
    }
}

pub fn macos_version_string() -> String {
    Command::new("sw_vers")
        .arg("-productVersion")
        .output()
        .ok()
        .and_then(|out| String::from_utf8(out.stdout).ok())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "Unknown".to_string())
}

pub fn build_capability_report() -> CapabilityReport {
    let ax_ok = is_accessibility_granted();
    let input_ok = is_input_monitoring_granted();

    let permissions = vec![
        PermissionItem {
            name: "Accessibility".to_string(),
            state: if ax_ok {
                PermissionState::Granted
            } else {
                PermissionState::Missing
            },
            summary: "Required for solo-tap hotkeys, swallowing keys while the overlay is open, and clicking."
                .to_string(),
            instructions: "Open System Settings > Privacy & Security > Accessibility and enable Key to Mouse (K2M). Hotkeys activate automatically once granted."
                .to_string(),
            action_label: Some("Open Accessibility Settings".to_string()),
            action_id: Some("macos_accessibility"),
        },
        PermissionItem {
            name: "Input Monitoring".to_string(),
            state: if input_ok || ax_ok {
                PermissionState::Granted
            } else {
                PermissionState::Missing
            },
            summary: "Allows reliable modifier solo-tap detection across all applications on modern macOS."
                .to_string(),
            instructions: "If solo-tap hotkeys do not trigger after enabling Accessibility, also enable Key to Mouse in Privacy & Security > Input Monitoring."
                .to_string(),
            action_label: Some("Open Input Monitoring Settings".to_string()),
            action_id: Some("macos_input_monitoring"),
        },
    ];

    CapabilityReport {
        os_label: format!("macOS {} ({})", macos_version_string(), std::env::consts::ARCH),
        backend_name: "macOS AppKit + CGEventTap",
        is_untested_preview: false,
        permissions,
        workspace_note: Some(
            "Settings opens as a standard macOS NSWindow so AeroSpace manages it on the workspace \
             where you opened it (switching workspaces leaves it behind cleanly). Closing Settings \
             returns K2M to a menu bar accessory app, while the Grid overlay uses a non-activating \
             NSPanel that never shifts workspaces."
                .to_string(),
        ),
        limitations: vec![
            "macOS Secure Input fields (such as password prompts) intentionally block third-party event taps while focused."
                .to_string(),
        ],
    }
}
