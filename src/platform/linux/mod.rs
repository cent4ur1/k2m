//! Linux X11 and Wayland backend (implemented in Phase 6).

use crate::core::config::Config;
use crate::core::logging::AppLogger;
use crate::platform::LaunchOptions;

pub fn run(_config: Config, _logger: AppLogger, _options: LaunchOptions) -> Result<(), String> {
    Err("Linux backend pending Phase 6 implementation".into())
}
