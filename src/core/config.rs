use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::core::grid::{DEFAULT_OPACITY, DEFAULT_PALETTE, Rgb, clamp_opacity};
use crate::core::keys::{HoverDirection, LogicalKey, ModifierFamily, ModifierKey, OsKind};

pub const MIN_HOVER_SPEED: f32 = 150.0;
pub const MAX_HOVER_SPEED: f32 = 2000.0;
pub const DEFAULT_HOVER_SPEED: f32 = 650.0;
pub const MIN_HOVER_ACCEL: f32 = 0.0;
pub const MAX_HOVER_ACCEL: f32 = 10.0;
pub const DEFAULT_HOVER_ACCEL: f32 = 2.5;
pub const MIN_SCROLL_SPEED: f32 = 0.0;
pub const MAX_SCROLL_SPEED: f32 = 20.0;
pub const DEFAULT_SCROLL_SPEED: f32 = 10.0;
pub const DEFAULT_FADE_DURATION_MS: u32 = 160;
pub const MIN_OVERLAY_DELAY_MS: u32 = 0;
pub const MAX_OVERLAY_DELAY_MS: u32 = 1000;
pub const DEFAULT_OVERLAY_DELAY_MS: u32 = 0;
pub const MIN_HOVER_DELAY_MS: u32 = 0;
pub const MAX_HOVER_DELAY_MS: u32 = 1000;
pub const DEFAULT_HOVER_DELAY_MS: u32 = 0;

/// Grid click mode selected on the Actions settings page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ClickMode {
    /// After 3 selection keys, wait for an explicit action key (G/H/D/T/M/B/F/Space).
    Standard,
    /// Left modifier opens left-click mode; right modifier opens right-click mode.
    /// Click executes immediately on the 3rd selection key.
    Quick,
}

/// Which column of Hover direction bindings is being edited (Primary = WASD, Secondary = Arrows).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HoverKeyColumn {
    Primary,
    Secondary,
}

/// Four directional keys for Hover movement.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct HoverKeyBindings {
    pub up: LogicalKey,
    pub down: LogicalKey,
    pub left: LogicalKey,
    pub right: LogicalKey,
}

impl HoverKeyBindings {
    pub const fn default_primary() -> Self {
        Self {
            up: LogicalKey::W,
            down: LogicalKey::S,
            left: LogicalKey::A,
            right: LogicalKey::D,
        }
    }

    pub const fn default_secondary() -> Self {
        Self {
            up: LogicalKey::ArrowUp,
            down: LogicalKey::ArrowDown,
            left: LogicalKey::ArrowLeft,
            right: LogicalKey::ArrowRight,
        }
    }

    pub const fn get(self, dir: HoverDirection) -> LogicalKey {
        match dir {
            HoverDirection::Up => self.up,
            HoverDirection::Down => self.down,
            HoverDirection::Left => self.left,
            HoverDirection::Right => self.right,
        }
    }

    pub fn set(&mut self, dir: HoverDirection, key: LogicalKey) {
        match dir {
            HoverDirection::Up => self.up = key,
            HoverDirection::Down => self.down = key,
            HoverDirection::Left => self.left = key,
            HoverDirection::Right => self.right = key,
        }
    }

    pub fn direction_for_key(self, key: LogicalKey) -> Option<HoverDirection> {
        if key == self.up {
            Some(HoverDirection::Up)
        } else if key == self.down {
            Some(HoverDirection::Down)
        } else if key == self.left {
            Some(HoverDirection::Left)
        } else if key == self.right {
            Some(HoverDirection::Right)
        } else {
            None
        }
    }
}

