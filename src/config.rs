//! User preferences and their on-disk representation.

use std::ffi::OsString;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use crate::hover::HoverBindings;
use serde::{Deserialize, Serialize};

/// The modifier key that opens the K2M grid.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[allow(clippy::enum_variant_names)]
pub enum Hotkey {
    LeftCommand,
    #[default]
    RightCommand,
    LeftOption,
    RightOption,
    LeftControl,
    RightControl,
}

impl Hotkey {
    pub const ALL: [Self; 6] = [
        Self::LeftCommand,
        Self::RightCommand,
        Self::LeftOption,
        Self::RightOption,
        Self::LeftControl,
        Self::RightControl,
    ];

    /// Human-readable name used in the settings window and diagnostics.
    pub const fn label(self) -> &'static str {
        match self {
            Self::LeftCommand => "Left Cmd",
            Self::RightCommand => "Right Cmd",
            Self::LeftOption => "Left Opt",
            Self::RightOption => "Right Opt",
            Self::LeftControl => "Left Ctrl",
            Self::RightControl => "Right Ctrl",
        }
    }

    pub const fn description(self) -> &'static str {
        match self {
            Self::LeftCommand => "The left-hand Command key.",
            Self::RightCommand => "The right-hand Command key.",
            Self::LeftOption => "The left-hand Option / Alt key.",
            Self::RightOption => "The right-hand Option / Alt key.",
            Self::LeftControl => "The left-hand Control key.",
            Self::RightControl => "The right-hand Control key.",
        }
    }

    pub fn is_left(self) -> bool {
        matches!(
            self,
            Self::LeftCommand | Self::LeftOption | Self::LeftControl
        )
    }
}

/// How a third grid selection is interpreted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ClickMode {
    /// `G` and `H` click immediately at the third selection. Other matrix keys
    /// remain staged for fourth-key actions or movement.
    #[default]
    Standard,
    /// The paired quick modifier and click button open the grid; the third
    /// selection clicks that button immediately. No fourth key is required.
    Quick,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ClickButton {
    #[default]
    Left,
    Right,
}

