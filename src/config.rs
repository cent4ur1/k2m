//! User preferences and their on-disk representation.

use std::fs;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

/// The modifier key that opens the K2M grid.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[allow(clippy::enum_variant_names)]
pub enum Hotkey {
    #[default]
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

/// Accent colours available for the grid and the settings window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Accent {
    #[default]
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

/// Everything the user can adjust. Unknown or missing fields fall back to the
/// defaults so a config written by an older or newer build never breaks startup.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub hotkey: Hotkey,
    pub enabled: bool,
    pub accent: Accent,
    /// Opacity of the overlay's tinted backdrop, 0.10–0.96 (inclusive).
    pub scrim_opacity: f32,
    /// Legacy setting kept for config compatibility. The overlay no longer
    /// has a sidebar and its geometry ignores this value.
    pub show_sidebar: bool,
    /// Fade the overlay in instead of showing it instantly.
    pub animate: bool,
    /// Legacy setting kept for config compatibility. The overlay no longer
    /// paints a bloom or halo.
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
        directories::ProjectDirs::from("", "", "K2M")
            .map(|dirs| dirs.config_dir().join("config.json"))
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
            fs::create_dir_all(parent)
                .map_err(|err| format!("Could not create {}: {err}", parent.display()))?;
        }
        let json = serde_json::to_string_pretty(self).map_err(|err| err.to_string())?;
        let tmp = path.with_extension("json.tmp");
        fs::write(&tmp, json).map_err(|err| format!("Could not write {}: {err}", tmp.display()))?;
        fs::rename(&tmp, &path)
            .map_err(|err| format!("Could not replace {}: {err}", path.display()))?;
        Ok(())
    }

    /// Keep values in the ranges the UI promises.
    pub fn sanitized(mut self) -> Self {
        /// Lowest and highest opacity the overlay may use.
        const MIN_OPACITY: f32 = 0.10;
        const MAX_OPACITY: f32 = 0.96;
        if !self.scrim_opacity.is_finite() {
            self.scrim_opacity = Self::default().scrim_opacity;
        }
        self.scrim_opacity = self.scrim_opacity.clamp(MIN_OPACITY, MAX_OPACITY);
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
        let sanitize = |value| {
            Config {
                scrim_opacity: value,
                ..Config::default()
            }
            .sanitized()
            .scrim_opacity
        };
        // Both ends of the 10%–96% range are valid and retained exactly.
        assert_eq!(sanitize(0.10), 0.10);
        assert_eq!(sanitize(0.96), 0.96);
        assert_eq!(
            sanitize(0.55),
            0.55,
            "the old lower bound is no longer enforced"
        );
        // Out-of-range finite values clamp to the nearest inclusive end.
        assert_eq!(sanitize(0.0), 0.10);
        assert_eq!(sanitize(0.099), 0.10);
        assert_eq!(sanitize(-1.0), 0.10);
        assert_eq!(sanitize(0.961), 0.96);
        assert_eq!(sanitize(10.0), 0.96);
        // Non-finite values fall back to the default.
        assert_eq!(sanitize(f32::NAN), 0.88);
        assert_eq!(sanitize(f32::INFINITY), 0.88);
        assert_eq!(sanitize(f32::NEG_INFINITY), 0.88);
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
        assert_eq!(back.scrim_opacity, 0.88);
        assert!(back.animate);
    }

    #[test]
    fn legacy_fields_round_trip_and_are_sanitized_on_load() {
        let config = Config {
            show_sidebar: false,
            bloom: false,
            scrim_opacity: 0.1,
            ..Config::default()
        };
        let back: Config = serde_json::from_str(&serde_json::to_string(&config).unwrap()).unwrap();
        assert_eq!(back, config);

        let legacy: Config =
            serde_json::from_str(r#"{"scrim_opacity":0.55,"show_sidebar":true,"bloom":true}"#)
                .unwrap();
        assert_eq!(legacy.clone().sanitized().scrim_opacity, 0.55);
        assert!(legacy.show_sidebar);
        assert!(legacy.bloom);
    }
}
