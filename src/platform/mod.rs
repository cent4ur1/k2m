//! Platform abstraction.
//!
//! macOS is the first fully implemented backend. The settings UI, grid layout
//! and input state machine are platform independent; Windows, Linux/X11 and
//! Linux/Wayland backends plug in behind this same interface.

use std::sync::{Arc, Mutex};

use crate::action::Action;
use crate::state::{DisplayInfo, SharedState};

pub type Shared = Arc<Mutex<SharedState>>;

#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
pub use macos::*;

#[cfg(not(target_os = "macos"))]
mod stub;
#[cfg(not(target_os = "macos"))]
pub use stub::*;
