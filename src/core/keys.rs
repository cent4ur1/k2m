use serde::{Deserialize, Serialize};

/// Operating system family for displaying platform-native modifier names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OsKind {
    MacOs,
    Windows,
    Linux,
}

impl OsKind {
    pub const fn current() -> Self {
        #[cfg(target_os = "macos")]
        {
            Self::MacOs
        }
        #[cfg(target_os = "windows")]
        {
            Self::Windows
        }
        #[cfg(not(any(target_os = "macos", target_os = "windows")))]
        {
            Self::Linux
        }
    }
}

/// Modifier key family (Command/Super, Option/Alt, or Control).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum ModifierFamily {
    Command,
    Option,
    Control,
}

impl ModifierFamily {
    pub const ALL: [Self; 3] = [Self::Command, Self::Option, Self::Control];

    pub const fn label(self, os: OsKind) -> &'static str {
        match (self, os) {
            (Self::Command, OsKind::MacOs) => "Command",
            (Self::Command, OsKind::Windows) => "Win",
            (Self::Command, OsKind::Linux) => "Super",
            (Self::Option, OsKind::MacOs) => "Option",
            (Self::Option, OsKind::Windows | OsKind::Linux) => "Alt",
            (Self::Control, OsKind::MacOs) => "Control",
            (Self::Control, OsKind::Windows | OsKind::Linux) => "Ctrl",
        }
    }

    pub const fn left(self) -> ModifierKey {
        match self {
            Self::Command => ModifierKey::LeftCommand,
            Self::Option => ModifierKey::LeftOption,
            Self::Control => ModifierKey::LeftControl,
        }
    }

    pub const fn right(self) -> ModifierKey {
        match self {
            Self::Command => ModifierKey::RightCommand,
            Self::Option => ModifierKey::RightOption,
            Self::Control => ModifierKey::RightControl,
        }
    }
}

/// Side of a modifier key on the keyboard.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum ModifierSide {
    Left,
    Right,
}

/// A specific left or right modifier key that can serve as a solo-tap hotkey.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum ModifierKey {
    LeftCommand,
    RightCommand,
    LeftOption,
    RightOption,
    LeftControl,
    RightControl,
}

impl ModifierKey {
    pub const ALL: [Self; 6] = [
        Self::LeftCommand,
        Self::RightCommand,
        Self::LeftOption,
        Self::RightOption,
        Self::LeftControl,
        Self::RightControl,
    ];

    pub const fn family(self) -> ModifierFamily {
        match self {
            Self::LeftCommand | Self::RightCommand => ModifierFamily::Command,
            Self::LeftOption | Self::RightOption => ModifierFamily::Option,
            Self::LeftControl | Self::RightControl => ModifierFamily::Control,
        }
    }

    pub const fn side(self) -> ModifierSide {
        match self {
            Self::LeftCommand | Self::LeftOption | Self::LeftControl => ModifierSide::Left,
            Self::RightCommand | Self::RightOption | Self::RightControl => ModifierSide::Right,
        }
    }

    pub const fn label(self, os: OsKind) -> &'static str {
        match (self, os) {
            (Self::LeftCommand, OsKind::MacOs) => "Left Command",
            (Self::RightCommand, OsKind::MacOs) => "Right Command",
            (Self::LeftCommand, OsKind::Windows) => "Left Win",
            (Self::RightCommand, OsKind::Windows) => "Right Win",
            (Self::LeftCommand, OsKind::Linux) => "Left Super",
            (Self::RightCommand, OsKind::Linux) => "Right Super",
            (Self::LeftOption, OsKind::MacOs) => "Left Option",
            (Self::RightOption, OsKind::MacOs) => "Right Option",
            (Self::LeftOption, OsKind::Windows | OsKind::Linux) => "Left Alt",
            (Self::RightOption, OsKind::Windows | OsKind::Linux) => "Right Alt",
            (Self::LeftControl, OsKind::MacOs) => "Left Control",
            (Self::RightControl, OsKind::MacOs) => "Right Control",
            (Self::LeftControl, OsKind::Windows | OsKind::Linux) => "Left Ctrl",
            (Self::RightControl, OsKind::Windows | OsKind::Linux) => "Right Ctrl",
        }
    }
}

/// Discrete mouse button for press/release drag control.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MouseButton {
    Left,
    Right,
}

/// Mouse actions triggered after selecting a target in Grid mode or during Hover mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MouseAction {
    LeftClick,
    RightClick,
    DoubleClick,
    TripleClick,
    MiddleClick,
    Back,
    Forward,
    MoveOnly,
}

/// Cardinal movement directions in Hover mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum HoverDirection {
    Up,
    Down,
    Left,
    Right,
}

impl HoverDirection {
    pub const ALL: [Self; 4] = [Self::Up, Self::Down, Self::Left, Self::Right];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Up => "Up",
            Self::Down => "Down",
            Self::Left => "Left",
            Self::Right => "Right",
        }
    }
}

