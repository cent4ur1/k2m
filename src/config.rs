//! User preferences and their on-disk representation.

use std::fs;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

/// The modifier key that opens the K2M grid.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Hotkey {
    RightCommand,
    RightOption,
    RightControl,
}

impl Hotkey {
    pub const ALL: [Self; 3] = [Self::RightCommand, Self::RightOption, Self::RightControl];

    /// Human-readable name used in the settings window and diagnostics.
    pub const fn label(self) -> &'static str {
        match self {
            Self::RightCommand => "Right Cmd",
            Self::RightOption => "Right Opt",
            Self::RightControl => "Right Ctrl",
        }
    }

    /// Compact name used in the overlay sidebar.
    pub const fn compact(self) -> &'static str {
        match self {
            Self::RightCommand => "Right Cmd",
            Self::RightOption => "Right Opt",
            Self::RightControl => "Right Ctrl",
        }
    }

    pub const fn description(self) -> &'static str {
        match self {
            Self::RightCommand => {
                "The right-hand Command key. On Windows and Linux the default will be Right Alt."
            }
            Self::RightOption => "The right-hand Option (Alt) key.",
            Self::RightControl => "The right-hand Control key.",
        }
    }
}

impl Default for Hotkey {
    fn default() -> Self {
        Self::RightCommand
    }
}

/// Accent colours available for the grid and the settings window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Accent {
    Ion,
    Mint,
    Ember,
    Orchid,
    Rose,
}

impl Accent {
    pub const ALL: [Self; 5] = [Self::Ion, Self::Mint, Self::Ember, Self::Orchid, Self::Rose];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Ion => "Ion",
            Self::Mint => "Mint",
            Self::Ember => "Ember",
            Self::Orchid => "Orchid",
            Self::Rose => "Rose",
        }
    }
}

impl Default for Accent {
    fn default() -> Self {
        Self::Ion
    }
}

/// Everything the user can adjust. Unknown or missing fields fall back to the
/// defaults so a config written by an older or newer build never breaks startup.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub hotkey: Hotkey,
    pub enabled: bool,
    pub accent: Accent,
    /// Opacity of the dark scrim painted behind the grid, 0.55–=0.96.
    pub scrim_opacity: f32,
    /// Show the sidebar with the live coordinate and action keys.
    pub show_sidebar: bool,
    /// Fade the overlay in instead of showing it instantly.
    pub animate: bool,
    /// Soft bloom around the selected cell.
    pub bloom: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            hotkey: Hotkey::RightCommand,
            enabled: true,
            accent: Accent::Ion,
            scrim_opacity: 0.88,
            show_sidebar: true,
            animate: true,
            bloom: true,
        }
    }
}

impl Config {
    /// Where the settings file lives for the current user.
    pub fn path() -> Option<PathBuf> {
        directories::ProjectDirs::from("", "", "K2M").map(|dirs| dirs.config_dir().join("config.json"))
    }

    /// Load the config, falling back to defaults when it is missing or corrupt.
    pub fn load() -> Self {
        let Some(path) = Self::path() else {
            return Self::default();
        };
        let Ok(raw) = fs::read_to_string(&path) else {
            return Self::default();
        };
        match serde_json::from_str::<Self>(&raw) {
            Ok(config) => config.sanitized(),
            Err(err) => {
                log::warn!("Ignoring invalid config at {}: {err}", path.display());
                Self::default()
            }
        }
    }

    /// Persist the config atomically (write to a sibling temp file, then rename).
    pub fn save(&self) -> Result<(), String> {
        let Some(path) = Self::path() else {
            return Err("Could not determine the config directory".to_owned());
        };
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|err| format!("Could not create {}: {err}", parent.display()))?;
        }
        let json = serde_json::to_string_pretty(self).map_err(|err| err.to_string())?;
        let tmp = path.with_extension("json.tmp");
        fs::write(&tmp, json).map_err(|err| format!("Could not write {}: {err}", tmp.display()))?;
        fs::rename(&tmp, &path).map_err(|err| format!("Could not replace {}: {err}", path.display()))?;
        Ok(())
    }

    /// Keep values in the ranges the UI promises.
    pub fn sanitized(mut self) -> Self {
        if !self.scrim_opacity.is_finite() {
            self.scrim_opacity = Self::default().scrim_opacity;
        }
        self.scrim_opacity = self.scrim_opacity.clamp(0.55, 0.96);
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_valid() {
        let config = Config::default();
        assert_eq!(config, config.clone().sanitized());
        assert_eq!(config.hotkey, Hotkey::RightCommand);
        assert_eq!(config.accent, Accent::Ion);
        assert!(config.enabled);
    }

    #[test]
    fn sanitize_clamps_opacity() {
        let config = Config {
            scrim_opacity: 10.0,
            ..Config::default()
        }
        .sanitized();
        assert!((config.scrim_opacity - 0.96).abs() < f32::EPSILON);

        let config = Config {
            scrim_opacity: f32::NAN,
            ..Config::default()
        }
        .sanitized();
        assert!((config.scrim_opacity - 0.88).abs() < f32::EPSILON);
    }

    #[test]
    fn round_trips_json() {
        let config = Config {
            hotkey: Hotkey::RightOption,
            accent: Accent::Mint,
            show_sidebar: false,
            animate: false,
            ..Config::default()
        };
        let json = serde_json::to_string(&config).unwrap();
        let back: Config = serde_json::from_str(&json).unwrap();
        assert_eq!(config, back);
    }

    #[test]
    fn partial_json_uses_defaults() {
        let back: Config = serde_json::from_str(r#"{"accent":"rose"}"#).unwrap();
        assert_eq!(back.accent, Accent::Rose);
        assert_eq!(back.hotkey, Hotkey::RightCommand);
        assert!(back.show_sidebar);
    }
}
