//! Linux backend dispatcher choosing between Wayland and X11 at runtime.

pub mod evdev_input;
pub mod ipc;
pub mod tray;
pub mod wayland;
pub mod x11;

use crate::core::config::Config;
use crate::core::logging::AppLogger;
use crate::platform::LaunchOptions;

pub fn run(config: Config, logger: AppLogger, options: LaunchOptions) -> Result<(), String> {
    if std::env::var_os("WAYLAND_DISPLAY").is_some() {
        wayland::run(config, logger, options)
    } else if std::env::var_os("DISPLAY").is_some() {
        x11::run(config, logger, options)
    } else {
        Err(
            "Neither WAYLAND_DISPLAY nor DISPLAY is set. Start Key to Mouse inside an X11 or Wayland desktop session."
                .to_string(),
        )
    }
}