/// Platform-independent logical key identity (US-QWERTY physical layout positions).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum LogicalKey {
    A,
    B,
    C,
    D,
    E,
    F,
    G,
    H,
    I,
    J,
    K,
    L,
    M,
    N,
    O,
    P,
    Q,
    R,
    S,
    T,
    U,
    V,
    W,
    X,
    Y,
    Z,
    Semicolon,
    Comma,
    Period,
    Slash,
    Digit0,
    Digit1,
    Digit2,
    Digit3,
    Digit4,
    Digit5,
    Digit6,
    Digit7,
    Digit8,
    Digit9,
    ArrowUp,
    ArrowDown,
    ArrowLeft,
    ArrowRight,
    Space,
    Backspace,
    Escape,
    Enter,
    Tab,
    Delete,
    Home,
    End,
    PageUp,
    PageDown,
    Minus,
    Equal,
    LeftBracket,
    RightBracket,
    Backslash,
    Apostrophe,
    Grave,
    F1,
    F2,
    F3,
    F4,
    F5,
    F6,
    F7,
    F8,
    F9,
    F10,
    F11,
    F12,
    Other,
}

impl LogicalKey {
    /// Column key mapping: `A S D F G H J K L ;` -> 0..10.
    pub const fn as_column_index(self) -> Option<usize> {
        match self {
            Self::A => Some(0),
            Self::S => Some(1),
            Self::D => Some(2),
            Self::F => Some(3),
            Self::G => Some(4),
            Self::H => Some(5),
            Self::J => Some(6),
            Self::K => Some(7),
            Self::L => Some(8),
            Self::Semicolon => Some(9),
            _ => None,
        }
    }

    /// Row key mapping (30 rows in keyboard order: Q..P, A..;, Z../) -> 0..30.
    pub const fn as_row_index(self) -> Option<usize> {
        match self {
            Self::Q => Some(0),
            Self::W => Some(1),
            Self::E => Some(2),
            Self::R => Some(3),
            Self::T => Some(4),
            Self::Y => Some(5),
            Self::U => Some(6),
            Self::I => Some(7),
            Self::O => Some(8),
            Self::P => Some(9),
            Self::A => Some(10),
            Self::S => Some(11),
            Self::D => Some(12),
            Self::F => Some(13),
            Self::G => Some(14),
            Self::H => Some(15),
            Self::J => Some(16),
            Self::K => Some(17),
            Self::L => Some(18),
            Self::Semicolon => Some(19),
            Self::Z => Some(20),
            Self::X => Some(21),
            Self::C => Some(22),
            Self::V => Some(23),
            Self::B => Some(24),
            Self::N => Some(25),
            Self::M => Some(26),
            Self::Comma => Some(27),
            Self::Period => Some(28),
            Self::Slash => Some(29),
            _ => None,
        }
    }

    /// Sub-grid 10x3 mapping matching the keyboard layout:
    /// - Row 0: Q W E R T Y U I O P
    /// - Row 1: A S D F G H J K L ;
    /// - Row 2: Z X C V B N M , . /
    pub const fn as_subgrid_coord(self) -> Option<(usize, usize)> {
        match self.as_row_index() {
            Some(idx) => Some((idx % 10, idx / 10)),
            None => None,
        }
    }

    /// Action key mapping in Standard click mode after 3 selection keys.
    pub const fn as_standard_action(self) -> Option<MouseAction> {
        match self {
            Self::G => Some(MouseAction::LeftClick),
            Self::H => Some(MouseAction::RightClick),
            Self::B => Some(MouseAction::MiddleClick),
            Self::D => Some(MouseAction::DoubleClick),
            Self::T => Some(MouseAction::TripleClick),
            Self::V => Some(MouseAction::Back),
            Self::F => Some(MouseAction::Forward),
            Self::Space => Some(MouseAction::MoveOnly),
            _ => None,
        }
    }

    /// Action key mapping in Hover mode (`G` left-click, `H` right-click, `B` middle-click).
    pub const fn as_hover_action(self) -> Option<MouseAction> {
        match self {
            Self::G => Some(MouseAction::LeftClick),
            Self::H => Some(MouseAction::RightClick),
            Self::B => Some(MouseAction::MiddleClick),
            _ => None,
        }
    }