/// Persistent application settings.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub schema_version: u32,
    pub start_hidden: bool,
    pub opacity: f32,
    /// When false (default), the overlay is completely clear with no column color tint.
    pub column_tints_enabled: bool,
    /// Five user-configurable colors mapped across the overlay columns (left to right by default).
    pub column_colors: [Rgb; 5],
    /// Optional symmetry toggle: false = left to right (1..5), true = mirrored edges to center.
    pub column_colors_mirrored: bool,
    pub fade_in_enabled: bool,
    pub fade_in_duration_ms: u32,
    pub click_mode: ClickMode,
    pub standard_hotkey: ModifierKey,
    /// Delay in milliseconds (`0..=1000`) before displaying the Grid overlay after triggering.
    #[serde(alias = "standard_overlay_delay_ms")]
    pub overlay_delay_ms: u32,
    pub quick_modifier_family: ModifierFamily,
    pub hover_hotkey: ModifierKey,
    /// Delay in milliseconds (`0..=1000`) before activating Hover mode after tapping its hotkey.
    pub hover_delay_ms: u32,
    /// When true, displays a small grey "Hover Mode" box at the top center of the active display.
    pub hover_show_indicator: bool,
    pub hover_primary: HoverKeyBindings,
    pub hover_secondary: HoverKeyBindings,
    pub hover_speed_px_per_sec: f32,
    /// Hover mouse acceleration (0.0 = constant speed, up to 10.0 = rapid acceleration while held).
    pub hover_acceleration: f32,
    /// When true, Space + direction scrolls smoothly like a touchpad; when false, scrolls instantly.
    pub hover_smooth_scroll: bool,
    /// Scroll speed multiplier in Hover mode (`0.0..=20.0`).
    pub hover_scroll_speed: f32,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            schema_version: 1,
            start_hidden: false,
            opacity: DEFAULT_OPACITY,
            column_tints_enabled: false,
            column_colors: DEFAULT_PALETTE,
            column_colors_mirrored: false,
            fade_in_enabled: true,
            fade_in_duration_ms: DEFAULT_FADE_DURATION_MS,
            click_mode: ClickMode::Standard,
            standard_hotkey: ModifierKey::LeftCommand,
            overlay_delay_ms: DEFAULT_OVERLAY_DELAY_MS,
            quick_modifier_family: ModifierFamily::Command,
            hover_hotkey: ModifierKey::LeftOption,
            hover_delay_ms: DEFAULT_HOVER_DELAY_MS,
            hover_show_indicator: true,
            hover_primary: HoverKeyBindings::default_primary(),
            hover_secondary: HoverKeyBindings::default_secondary(),
            hover_speed_px_per_sec: DEFAULT_HOVER_SPEED,
            hover_acceleration: DEFAULT_HOVER_ACCEL,
            hover_smooth_scroll: true,
            hover_scroll_speed: DEFAULT_SCROLL_SPEED,
        }
    }
}

impl Config {
    /// Clamps numeric fields into safe operating ranges.
    pub fn sanitize(&mut self) {
        self.opacity = clamp_opacity(self.opacity);
        self.fade_in_duration_ms = self.fade_in_duration_ms.clamp(40, 600);
        self.overlay_delay_ms = self
            .overlay_delay_ms
            .clamp(MIN_OVERLAY_DELAY_MS, MAX_OVERLAY_DELAY_MS);
        self.hover_delay_ms = self
            .hover_delay_ms
            .clamp(MIN_HOVER_DELAY_MS, MAX_HOVER_DELAY_MS);
        if self.hover_speed_px_per_sec.is_nan() {
            self.hover_speed_px_per_sec = DEFAULT_HOVER_SPEED;
        } else {
            self.hover_speed_px_per_sec = self
                .hover_speed_px_per_sec
                .clamp(MIN_HOVER_SPEED, MAX_HOVER_SPEED);
        }
        if self.hover_acceleration.is_nan() {
            self.hover_acceleration = DEFAULT_HOVER_ACCEL;
        } else {
            self.hover_acceleration = self
                .hover_acceleration
                .clamp(MIN_HOVER_ACCEL, MAX_HOVER_ACCEL);
        }
        if self.hover_scroll_speed.is_nan() {
            self.hover_scroll_speed = DEFAULT_SCROLL_SPEED;
        } else {
            self.hover_scroll_speed = self
                .hover_scroll_speed
                .clamp(MIN_SCROLL_SPEED, MAX_SCROLL_SPEED);
        }
    }

