//! Mouse actions that can follow a completed grid coordinate.

/// What K2M should do once both coordinate letters have been entered.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Action {
    LeftClick,
    RightClick,
    DoubleClick,
    TripleClick,
    MiddleClick,
    Back,
    Forward,
    MoveOnly,
}

impl Action {
    /// Click actions in the order they appear in the overlay legend.
    pub const CLICKS: [Self; 7] = [
        Self::LeftClick,
        Self::RightClick,
        Self::DoubleClick,
        Self::TripleClick,
        Self::MiddleClick,
        Self::Back,
        Self::Forward,
    ];

    /// Every action, including move-only, in display order.
    pub const ALL: [Self; 8] = [
        Self::LeftClick,
        Self::RightClick,
        Self::DoubleClick,
        Self::TripleClick,
        Self::MiddleClick,
        Self::Back,
        Self::Forward,
        Self::MoveOnly,
    ];

    /// The key shown on the keycap.
    pub const fn key(self) -> &'static str {
        match self {
            Self::LeftClick => "G",
            Self::RightClick => "H",
            Self::DoubleClick => "D",
            Self::TripleClick => "T",
            Self::MiddleClick => "M",
            Self::Back => "B",
            Self::Forward => "F",
            Self::MoveOnly => "Space",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::LeftClick => "Left click",
            Self::RightClick => "Right click",
            Self::DoubleClick => "Double click",
            Self::TripleClick => "Triple click",
            Self::MiddleClick => "Middle click",
            Self::Back => "Back",
            Self::Forward => "Forward",
            Self::MoveOnly => "Move pointer only",
        }
    }

    /// Short explanation used on the Actions settings page.
    pub const fn description(self) -> &'static str {
        match self {
            Self::LeftClick => "Primary click at the chosen cell.",
            Self::RightClick => "Secondary click at the chosen cell.",
            Self::DoubleClick => "Two quick primary clicks at the chosen cell.",
            Self::TripleClick => "Three quick primary clicks at the chosen cell.",
            Self::MiddleClick => "Middle mouse button click.",
            Self::Back => "Mouse button 4 — browser and Finder back.",
            Self::Forward => "Mouse button 5 — browser and Finder forward.",
            Self::MoveOnly => "Glide the pointer to the cell without clicking.",
        }
    }

    /// Letter-triggered actions. Letters are only treated as actions after both
    /// coordinate letters are already chosen, so they never clash with A–Z.
    pub fn from_letter(letter: char) -> Option<Self> {
        match letter.to_ascii_uppercase() {
            'G' => Some(Self::LeftClick),
            'H' => Some(Self::RightClick),
            'D' => Some(Self::DoubleClick),
            'T' => Some(Self::TripleClick),
            'M' => Some(Self::MiddleClick),
            'B' => Some(Self::Back),
            'F' => Some(Self::Forward),
            _ => None,
        }
    }

    /// Actions available on a key that is not a letter.
    pub const fn from_non_letter_key() -> Self {
        Self::MoveOnly
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn action_letters_are_unique() {
        let mut keys: Vec<char> = Action::ALL
            .iter()
            .filter(|action| **action != Action::MoveOnly)
            .map(|action| action.key().chars().next().unwrap())
            .collect();
        keys.sort_unstable();
        keys.dedup();
        assert_eq!(keys.len(), 7);
    }

    #[test]
    fn g_and_h_are_left_and_right_click() {
        assert_eq!(Action::from_letter('g'), Some(Action::LeftClick));
        assert_eq!(Action::from_letter('G'), Some(Action::LeftClick));
        assert_eq!(Action::from_letter('h'), Some(Action::RightClick));
        assert_eq!(Action::from_letter('H'), Some(Action::RightClick));
        assert_eq!(Action::from_letter('r'), None);
        assert_eq!(Action::from_letter('a'), None);
    }

    #[test]
    fn all_click_letters_resolve() {
        for action in Action::CLICKS {
            let letter = action.key().chars().next().unwrap();
            assert_eq!(Action::from_letter(letter), Some(action));
        }
    }
}