    /// Human-readable short display label for Settings UI.
    pub const fn display_label(self) -> &'static str {
        match self {
            Self::A => "A",
            Self::B => "B",
            Self::C => "C",
            Self::D => "D",
            Self::E => "E",
            Self::F => "F",
            Self::G => "G",
            Self::H => "H",
            Self::I => "I",
            Self::J => "J",
            Self::K => "K",
            Self::L => "L",
            Self::M => "M",
            Self::N => "N",
            Self::O => "O",
            Self::P => "P",
            Self::Q => "Q",
            Self::R => "R",
            Self::S => "S",
            Self::T => "T",
            Self::U => "U",
            Self::V => "V",
            Self::W => "W",
            Self::X => "X",
            Self::Y => "Y",
            Self::Z => "Z",
            Self::Semicolon => ";",
            Self::Comma => ",",
            Self::Period => ".",
            Self::Slash => "/",
            Self::Digit0 => "0",
            Self::Digit1 => "1",
            Self::Digit2 => "2",
            Self::Digit3 => "3",
            Self::Digit4 => "4",
            Self::Digit5 => "5",
            Self::Digit6 => "6",
            Self::Digit7 => "7",
            Self::Digit8 => "8",
            Self::Digit9 => "9",
            Self::ArrowUp => "Up Arrow",
            Self::ArrowDown => "Down Arrow",
            Self::ArrowLeft => "Left Arrow",
            Self::ArrowRight => "Right Arrow",
            Self::Space => "Space",
            Self::Backspace => "Backspace",
            Self::Escape => "Esc",
            Self::Enter => "Enter",
            Self::Tab => "Tab",
            Self::Delete => "Delete",
            Self::Home => "Home",
            Self::End => "End",
            Self::PageUp => "Page Up",
            Self::PageDown => "Page Down",
            Self::Minus => "-",
            Self::Equal => "=",
            Self::LeftBracket => "[",
            Self::RightBracket => "]",
            Self::Backslash => "\\",
            Self::Apostrophe => "'",
            Self::Grave => "`",
            Self::F1 => "F1",
            Self::F2 => "F2",
            Self::F3 => "F3",
            Self::F4 => "F4",
            Self::F5 => "F5",
            Self::F6 => "F6",
            Self::F7 => "F7",
            Self::F8 => "F8",
            Self::F9 => "F9",
            Self::F10 => "F10",
            Self::F11 => "F11",
            Self::F12 => "F12",
            Self::Other => "Unknown",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn column_keys_map_exact_ten_keys() {
        let expected = [
            LogicalKey::A,
            LogicalKey::S,
            LogicalKey::D,
            LogicalKey::F,
            LogicalKey::G,
            LogicalKey::H,
            LogicalKey::J,
            LogicalKey::K,
            LogicalKey::L,
            LogicalKey::Semicolon,
        ];
        for (i, key) in expected.iter().enumerate() {
            assert_eq!(key.as_column_index(), Some(i));
        }
        assert_eq!(LogicalKey::Q.as_column_index(), None);
        assert_eq!(LogicalKey::Slash.as_column_index(), None);
    }

    #[test]
    fn subgrid_matches_keyboard_rows() {
        assert_eq!(LogicalKey::Q.as_subgrid_coord(), Some((0, 0)));
        assert_eq!(LogicalKey::P.as_subgrid_coord(), Some((9, 0)));
        assert_eq!(LogicalKey::A.as_subgrid_coord(), Some((0, 1)));
        assert_eq!(LogicalKey::Semicolon.as_subgrid_coord(), Some((9, 1)));
        assert_eq!(LogicalKey::Z.as_subgrid_coord(), Some((0, 2)));
        assert_eq!(LogicalKey::Slash.as_subgrid_coord(), Some((9, 2)));
        assert_eq!(LogicalKey::Space.as_subgrid_coord(), None);
    }

    #[test]
    fn standard_action_keys_cover_all_spec_actions() {
        assert_eq!(
            LogicalKey::G.as_standard_action(),
            Some(MouseAction::LeftClick)
        );
        assert_eq!(
            LogicalKey::H.as_standard_action(),
            Some(MouseAction::RightClick)
        );
        assert_eq!(
            LogicalKey::D.as_standard_action(),
            Some(MouseAction::DoubleClick)
        );
        assert_eq!(
            LogicalKey::T.as_standard_action(),
            Some(MouseAction::TripleClick)
        );
        assert_eq!(
            LogicalKey::B.as_standard_action(),
            Some(MouseAction::MiddleClick)
        );
        assert_eq!(LogicalKey::V.as_standard_action(), Some(MouseAction::Back));
        assert_eq!(
            LogicalKey::F.as_standard_action(),
            Some(MouseAction::Forward)
        );
        assert_eq!(
            LogicalKey::Space.as_standard_action(),
            Some(MouseAction::MoveOnly)
        );
        assert_eq!(LogicalKey::Q.as_standard_action(), None);
        assert_eq!(
            LogicalKey::B.as_hover_action(),
            Some(MouseAction::MiddleClick)
        );
    }

    #[test]
    fn modifier_family_produces_matching_sides() {
        for family in ModifierFamily::ALL {
            assert_eq!(family.left().family(), family);
            assert_eq!(family.left().side(), ModifierSide::Left);
            assert_eq!(family.right().family(), family);
            assert_eq!(family.right().side(), ModifierSide::Right);
        }
    }
}
