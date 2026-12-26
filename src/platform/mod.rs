//! Shared platform abstraction separating OS-specific backends from pure core & UI logic.

use std::path::Path;

use crate::core::config::Config;
use crate::core::grid::{Point, Rect};
use crate::core::keys::{MouseAction, MouseButton};
use crate::core::logging::AppLogger;
use crate::core::state::{GridSession, ScrollPhase};

pub mod keymaps;

#[cfg(target_os = "macos")]
pub mod macos;

#[cfg(target_os = "windows")]
pub mod windows;

#[cfg(target_os = "linux")]
pub mod linux;

/// Status of an OS permission or runtime capability.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PermissionState {
    Granted,
    Missing,
    NotRequired,
    Unavailable,
}

impl PermissionState {
    pub const fn badge_label(self) -> &'static str {
        match self {
            Self::Granted => "Granted",
            Self::Missing => "Action Required",
            Self::NotRequired => "Not Required",
            Self::Unavailable => "Unavailable",
        }
    }
}

/// One permission or desktop capability entry shown in the Permissions tab.
#[derive(Debug, Clone)]
pub struct PermissionItem {
    pub name: String,
    pub state: PermissionState,
    pub summary: String,
    pub instructions: String,
    pub action_label: Option<String>,
    pub action_id: Option<&'static str>,
}

/// Honest runtime capability & permission snapshot for the active platform.
#[derive(Debug, Clone)]
pub struct CapabilityReport {
    pub os_label: String,
    pub backend_name: &'static str,
    pub is_untested_preview: bool,
    pub permissions: Vec<PermissionItem>,
    pub workspace_note: Option<String>,
    pub limitations: Vec<String>,
}

/// Shared trait implemented by every OS backend (macOS, Windows 11, Linux X11/Wayland).
pub trait PlatformBackend {
    fn capabilities(&self) -> CapabilityReport;
    fn open_permission_settings(&self, action_id: &str);
    fn open_url(&self, url: &str);
    fn reveal_file(&self, path: &Path);
    fn active_display_under_pointer(&self) -> (Rect, f32);
    fn show_overlay(&mut self, session: GridSession, config: &Config, animate_fade: bool);
    fn update_overlay(&mut self, session: GridSession, config: &Config);
    fn hide_overlay(&mut self);
    fn move_pointer(&self, point: Point);
    fn move_pointer_relative(&self, dx: f64, dy: f64, dragging: bool);
    fn set_mouse_button(&self, button: MouseButton, pressed: bool);
    fn scroll(&self, dx: i32, dy: i32, smooth: bool, phase: ScrollPhase);
    fn perform_mouse_action(&self, action: MouseAction, point: Option<Point>);
    fn set_hover_indicator(&mut self, active: bool, show_badge: bool);
}

/// Startup flags passed from CLI parsing into the platform runtime.
#[derive(Debug, Clone, Default)]
pub struct LaunchOptions {
    pub start_hidden_override: Option<bool>,
    pub open_settings_immediately: bool,
}

/// Opens a URL in the user's default web browser.
pub fn open_url_default(url: &str) {
    #[cfg(target_os = "macos")]
    {
        let _ = std::process::Command::new("open").arg(url).spawn();
    }
    #[cfg(target_os = "windows")]
    {
        let _ = std::process::Command::new("cmd")
            .args(["/C", "start", "", url])
            .spawn();
    }
    #[cfg(target_os = "linux")]
    {
        let _ = std::process::Command::new("xdg-open").arg(url).spawn();
    }
}

/// Reveals a local file in the platform file manager (Finder / Explorer / file manager).
pub fn reveal_file_default(path: &Path) {
    #[cfg(target_os = "macos")]
    {
        let _ = std::process::Command::new("open")
            .arg("-R")
            .arg(path)
            .spawn();
    }
    #[cfg(target_os = "windows")]
    {
        let arg = format!("/select,{}", path.display());
        let _ = std::process::Command::new("explorer").arg(arg).spawn();
    }
    #[cfg(target_os = "linux")]
    {
        let target = path.parent().unwrap_or(path);
        let _ = std::process::Command::new("xdg-open").arg(target).spawn();
    }
}

/// Returns a concise OS + architecture description string for bug reports and About tab.
pub fn current_os_description() -> String {
    #[cfg(target_os = "macos")]
    {
        let ver = macos::macos_version_string();
        format!("macOS {ver} ({})", std::env::consts::ARCH)
    }
    #[cfg(target_os = "windows")]
    {
        format!("Windows ({})", std::env::consts::ARCH)
    }
    #[cfg(target_os = "linux")]
    {
        let session = if std::env::var_os("WAYLAND_DISPLAY").is_some() {
            "Wayland"
        } else if std::env::var_os("DISPLAY").is_some() {
            "X11"
        } else {
            "Headless"
        };
        let desktop = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_else(|_| "Unknown".into());
        format!("Linux {session} / {desktop} ({})", std::env::consts::ARCH)
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
    {
        format!("{} ({})", std::env::consts::OS, std::env::consts::ARCH)
    }
}

/// Launches the native application loop for the current OS.
pub fn run_app(config: Config, logger: AppLogger, options: LaunchOptions) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        macos::run(config, logger, options)
    }
    #[cfg(target_os = "windows")]
    {
        windows::run(config, logger, options)
    }
    #[cfg(target_os = "linux")]
    {
        linux::run(config, logger, options)
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
    {
        let _ = (config, logger, options);
        Err("Unsupported operating system".to_string())
    }
}