    /// Returns the direction mapped to `key` in Hover mode (checking both WASD/primary and Arrow/secondary sets).
    pub fn hover_direction_for_key(&self, key: LogicalKey) -> Option<HoverDirection> {
        self.hover_primary
            .direction_for_key(key)
            .or_else(|| self.hover_secondary.direction_for_key(key))
    }

    /// Checks whether a modifier key is currently claimed by Grid mode.
    pub fn is_grid_hotkey(&self, key: ModifierKey) -> bool {
        match self.click_mode {
            ClickMode::Standard => key == self.standard_hotkey,
            ClickMode::Quick => key.family() == self.quick_modifier_family,
        }
    }

    /// Validates that there are no hotkey or key-binding conflicts across modes.
    pub fn validate(&self, os: OsKind) -> Result<(), Vec<String>> {
        let mut errors = Vec::new();

        // 1. Grid hotkey vs Hover hotkey conflict.
        match self.click_mode {
            ClickMode::Standard => {
                if self.hover_hotkey == self.standard_hotkey {
                    errors.push(format!(
                        "Hover hotkey ({}) conflicts with the Grid hotkey.",
                        self.hover_hotkey.label(os)
                    ));
                }
            }
            ClickMode::Quick => {
                if self.hover_hotkey.family() == self.quick_modifier_family {
                    errors.push(format!(
                        "Hover hotkey ({}) conflicts with Quick mode, which uses both Left and Right {}.",
                        self.hover_hotkey.label(os),
                        self.quick_modifier_family.label(os)
                    ));
                }
            }
        }

        // 2. Hover direction keys vs reserved Hover keys (G, H, Esc) and duplicate keys.
        let mut seen = HashSet::new();
        let all_slots = [
            ("Primary Up", self.hover_primary.up),
            ("Primary Down", self.hover_primary.down),
            ("Primary Left", self.hover_primary.left),
            ("Primary Right", self.hover_primary.right),
            ("Secondary Up", self.hover_secondary.up),
            ("Secondary Down", self.hover_secondary.down),
            ("Secondary Left", self.hover_secondary.left),
            ("Secondary Right", self.hover_secondary.right),
        ];

        for (slot_name, key) in all_slots {
            match key {
                LogicalKey::G => errors.push(format!(
                    "{slot_name} cannot use G (reserved for Left-click in Hover mode)."
                )),
                LogicalKey::H => errors.push(format!(
                    "{slot_name} cannot use H (reserved for Right-click in Hover mode)."
                )),
                LogicalKey::B => errors.push(format!(
                    "{slot_name} cannot use B (reserved for Middle-click in Hover mode)."
                )),
                LogicalKey::Escape => errors.push(format!(
                    "{slot_name} cannot use Esc (reserved for exiting Hover mode)."
                )),
                LogicalKey::Space => errors.push(format!(
                    "{slot_name} cannot use Space (reserved for scroll wheel modifier in Hover mode)."
                )),
                LogicalKey::Other => {
                    errors.push(format!("{slot_name} cannot use an unrecognized key."))
                }
                _ => {}
            }
            if !seen.insert(key) {
                errors.push(format!(
                    "Hover key {} is bound more than once (conflict at {slot_name}).",
                    key.display_label()
                ));
            }
        }

        if errors.is_empty() {
            Ok(())
        } else {
            Err(errors)
        }
    }

    /// Switches click mode, rejecting the change if Hover hotkey would conflict.
    pub fn try_set_click_mode(&mut self, mode: ClickMode, os: OsKind) -> Result<(), String> {
        let mut candidate = self.clone();
        candidate.click_mode = mode;
        candidate
            .validate(os)
            .map_err(|errs| errs.into_iter().next().unwrap_or_default())?;
        self.click_mode = mode;
        Ok(())
    }

    /// Updates Standard Grid hotkey with conflict checking.
    pub fn try_set_standard_hotkey(&mut self, key: ModifierKey, os: OsKind) -> Result<(), String> {
        let mut candidate = self.clone();
        candidate.standard_hotkey = key;
        candidate
            .validate(os)
            .map_err(|errs| errs.into_iter().next().unwrap_or_default())?;
        self.standard_hotkey = key;
        Ok(())
    }