impl ClickButton {
    pub const ALL: [Self; 2] = [Self::Left, Self::Right];
    pub const fn label(self) -> &'static str {
        match self {
            Self::Left => "Left click",
            Self::Right => "Right click",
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

fn default_hover_enabled() -> bool {
    true
}

/// Everything the user can adjust. Unknown or missing fields fall back to the
/// defaults so a config written by an older or newer build never breaks startup.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub hotkey: Hotkey,
    pub click_mode: ClickMode,
    /// The chosen Command/Option/Control tap paired with `quick_button`.
    /// The pair must use one physical side; mixed-side pairs are rejected.
    pub quick_hotkey: Hotkey,
    pub quick_button: ClickButton,
    /// Independent hover hotkey and its directional bindings. Changing a
    /// click-mode hotkey never disables hover.
    pub hover_hotkey: Hotkey,
    pub hover_bindings: HoverBindings,
    #[serde(default = "default_hover_enabled")]
    pub hover_enabled: bool,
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
            click_mode: ClickMode::Standard,
            quick_hotkey: Hotkey::LeftCommand,
            quick_button: ClickButton::Left,
            hover_hotkey: Hotkey::LeftOption,
            hover_bindings: HoverBindings::default(),
            hover_enabled: true,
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
    /// Where new settings are saved. Existing K2M preferences are read from
    /// the legacy location on first launch and written here on the next change.
    pub fn path() -> Option<PathBuf> {
        Self::path_for("Keyboard to Mouse")
    }

    fn path_for(app_name: &str) -> Option<PathBuf> {
        directories::ProjectDirs::from("", "", app_name)
            .map(|dirs| dirs.config_dir().join("config.json"))
    }

    fn load_path() -> Option<PathBuf> {
        Self::select_load_path(Self::path(), Self::path_for("K2M"), |path| path.exists())
    }

    fn select_load_path(
        current: Option<PathBuf>,
        legacy: Option<PathBuf>,
        exists: impl Fn(&std::path::Path) -> bool,
    ) -> Option<PathBuf> {
        if current.as_ref().is_some_and(|path| exists(path)) {
            return current;
        }
        legacy.filter(|path| exists(path)).or(current)
    }

    /// Load the config, falling back to defaults when it is missing or corrupt.
    pub fn load() -> Self {
        let Some(path) = Self::load_path() else {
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

    /// Persist the config atomically (write and sync a private sibling temp
    /// file, then rename it into place).
    pub fn save(&self) -> Result<(), String> {
        let Some(path) = Self::path() else {
            return Err("Could not determine the config directory".to_owned());
        };
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)
                .map_err(|err| format!("Could not create {}: {err}", parent.display()))?;
        }
        let json = serde_json::to_string_pretty(self).map_err(|err| err.to_string())?;
        write_config_atomic(&path, &json)
    }

    /// Validate a settings edit without silently rewriting it. The caller must
    /// keep the old configuration if this returns an error.
    pub fn validate_edit(&self) -> Result<(), String> {
        if !self.scrim_opacity.is_finite() || !(0.10..=0.96).contains(&self.scrim_opacity) {
            return Err("Opacity must be between 10% and 96%.".into());
        }
        if self.quick_hotkey.is_left() != (self.quick_button == ClickButton::Left) {
            return Err("Mixed sides are not allowed for Quick click. Pair a left modifier with Left click or a right modifier with Right click.".into());
        }
        if self.quick_hotkey == self.hotkey {
            return Err("Quick click and the grid hotkey must be different modifiers.".into());
        }
        if self.hover_hotkey == self.hotkey || self.hover_hotkey == self.quick_hotkey {
            return Err(
                "Hover mode needs its own modifier, separate from the grid and Quick click.".into(),
            );
        }
        self.hover_bindings.validate_all()?;
        Ok(())
    }

    /// Apply one settings transaction. Invalid edits leave every field intact
    /// so the UI can show the reason next to the control.
    pub fn apply_checked(&mut self, edit: impl FnOnce(&mut Self)) -> Result<(), String> {
        let mut candidate = self.clone();
        edit(&mut candidate);
        candidate.validate_edit()?;
        *self = candidate;
        Ok(())
    }

    /// Recover values written by an older or malformed file; interactive
    /// edits use `apply_checked` instead.
    pub fn sanitized(mut self) -> Self {
        /// Lowest and highest opacity the overlay may use.
        const MIN_OPACITY: f32 = 0.10;
        const MAX_OPACITY: f32 = 0.96;
        if !self.scrim_opacity.is_finite() {
            self.scrim_opacity = Self::default().scrim_opacity;
        }
        self.scrim_opacity = self.scrim_opacity.clamp(MIN_OPACITY, MAX_OPACITY);
        self.quick_hotkey = pair_same_side(self.quick_hotkey, self.quick_button, self.hotkey);
        self.hover_hotkey =
            if self.hover_hotkey != self.hotkey && self.hover_hotkey != self.quick_hotkey {
                self.hover_hotkey
            } else {
                Hotkey::ALL
                    .into_iter()
                    .find(|h| *h != self.hotkey && *h != self.quick_hotkey)
                    .unwrap_or(self.hover_hotkey)
            };
        self.hover_bindings = self.hover_bindings.sanitized();
        self
    }
}

static TEMP_SEQUENCE: AtomicU64 = AtomicU64::new(0);

/// Create a new hidden sibling with restrictive permissions on Unix. A fixed
/// `config.json.tmp` name lets concurrent K2M instances truncate one another's
/// pending save or remove the file before the other renames it.
fn create_temp_config(path: &Path) -> io::Result<(PathBuf, File)> {
    let name = path.file_name().ok_or_else(|| {
        io::Error::new(io::ErrorKind::InvalidInput, "config path has no file name")
    })?;
    let parent = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    for _ in 0..64 {
        let mut temp_name = OsString::from(".");
        temp_name.push(name);
        temp_name.push(format!(
            ".{}.{}.tmp",
            std::process::id(),
            TEMP_SEQUENCE.fetch_add(1, Ordering::Relaxed)
        ));
        let temp = parent.join(temp_name);
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        match options.open(&temp) {
            Ok(file) => return Ok((temp, file)),
            Err(err) if err.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(err) => return Err(err),
        }
    }
    Err(io::Error::new(
        io::ErrorKind::AlreadyExists,
        "could not allocate a unique temporary config file",
    ))
}

/// Write the complete JSON to a private sibling and replace the destination
/// only after it is flushed to the filesystem. Failed writes remove only the
/// temp file created by this call; the previous destination stays untouched.
fn write_config_atomic(path: &Path, json: &str) -> Result<(), String> {
    let (temp, mut file) = create_temp_config(path).map_err(|err| {
        format!(
            "Could not create a temporary config for {}: {err}",
            path.display()
        )
    })?;
    let written = file
        .write_all(json.as_bytes())
        .and_then(|()| file.sync_all());
    drop(file);
    if let Err(err) = written {
        let _ = fs::remove_file(&temp);
        return Err(format!("Could not write {}: {err}", temp.display()));
    }
    if let Err(err) = fs::rename(&temp, path) {
        let _ = fs::remove_file(&temp);
        return Err(format!("Could not replace {}: {err}", path.display()));
    }
    Ok(())
}

fn pair_same_side(hotkey: Hotkey, button: ClickButton, staging: Hotkey) -> Hotkey {
    let desired_left = button == ClickButton::Left;
    if hotkey.is_left() == desired_left && hotkey != staging {
        hotkey
    } else {
        Hotkey::ALL
            .into_iter()
            .find(|candidate| candidate.is_left() == desired_left && *candidate != staging)
            .expect("every physical side has three modifier choices")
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
        assert!(config.hover_enabled);
    }

    #[test]
    fn hover_enabled_missing_defaults_true_and_explicit_value_round_trips() {
        let mut value = serde_json::to_value(Config::default()).unwrap();
        value.as_object_mut().unwrap().remove("hover_enabled");
        assert!(
            serde_json::from_value::<Config>(value)
                .unwrap()
                .hover_enabled
        );
        for enabled in [false, true] {
            let config = Config {
                hover_enabled: enabled,
                ..Config::default()
            };
            let encoded = serde_json::to_string(&config).unwrap();
            let decoded: Config = serde_json::from_str(&encoded).unwrap();
            assert_eq!(decoded.hover_enabled, enabled);
            assert!(decoded.validate_edit().is_ok());
        }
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
    #[test]
    fn quick_pairing_rejects_mixed_physical_sides_and_accepts_every_same_side_pair() {
        for side_left in [true, false] {
            for hotkey in Hotkey::ALL.into_iter().filter(|h| h.is_left() == side_left) {
                let button = if side_left {
                    ClickButton::Left
                } else {
                    ClickButton::Right
                };
                let config = Config {
                    hover_hotkey: if side_left {
                        Hotkey::RightOption
                    } else {
                        Hotkey::LeftOption
                    },
                    hotkey: if side_left {
                        Hotkey::RightCommand
                    } else {
                        Hotkey::LeftCommand
                    },
                    quick_hotkey: hotkey,
                    quick_button: button,
                    ..Config::default()
                };
                assert_eq!(config.validate_edit(), Ok(()), "{hotkey:?} + {button:?}");
                let opposite = if side_left {
                    ClickButton::Right
                } else {
                    ClickButton::Left
                };
                let bad = Config {
                    quick_button: opposite,
                    ..config
                };
                assert!(bad.validate_edit().unwrap_err().contains("Mixed sides"));
                assert!(bad.clone().sanitized().validate_edit().is_ok());
            }
        }
    }
    #[test]
    fn hotkeys_must_be_distinct_and_invalid_edits_preserve_the_configuration() {
        let original = Config::default();
        let mut edited = original.clone();
        assert!(edited.apply_checked(|c| c.hover_hotkey = c.hotkey).is_err());
        assert_eq!(edited, original);
        assert!(edited.apply_checked(|c| c.quick_hotkey = c.hotkey).is_err());
        assert_eq!(edited, original);
        assert!(
            edited
                .apply_checked(|c| c.hover_bindings.up = "G".into())
                .is_err()
        );
        assert_eq!(edited, original);
        assert!(edited.apply_checked(|c| c.scrim_opacity = 0.099).is_err());
        assert_eq!(edited, original);
        edited
            .apply_checked(|c| c.hover_hotkey = Hotkey::RightOption)
            .unwrap();
        assert_eq!(edited.hover_hotkey, Hotkey::RightOption);
    }
    #[test]
    fn legacy_load_repairs_conflicts_and_new_fields_round_trip() {
        let old: Config = serde_json::from_str(
            r#"{"hotkey":"right_option","scrim_opacity":0.4,"show_sidebar":true,"bloom":true}"#,
        )
        .unwrap();
        assert_eq!(old.click_mode, ClickMode::Standard);
        assert_eq!(old.hover_hotkey, Hotkey::LeftOption);
        assert_eq!(old.hover_bindings, HoverBindings::default());
        let mut all = old;
        all.click_mode = ClickMode::Quick;
        all.quick_hotkey = Hotkey::RightControl;
        all.quick_button = ClickButton::Right;
        all.hover_bindings
            .replace_checked(crate::hover::HoverDirection::Up, "I, Up")
            .unwrap();
        let back: Config = serde_json::from_str(&serde_json::to_string(&all).unwrap()).unwrap();
        assert_eq!(back, all);
        assert_eq!(back.validate_edit(), Ok(()));
        let broken = Config {
            hotkey: Hotkey::LeftCommand,
            quick_hotkey: Hotkey::LeftCommand,
            hover_hotkey: Hotkey::LeftCommand,
            ..Config::default()
        };
        let repaired = broken.sanitized();
        assert_eq!(repaired.validate_edit(), Ok(()));
        assert_ne!(repaired.hotkey, repaired.quick_hotkey);
        assert_ne!(repaired.hotkey, repaired.hover_hotkey);
        assert_ne!(repaired.quick_hotkey, repaired.hover_hotkey);
    }

    #[test]
    fn new_config_wins_and_legacy_is_only_a_fallback() {
        let current = PathBuf::from("/config/Keyboard to Mouse/config.json");
        let legacy = PathBuf::from("/config/K2M/config.json");
        let pick = |current_exists, legacy_exists| {
            Config::select_load_path(Some(current.clone()), Some(legacy.clone()), |path| {
                if path == current {
                    current_exists
                } else {
                    legacy_exists
                }
            })
        };
        // A present new file (including malformed JSON) shadows stale old settings.
        assert_eq!(pick(true, true), Some(current.clone()));
        assert_eq!(pick(true, false), Some(current.clone()));
        assert_eq!(pick(false, true), Some(legacy.clone()));
        assert_eq!(pick(false, false), Some(current.clone()));
        assert_eq!(Config::select_load_path(None, None, |_| false), None);
        assert_eq!(Config::path(), Config::path_for("Keyboard to Mouse"));
        assert_ne!(
            Config::path(),
            Config::path_for("K2M"),
            "legacy preferences must not share the new save path"
        );
    }

    fn scratch_dir(label: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "k2m-config-{}-{}-{label}",
            std::process::id(),
            TEMP_SEQUENCE.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn directory_entries(dir: &Path) -> Vec<String> {
        let mut entries = fs::read_dir(dir)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect::<Vec<_>>();
        entries.sort();
        entries
    }

    #[test]
    fn atomic_config_save_replaces_the_whole_snapshot_without_leaving_temps() {
        let dir = scratch_dir("replace");
        let path = dir.join("config.json");
        let first = Config::default();
        let first_json = serde_json::to_string_pretty(&first).unwrap();
        write_config_atomic(&path, &first_json).unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), first_json);
        assert_eq!(directory_entries(&dir), ["config.json"]);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                fs::metadata(&path).unwrap().permissions().mode() & 0o777,
                0o600
            );
        }

