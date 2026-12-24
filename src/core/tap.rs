use std::collections::BTreeSet;

use crate::core::keys::ModifierKey;

/// Default maximum duration (in milliseconds) for a modifier press-and-release
/// to count as a deliberate solo tap.
pub const DEFAULT_MAX_TAP_MS: u64 = 500;

/// Pure state machine that detects when a modifier key is tapped and released alone.
/// Any intervening key press, second modifier, mouse click, or long hold cancels the tap
/// so normal shortcuts like Command+C or Command+Click continue to work undisturbed.
#[derive(Debug, Clone)]
pub struct SoloTapDetector {
    max_tap_ms: u64,
    held_modifiers: BTreeSet<ModifierKey>,
    candidate: Option<(ModifierKey, u64)>,
    poisoned: bool,
}

impl Default for SoloTapDetector {
    fn default() -> Self {
        Self::new(DEFAULT_MAX_TAP_MS)
    }
}

impl SoloTapDetector {
    pub fn new(max_tap_ms: u64) -> Self {
        Self {
            max_tap_ms,
            held_modifiers: BTreeSet::new(),
            candidate: None,
            poisoned: false,
        }
    }

    /// Record a modifier key press at `now_ms`.
    pub fn on_modifier_down(&mut self, key: ModifierKey, now_ms: u64) {
        if self.held_modifiers.contains(&key) {
            // Key auto-repeat for an already held modifier; ignore.
            return;
        }
        if self.held_modifiers.is_empty() && !self.poisoned {
            self.candidate = Some((key, now_ms));
        } else {
            // Multiple modifiers held simultaneously (e.g., Cmd+Option).
            self.poisoned = true;
            self.candidate = None;
        }
        self.held_modifiers.insert(key);
    }

    /// Record any non-modifier key press or mouse button click while modifiers may be held.
    pub fn on_other_input(&mut self) {
        if !self.held_modifiers.is_empty() || self.candidate.is_some() {
            self.poisoned = true;
            self.candidate = None;
        }
    }

    /// Record a modifier key release at `now_ms`.
    /// Returns `Some(key)` if and only if `key` was pressed and released alone within `max_tap_ms`.
    pub fn on_modifier_up(&mut self, key: ModifierKey, now_ms: u64) -> Option<ModifierKey> {
        self.held_modifiers.remove(&key);
        if self.held_modifiers.is_empty() {
            let triggered = if !self.poisoned {
                match self.candidate {
                    Some((cand, pressed_at))
                        if cand == key && now_ms.saturating_sub(pressed_at) <= self.max_tap_ms =>
                    {
                        Some(key)
                    }
                    _ => None,
                }
            } else {
                None
            };
            self.candidate = None;
            self.poisoned = false;
            triggered
        } else {
            self.poisoned = true;
            self.candidate = None;
            None
        }
    }

    /// Clear all in-flight state (for example after focus/permission reset).
    pub fn reset(&mut self) {
        self.held_modifiers.clear();
        self.candidate = None;
        self.poisoned = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quick_solo_tap_triggers() {
        let mut det = SoloTapDetector::default();
        det.on_modifier_down(ModifierKey::LeftCommand, 100);
        assert_eq!(
            det.on_modifier_up(ModifierKey::LeftCommand, 220),
            Some(ModifierKey::LeftCommand)
        );
    }

    #[test]
    fn shortcut_like_cmd_c_does_not_trigger() {
        let mut det = SoloTapDetector::default();
        det.on_modifier_down(ModifierKey::LeftCommand, 100);
        det.on_other_input(); // 'C' pressed
        assert_eq!(det.on_modifier_up(ModifierKey::LeftCommand, 240), None);
    }

    #[test]
    fn cmd_plus_option_chord_does_not_trigger() {
        let mut det = SoloTapDetector::default();
        det.on_modifier_down(ModifierKey::LeftCommand, 100);
        det.on_modifier_down(ModifierKey::LeftOption, 120);
        assert_eq!(det.on_modifier_up(ModifierKey::LeftOption, 180), None);
        assert_eq!(det.on_modifier_up(ModifierKey::LeftCommand, 200), None);
    }

    #[test]
    fn long_hold_without_keys_does_not_trigger() {
        let mut det = SoloTapDetector::new(400);
        det.on_modifier_down(ModifierKey::LeftOption, 1000);
        assert_eq!(det.on_modifier_up(ModifierKey::LeftOption, 1700), None);
    }

    #[test]
    fn subsequent_solo_tap_after_shortcut_works_cleanly() {
        let mut det = SoloTapDetector::default();
        det.on_modifier_down(ModifierKey::LeftCommand, 100);
        det.on_other_input();
        assert_eq!(det.on_modifier_up(ModifierKey::LeftCommand, 200), None);

        det.on_modifier_down(ModifierKey::RightCommand, 400);
        assert_eq!(
            det.on_modifier_up(ModifierKey::RightCommand, 480),
            Some(ModifierKey::RightCommand)
        );
    }
}