    /// Updates Quick modifier pair (Left = left-click, Right = right-click; mixed pairs disallowed).
    pub fn try_set_quick_family(
        &mut self,
        family: ModifierFamily,
        os: OsKind,
    ) -> Result<(), String> {
        let mut candidate = self.clone();
        candidate.quick_modifier_family = family;
        candidate
            .validate(os)
            .map_err(|errs| errs.into_iter().next().unwrap_or_default())?;
        self.quick_modifier_family = family;
        Ok(())
    }

    /// Updates Hover hotkey with conflict checking.
    pub fn try_set_hover_hotkey(&mut self, key: ModifierKey, os: OsKind) -> Result<(), String> {
        let mut candidate = self.clone();
        candidate.hover_hotkey = key;
        candidate
            .validate(os)
            .map_err(|errs| errs.into_iter().next().unwrap_or_default())?;
        self.hover_hotkey = key;
        Ok(())
    }

    /// Updates one Hover direction key slot with conflict checking.
    pub fn try_set_hover_binding(
        &mut self,
        column: HoverKeyColumn,
        dir: HoverDirection,
        key: LogicalKey,
        os: OsKind,
    ) -> Result<(), String> {
        let mut candidate = self.clone();
        match column {
            HoverKeyColumn::Primary => candidate.hover_primary.set(dir, key),
            HoverKeyColumn::Secondary => candidate.hover_secondary.set(dir, key),
        }
        candidate
            .validate(os)
            .map_err(|errs| errs.into_iter().next().unwrap_or_default())?;
        match column {
            HoverKeyColumn::Primary => self.hover_primary.set(dir, key),
            HoverKeyColumn::Secondary => self.hover_secondary.set(dir, key),
        }
        Ok(())
    }

    /// Resets Hover direction keys to defaults (`WASD` and `Arrows`).
    pub fn reset_hover_keys(&mut self) {
        self.hover_primary = HoverKeyBindings::default_primary();
        self.hover_secondary = HoverKeyBindings::default_secondary();
    }

    /// Platform-standard configuration file path.
    pub fn config_path() -> PathBuf {
        let base = dirs::config_dir().unwrap_or_else(|| PathBuf::from("."));
        #[cfg(target_os = "macos")]
        {
            base.join("Key to Mouse").join("config.json")
        }
        #[cfg(target_os = "windows")]
        {
            base.join("Key to Mouse").join("config.json")
        }
        #[cfg(not(any(target_os = "macos", target_os = "windows")))]
        {
            base.join("k2m").join("config.json")
        }
    }

    /// Loads config from `path`, falling back to defaults if missing, invalid, or conflicting.
    pub fn load_from_path(path: &Path) -> Self {
        let Ok(raw) = fs::read_to_string(path) else {
            return Self::default();
        };
        let Ok(mut cfg) = serde_json::from_str::<Self>(&raw) else {
            return Self::default();
        };
        cfg.sanitize();
        if cfg.validate(OsKind::current()).is_err() {
            return Self::default();
        }
        cfg
    }

    /// Loads config from the default OS configuration path.
    pub fn load_or_default() -> Self {
        Self::load_from_path(&Self::config_path())
    }