        let second = Config {
            accent: Accent::Mint,
            scrim_opacity: 0.42,
            ..Config::default()
        };
        let second_json = serde_json::to_string(&second).unwrap();
        write_config_atomic(&path, &second_json).unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), second_json);
        assert_eq!(directory_entries(&dir), ["config.json"]);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn failed_atomic_rename_removes_only_its_own_temporary_and_keeps_existing_file() {
        let dir = scratch_dir("failure");
        let path = dir.join("config.json");
        let original = "original settings bytes that must survive";
        fs::write(&path, original).unwrap();
        // A non-empty directory cannot be atomically replaced by the temp file.
        let blocked = dir.join("blocked");
        fs::create_dir(&blocked).unwrap();
        fs::write(blocked.join("keep"), "unrelated data").unwrap();
        let err = write_config_atomic(&blocked, "{}").unwrap_err();
        assert!(err.contains("Could not replace"), "{err}");
        assert_eq!(
            fs::read_to_string(blocked.join("keep")).unwrap(),
            "unrelated data"
        );
        assert_eq!(directory_entries(&blocked), ["keep"]);
        assert_eq!(fs::read_to_string(&path).unwrap(), original);
        assert_eq!(directory_entries(&dir), ["blocked", "config.json"]);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn concurrent_atomic_config_saves_never_beget_mixed_or_missing_destination() {
        let dir = scratch_dir("concurrent");
        let path = dir.join("config.json");
        let writers = 8;
        let rounds = 20;
        let barrier = std::sync::Arc::new(std::sync::Barrier::new(writers));
        let handles = (0..writers)
            .map(|writer| {
                let path = path.clone();
                let barrier = barrier.clone();
                std::thread::spawn(move || {
                    barrier.wait();
                    for round in 0..rounds {
                        let config = Config {
                            scrim_opacity: 0.10 + 0.01 * ((writer * rounds + round) % 32) as f32,
                            accent: [
                                Accent::Ion,
                                Accent::Mint,
                                Accent::Ember,
                                Accent::Orchid,
                                Accent::Rose,
                            ][writer % 5],
                            ..Config::default()
                        };
                        let json = serde_json::to_string(&config).unwrap();
                        write_config_atomic(&path, &json).unwrap();
                        let observed = fs::read_to_string(&path).unwrap();
                        let observed: Config = serde_json::from_str(&observed).unwrap();
                        // Another writer may have replaced the destination
                        // between our rename and read, but every readable
                        // snapshot must still be complete and valid.
                        assert_eq!(observed.validate_edit(), Ok(()));
                        assert!((0.099..=0.42).contains(&observed.scrim_opacity));
                        assert!(matches!(
                            observed.accent,
                            Accent::Ion
                                | Accent::Mint
                                | Accent::Ember
                                | Accent::Orchid
                                | Accent::Rose
                        ));
                    }
                })
            })
            .collect::<Vec<_>>();
        for handle in handles {
            handle.join().unwrap();
        }
        let final_config: Config =
            serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(final_config.validate_edit(), Ok(()));
        assert_eq!(directory_entries(&dir), ["config.json"]);
        fs::remove_dir_all(&dir).unwrap();
    }
}
