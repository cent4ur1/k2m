//! Platform abstraction.
//!
//! macOS is the only supported native input backend. The settings UI, grid
//! layout and input state machine are platform independent. Other targets
//! build an explicitly unsupported, no-input stub behind this same interface.

use std::sync::{Arc, Mutex};

use crate::state::SharedState;

pub type Shared = Arc<Mutex<SharedState>>;

#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
mod macos_input;
#[cfg(target_os = "macos")]
mod tray;
#[cfg(target_os = "macos")]
pub use macos::*;
#[cfg(target_os = "macos")]
pub use tray::{
    install_tray, prepare_native_application, take_open_settings_request, take_quit_request,
};

#[cfg(not(target_os = "macos"))]
mod stub;
#[cfg(not(target_os = "macos"))]
pub use stub::*;
