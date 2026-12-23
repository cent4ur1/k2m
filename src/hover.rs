//! Independent cursor-hover controls. The tap uses these bindings only while
//! hover mode is active; matrix staging keys are never rewritten by hover.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum HoverDirection {
    #[default]
    Up,
    Down,
    Left,
    Right,
}

impl HoverDirection {
    pub const ALL: [Self; 4] = [Self::Up, Self::Left, Self::Down, Self::Right];
    pub const fn label(self) -> &'static str {
        match self {
            Self::Up => "Up",
            Self::Down => "Down",
            Self::Left => "Left",
            Self::Right => "Right",
        }
    }
    pub const fn vector(self) -> (f64, f64) {
        match self {
            Self::Up => (0.0, -1.0),
            Self::Down => (0.0, 1.0),
            Self::Left => (-1.0, 0.0),
            Self::Right => (1.0, 0.0),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HoverBindings {
    pub up: String,
    pub left: String,
    pub down: String,
    pub right: String,
}

impl Default for HoverBindings {
    fn default() -> Self {
        Self {
            up: "W, Up".into(),
            left: "A, Left".into(),
            down: "S, Down".into(),
            right: "D, Right".into(),
        }
    }
}

/// One physical key accepted by the hover controller.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HoverKey {
    Char(char),
    Up,
    Down,
    Left,
    Right,
}

impl HoverKey {
    /// Accepts a single printable ASCII letter or a spelled arrow name. Digits,
    /// modifier keys, empty tokens and unknown names are never movement keys.
    pub fn parse(token: &str) -> Option<Self> {
        let token = token.trim();
        match token.to_ascii_lowercase().as_str() {
            "up" => Some(Self::Up),
            "down" => Some(Self::Down),
            "left" => Some(Self::Left),
            "right" => Some(Self::Right),
            _ => {
                let mut chars = token.chars();
                let c = chars.next()?;
                (chars.next().is_none() && c.is_ascii_alphabetic())
                    .then_some(Self::Char(c.to_ascii_uppercase()))
            }
        }
    }

    fn is_reserved_click(self) -> bool {
        matches!(self, Self::Char('G' | 'H'))
    }
    pub fn label(self) -> String {
        match self {
            Self::Char(c) => c.to_string(),
            Self::Up => "Up".into(),
            Self::Down => "Down".into(),
            Self::Left => "Left".into(),
            Self::Right => "Right".into(),
        }
    }
}

impl HoverBindings {
    pub fn text(&self, direction: HoverDirection) -> &str {
        match direction {
            HoverDirection::Up => &self.up,
            HoverDirection::Down => &self.down,
            HoverDirection::Left => &self.left,
            HoverDirection::Right => &self.right,
        }
    }
    pub fn set(&mut self, direction: HoverDirection, text: impl Into<String>) {
        match direction {
            HoverDirection::Up => self.up = text.into(),
            HoverDirection::Down => self.down = text.into(),
            HoverDirection::Left => self.left = text.into(),
            HoverDirection::Right => self.right = text.into(),
        }
    }
    /// Parse one direction's comma-separated tokens, de-duplicating aliases.
    pub fn keys(&self, direction: HoverDirection) -> Vec<HoverKey> {
        let mut keys = Vec::new();
        for token in self.text(direction).split(',') {
            if let Some(key) = HoverKey::parse(token)
                && !keys.contains(&key)
                && !key.is_reserved_click()
            {
                keys.push(key);
            }
        }
        keys
    }

    /// Validate a single direction for editing. Conflicting saves and aliases
    /// within the same direction are errors, not implicit remappings.
    pub fn validate_direction(&self, direction: HoverDirection) -> Result<Vec<HoverKey>, String> {
        let mut keys = Vec::new();
        for token in self.text(direction).split(',') {
            let key = HoverKey::parse(token).ok_or_else(|| {
                format!(
                    "“{}” is not a hover key. Use one letter or Up, Down, Left, Right.",
                    token.trim()
                )
            })?;
            if key.is_reserved_click() {
                return Err(format!(
                    "{} is reserved for the hover click. Choose another key for {}.",
                    key.label(),
                    direction.label()
                ));
            }
            if keys.contains(&key) {
                return Err(format!(
                    "{} is listed twice for {}. Each key belongs to one direction once.",
                    key.label(),
                    direction.label()
                ));
            }
            for other in HoverDirection::ALL {
                if other != direction && self.keys(other).contains(&key) {
                    return Err(format!(
                        "{} for {} conflicts with {}. Each direction needs its own keys.",
                        key.label(),
                        direction.label(),
                        other.label()
                    ));
                }
            }
            keys.push(key);
        }
        if keys.is_empty() {
            return Err(format!(
                "Enter at least one key for {}. Each key is a letter or Up, Down, Left, Right.",
                direction.label()
            ));
        }
        Ok(keys)
    }

    /// Validate every direction, including drafts not being edited.
    pub fn validate_all(&self) -> Result<(), String> {
        for direction in HoverDirection::ALL {
            self.validate_direction(direction)?;
        }
        Ok(())
    }

    /// Replace only on valid input; on error the old binding is untouched.
    pub fn replace_checked(&mut self, direction: HoverDirection, text: &str) -> Result<(), String> {
        let mut candidate = self.clone();
        candidate.set(direction, text);
        let keys = candidate.validate_direction(direction)?;
        candidate.set(
            direction,
            keys.iter()
                .map(|key| key.label())
                .collect::<Vec<_>>()
                .join(", "),
        );
        *self = candidate;
        Ok(())
    }

    /// Recover a malformed or conflicting saved file. Keep nonempty valid
    /// assignments where possible, then give each empty direction its primary
    /// default key, reclaiming that key from other directions if necessary.
    pub fn sanitized(self) -> Self {
        let mut clean = Self {
            up: String::new(),
            left: String::new(),
            down: String::new(),
            right: String::new(),
        };
        let mut chosen: Vec<Vec<HoverKey>> = Vec::new();
        for direction in HoverDirection::ALL {
            let mut keys: Vec<HoverKey> = Vec::new();
            for key in self.keys(direction) {
                if !chosen
                    .iter()
                    .flatten()
                    .chain(keys.iter())
                    .any(|owned| owned == &key)
                {
                    keys.push(key);
                }
            }
            chosen.push(keys);
        }
        for (index, direction) in HoverDirection::ALL.into_iter().enumerate() {
            let primary = HoverBindings::default().keys(direction)[0];
            if chosen[index].is_empty() {
                for (other, keys) in chosen.iter_mut().enumerate() {
                    if other != index {
                        keys.retain(|key| key != &primary);
                    }
                }
                chosen[index].push(primary);
            }
        }
        for (index, direction) in HoverDirection::ALL.into_iter().enumerate() {
            clean.set(
                direction,
                chosen[index]
                    .iter()
                    .map(|key| key.label())
                    .collect::<Vec<_>>()
                    .join(", "),
            );
        }
        debug_assert!(
            HoverDirection::ALL
                .into_iter()
                .all(|d| clean.validate_direction(d).is_ok())
        );
        clean
    }

    pub fn direction_for(&self, key: HoverKey) -> Option<HoverDirection> {
        HoverDirection::ALL
            .into_iter()
            .find(|direction| self.keys(*direction).contains(&key))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn defaults_bind_wasd_and_arrows_side_by_side() {
        let bindings = HoverBindings::default();
        assert_eq!(
            bindings.keys(HoverDirection::Up),
            vec![HoverKey::Char('W'), HoverKey::Up]
        );
        assert_eq!(
            bindings.keys(HoverDirection::Left),
            vec![HoverKey::Char('A'), HoverKey::Left]
        );
        assert_eq!(
            bindings.keys(HoverDirection::Down),
            vec![HoverKey::Char('S'), HoverKey::Down]
        );
        assert_eq!(
            bindings.keys(HoverDirection::Right),
            vec![HoverKey::Char('D'), HoverKey::Right]
        );
    }
    #[test]
    fn edits_are_all_four_way_and_reject_conflicts() {
        let mut bindings = HoverBindings::default();
        bindings
            .replace_checked(HoverDirection::Up, "I, Up")
            .unwrap();
        assert_eq!(
            bindings.direction_for(HoverKey::Char('I')),
            Some(HoverDirection::Up)
        );
        assert!(bindings.replace_checked(HoverDirection::Up, "A").is_err());
        assert!(bindings.replace_checked(HoverDirection::Up, "").is_err());
        assert!(
            bindings
                .replace_checked(HoverDirection::Up, "Command")
                .is_err()
        );
        assert_eq!(
            bindings.keys(HoverDirection::Up),
            vec![HoverKey::Char('I'), HoverKey::Up]
        );
    }
    #[test]
    fn saved_conflicts_are_deterministically_sanitized() {
        let raw = HoverBindings {
            up: "W".into(),
            left: "W".into(),
            down: "S".into(),
            right: "D".into(),
        };
        let clean = raw.sanitized();
        let keys: Vec<_> = HoverDirection::ALL
            .into_iter()
            .flat_map(|d| clean.keys(d))
            .collect();
        let unique: std::collections::HashSet<_> = keys.iter().copied().collect();
        assert_eq!(keys.len(), unique.len());
        assert_eq!(clean.keys(HoverDirection::Left), vec![HoverKey::Char('A')]);
    }

    #[test]
    fn exhausted_pool_keeps_every_direction_usable() {
        let raw = HoverBindings {
            up: "W, A, S, D, Up, Left, Down, Right".into(),
            left: "W, A, S, D, Up, Left, Down, Right".into(),
            down: String::new(),
            right: "garbage".into(),
        };
        let clean = raw.sanitized();
        for direction in HoverDirection::ALL {
            assert!(clean.validate_direction(direction).is_ok(), "{direction:?}");
        }
        let keys: Vec<_> = HoverDirection::ALL
            .into_iter()
            .flat_map(|d| clean.keys(d))
            .collect();
        let unique: std::collections::HashSet<_> = keys.iter().copied().collect();
        assert_eq!(keys.len(), unique.len());
    }
}
