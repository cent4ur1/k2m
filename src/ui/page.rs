//! Pages shown in the settings window.

/// The five sections of the settings window, in navigation order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    General,
    Appearance,
    Actions,
    Permissions,
    About,
}

impl Page {
    pub const ALL: [Self; 5] = [
        Self::General,
        Self::Appearance,
        Self::Actions,
        Self::Permissions,
        Self::About,
    ];

    pub const fn nav_label(self) -> &'static str {
        match self {
            Self::General => "General",
            Self::Appearance => "Appearance",
            Self::Actions => "Actions",
            Self::Permissions => "Permissions",
            Self::About => "About",
        }
    }

    pub const fn title(self) -> &'static str {
        match self {
            Self::General => "General",
            Self::Appearance => "Appearance",
            Self::Actions => "Actions",
            Self::Permissions => "Permissions",
            Self::About => "About Keyboard to Mouse",
        }
    }

    pub const fn subtitle(self) -> &'static str {
        match self {
            Self::General => {
                "Choose how Keyboard to Mouse wakes up, and try the grid on this display."
            }
            Self::Appearance => "Tune how the overlay looks without leaving your keyboard.",
            Self::Actions => "One coordinate, then one key. Here is everything you can press.",
            Self::Permissions => {
                "Keyboard to Mouse needs Accessibility access to watch keys and move the pointer."
            }
            Self::About => "A keyboard-driven pointer that meets you where the cursor already is.",
        }
    }

    /// Stable identifier used for widget ids and screenshot filenames.
    pub const fn slug(self) -> &'static str {
        match self {
            Self::General => "general",
            Self::Appearance => "appearance",
            Self::Actions => "actions",
            Self::Permissions => "permissions",
            Self::About => "about",
        }
    }
}