    /// Atomically saves config to `path`.
    pub fn save_to_path(&self, path: &Path) -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let json = serde_json::to_string_pretty(self)
            .map_err(|err| std::io::Error::new(std::io::ErrorKind::InvalidData, err))?;
        let tmp = path.with_extension("json.tmp");
        fs::write(&tmp, json)?;
        fs::rename(tmp, path)?;
        Ok(())
    }

    /// Saves config to the default OS configuration path.
    pub fn save(&self) -> std::io::Result<()> {
        self.save_to_path(&Self::config_path())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_config_is_valid() {
        let cfg = Config::default();
        assert!(cfg.validate(OsKind::MacOs).is_ok());
        assert_eq!(cfg.hover_hotkey, ModifierKey::LeftOption);
        assert_eq!(
            cfg.hover_direction_for_key(LogicalKey::W),
            Some(HoverDirection::Up)
        );
        assert_eq!(
            cfg.hover_direction_for_key(LogicalKey::ArrowUp),
            Some(HoverDirection::Up)
        );
    }

    #[test]
    fn prevents_grid_and_hover_hotkey_conflicts() {
        let mut cfg = Config::default();
        assert!(
            cfg.try_set_hover_hotkey(ModifierKey::LeftCommand, OsKind::MacOs)
                .is_err()
        );
        assert_eq!(cfg.hover_hotkey, ModifierKey::LeftOption);

        // Switching to Quick mode with Option while Hover uses Left Option must fail.
        cfg.click_mode = ClickMode::Quick;
        assert!(
            cfg.try_set_quick_family(ModifierFamily::Option, OsKind::MacOs)
                .is_err()
        );
        assert_eq!(cfg.quick_modifier_family, ModifierFamily::Command);

        // Right Command also conflicts in Quick Command mode.
        assert!(
            cfg.try_set_hover_hotkey(ModifierKey::RightCommand, OsKind::MacOs)
                .is_err()
        );
    }

    #[test]
    fn prevents_hover_key_conflicts_with_click_keys_and_duplicates() {
        let mut cfg = Config::default();
        assert!(
            cfg.try_set_hover_binding(
                HoverKeyColumn::Primary,
                HoverDirection::Up,
                LogicalKey::G,
                OsKind::MacOs
            )
            .is_err()
        );
        assert!(
            cfg.try_set_hover_binding(
                HoverKeyColumn::Primary,
                HoverDirection::Up,
                LogicalKey::H,
                OsKind::MacOs
            )
            .is_err()
        );
        assert!(
            cfg.try_set_hover_binding(
                HoverKeyColumn::Primary,
                HoverDirection::Up,
                LogicalKey::B,
                OsKind::MacOs
            )
            .is_err()
        );
        assert!(
            cfg.try_set_hover_binding(
                HoverKeyColumn::Primary,
                HoverDirection::Up,
                LogicalKey::Escape,
                OsKind::MacOs
            )
            .is_err()
        );
        assert!(
            cfg.try_set_hover_binding(
                HoverKeyColumn::Primary,
                HoverDirection::Up,
                LogicalKey::S, // already bound to Primary Down
                OsKind::MacOs
            )
            .is_err()
        );
        assert!(
            cfg.try_set_hover_binding(
                HoverKeyColumn::Primary,
                HoverDirection::Up,
                LogicalKey::ArrowUp, // already bound to Secondary Up
                OsKind::MacOs
            )
            .is_err()
        );
        // Valid custom key succeeds.
        assert!(
            cfg.try_set_hover_binding(
                HoverKeyColumn::Primary,
                HoverDirection::Up,
                LogicalKey::I,
                OsKind::MacOs
            )
            .is_ok()
        );
        assert_eq!(cfg.hover_primary.up, LogicalKey::I);
    }

    #[test]
    fn config_roundtrip_persistence() {
        let dir = std::env::temp_dir().join("k2m_config_test");
        let path = dir.join("config.json");
        let _ = fs::remove_dir_all(&dir);

        let mut cfg = Config {
            opacity: 0.72,
            click_mode: ClickMode::Quick,
            fade_in_enabled: false,
            overlay_delay_ms: 450,
            hover_delay_ms: 300,
            hover_show_indicator: false,
            ..Config::default()
        };
        cfg.sanitize();
        cfg.save_to_path(&path).unwrap();

        let loaded = Config::load_from_path(&path);
        assert_eq!(loaded, cfg);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn sanitize_clamps_overlay_delay() {
        let mut cfg = Config {
            overlay_delay_ms: 2500,
            hover_delay_ms: 5000,
            ..Config::default()
        };
        cfg.sanitize();
        assert_eq!(cfg.overlay_delay_ms, MAX_OVERLAY_DELAY_MS);
        assert_eq!(cfg.hover_delay_ms, MAX_HOVER_DELAY_MS);
    }
}
