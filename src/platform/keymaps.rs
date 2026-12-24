//! Pure, cross-platform keycode translation tables for Windows (Win32 VK) and Linux (evdev / X11).
//! Compiled and unit-tested on every OS so key mappings stay verified everywhere.

use crate::core::keys::{LogicalKey, ModifierKey};

/// Maps a Win32 virtual-key code (`VK_*`) to a side-specific `ModifierKey`.
pub const fn windows_vk_to_modifier(vk: u32) -> Option<ModifierKey> {
    match vk {
        0x5B => Some(ModifierKey::LeftCommand),  // VK_LWIN
        0x5C => Some(ModifierKey::RightCommand), // VK_RWIN
        0xA4 => Some(ModifierKey::LeftOption),   // VK_LMENU
        0xA5 => Some(ModifierKey::RightOption),  // VK_RMENU
        0xA2 => Some(ModifierKey::LeftControl),  // VK_LCONTROL
        0xA3 => Some(ModifierKey::RightControl), // VK_RCONTROL
        _ => None,
    }
}

/// Maps a Win32 virtual-key code (`VK_*`) to `LogicalKey`.
pub const fn windows_vk_to_logical(vk: u32) -> LogicalKey {
    match vk {
        0x41 => LogicalKey::A,
        0x42 => LogicalKey::B,
        0x43 => LogicalKey::C,
        0x44 => LogicalKey::D,
        0x45 => LogicalKey::E,
        0x46 => LogicalKey::F,
        0x47 => LogicalKey::G,
        0x48 => LogicalKey::H,
        0x49 => LogicalKey::I,
        0x4A => LogicalKey::J,
        0x4B => LogicalKey::K,
        0x4C => LogicalKey::L,
        0x4D => LogicalKey::M,
        0x4E => LogicalKey::N,
        0x4F => LogicalKey::O,
        0x50 => LogicalKey::P,
        0x51 => LogicalKey::Q,
        0x52 => LogicalKey::R,
        0x53 => LogicalKey::S,
        0x54 => LogicalKey::T,
        0x55 => LogicalKey::U,
        0x56 => LogicalKey::V,
        0x57 => LogicalKey::W,
        0x58 => LogicalKey::X,
        0x59 => LogicalKey::Y,
        0x5A => LogicalKey::Z,
        0xBA => LogicalKey::Semicolon, // VK_OEM_1
        0xBC => LogicalKey::Comma,     // VK_OEM_COMMA
        0xBE => LogicalKey::Period,    // VK_OEM_PERIOD
        0xBF => LogicalKey::Slash,     // VK_OEM_2
        0x30 => LogicalKey::Digit0,
        0x31 => LogicalKey::Digit1,
        0x32 => LogicalKey::Digit2,
        0x33 => LogicalKey::Digit3,
        0x34 => LogicalKey::Digit4,
        0x35 => LogicalKey::Digit5,
        0x36 => LogicalKey::Digit6,
        0x37 => LogicalKey::Digit7,
        0x38 => LogicalKey::Digit8,
        0x39 => LogicalKey::Digit9,
        0x26 => LogicalKey::ArrowUp,      // VK_UP
        0x28 => LogicalKey::ArrowDown,    // VK_DOWN
        0x25 => LogicalKey::ArrowLeft,    // VK_LEFT
        0x27 => LogicalKey::ArrowRight,   // VK_RIGHT
        0x20 => LogicalKey::Space,        // VK_SPACE
        0x08 => LogicalKey::Backspace,    // VK_BACK
        0x1B => LogicalKey::Escape,       // VK_ESCAPE
        0x0D => LogicalKey::Enter,        // VK_RETURN
        0x09 => LogicalKey::Tab,          // VK_TAB
        0x2E => LogicalKey::Delete,       // VK_DELETE
        0x24 => LogicalKey::Home,         // VK_HOME
        0x23 => LogicalKey::End,          // VK_END
        0x21 => LogicalKey::PageUp,       // VK_PRIOR
        0x22 => LogicalKey::PageDown,     // VK_NEXT
        0xBD => LogicalKey::Minus,        // VK_OEM_MINUS
        0xBB => LogicalKey::Equal,        // VK_OEM_PLUS
        0xDB => LogicalKey::LeftBracket,  // VK_OEM_4
        0xDD => LogicalKey::RightBracket, // VK_OEM_6
        0xDC => LogicalKey::Backslash,    // VK_OEM_5
        0xDE => LogicalKey::Apostrophe,   // VK_OEM_7
        0xC0 => LogicalKey::Grave,        // VK_OEM_3
        0x70 => LogicalKey::F1,
        0x71 => LogicalKey::F2,
        0x72 => LogicalKey::F3,
        0x73 => LogicalKey::F4,
        0x74 => LogicalKey::F5,
        0x75 => LogicalKey::F6,
        0x76 => LogicalKey::F7,
        0x77 => LogicalKey::F8,
        0x78 => LogicalKey::F9,
        0x79 => LogicalKey::F10,
        0x7A => LogicalKey::F11,
        0x7B => LogicalKey::F12,
        _ => LogicalKey::Other,
    }
}

/// Maps a Linux `evdev` keycode (`input-event-codes.h`) to a side-specific `ModifierKey`.
pub const fn linux_evdev_to_modifier(code: u16) -> Option<ModifierKey> {
    match code {
        125 => Some(ModifierKey::LeftCommand),  // KEY_LEFTMETA
        126 => Some(ModifierKey::RightCommand), // KEY_RIGHTMETA
        56 => Some(ModifierKey::LeftOption),    // KEY_LEFTALT
        100 => Some(ModifierKey::RightOption),  // KEY_RIGHTALT
        29 => Some(ModifierKey::LeftControl),   // KEY_LEFTCTRL
        97 => Some(ModifierKey::RightControl),  // KEY_RIGHTCTRL
        _ => None,
    }
}

/// Maps a Linux `evdev` keycode (`input-event-codes.h`) to `LogicalKey`.
/// Note: Standard X11/XKB evdev keycodes are simply `evdev_code + 8`.
pub const fn linux_evdev_to_logical(code: u16) -> LogicalKey {
    match code {
        1 => LogicalKey::Escape,
        2 => LogicalKey::Digit1,
        3 => LogicalKey::Digit2,
        4 => LogicalKey::Digit3,
        5 => LogicalKey::Digit4,
        6 => LogicalKey::Digit5,
        7 => LogicalKey::Digit6,
        8 => LogicalKey::Digit7,
        9 => LogicalKey::Digit8,
        10 => LogicalKey::Digit9,
        11 => LogicalKey::Digit0,
        12 => LogicalKey::Minus,
        13 => LogicalKey::Equal,
        14 => LogicalKey::Backspace,
        15 => LogicalKey::Tab,
        16 => LogicalKey::Q,
        17 => LogicalKey::W,
        18 => LogicalKey::E,
        19 => LogicalKey::R,
        20 => LogicalKey::T,
        21 => LogicalKey::Y,
        22 => LogicalKey::U,
        23 => LogicalKey::I,
        24 => LogicalKey::O,
        25 => LogicalKey::P,
        26 => LogicalKey::LeftBracket,
        27 => LogicalKey::RightBracket,
        28 => LogicalKey::Enter,
        30 => LogicalKey::A,
        31 => LogicalKey::S,
        32 => LogicalKey::D,
        33 => LogicalKey::F,
        34 => LogicalKey::G,
        35 => LogicalKey::H,
        36 => LogicalKey::J,
        37 => LogicalKey::K,
        38 => LogicalKey::L,
        39 => LogicalKey::Semicolon,
        40 => LogicalKey::Apostrophe,
        41 => LogicalKey::Grave,
        43 => LogicalKey::Backslash,
        44 => LogicalKey::Z,
        45 => LogicalKey::X,
        46 => LogicalKey::C,
        47 => LogicalKey::V,
        48 => LogicalKey::B,
        49 => LogicalKey::N,
        50 => LogicalKey::M,
        51 => LogicalKey::Comma,
        52 => LogicalKey::Period,
        53 => LogicalKey::Slash,
        57 => LogicalKey::Space,
        59 => LogicalKey::F1,
        60 => LogicalKey::F2,
        61 => LogicalKey::F3,
        62 => LogicalKey::F4,
        63 => LogicalKey::F5,
        64 => LogicalKey::F6,
        65 => LogicalKey::F7,
        66 => LogicalKey::F8,
        67 => LogicalKey::F9,
        68 => LogicalKey::F10,
        87 => LogicalKey::F11,
        88 => LogicalKey::F12,
        102 => LogicalKey::Home,
        103 => LogicalKey::ArrowUp,
        104 => LogicalKey::PageUp,
        105 => LogicalKey::ArrowLeft,
        106 => LogicalKey::ArrowRight,
        107 => LogicalKey::End,
        108 => LogicalKey::ArrowDown,
        109 => LogicalKey::PageDown,
        111 => LogicalKey::Delete,
        _ => LogicalKey::Other,
    }
}

/// Maps an X11 evdev-driver keycode (`evdev + 8`) to `ModifierKey`.
pub const fn x11_keycode_to_modifier(x11_code: u32) -> Option<ModifierKey> {
    if x11_code < 8 || x11_code > u16::MAX as u32 {
        return None;
    }
    linux_evdev_to_modifier((x11_code - 8) as u16)
}

/// Maps an X11 evdev-driver keycode (`evdev + 8`) to `LogicalKey`.
pub const fn x11_keycode_to_logical(x11_code: u32) -> LogicalKey {
    if x11_code < 8 || x11_code > u16::MAX as u32 {
        return LogicalKey::Other;
    }
    linux_evdev_to_logical((x11_code - 8) as u16)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_keymap_covers_modifiers_grid_and_arrows() {
        assert_eq!(windows_vk_to_modifier(0x5B), Some(ModifierKey::LeftCommand));
        assert_eq!(
            windows_vk_to_modifier(0x5C),
            Some(ModifierKey::RightCommand)
        );
        assert_eq!(windows_vk_to_modifier(0xA4), Some(ModifierKey::LeftOption));
        assert_eq!(windows_vk_to_modifier(0xA5), Some(ModifierKey::RightOption));
        assert_eq!(windows_vk_to_modifier(0xA2), Some(ModifierKey::LeftControl));
        assert_eq!(
            windows_vk_to_modifier(0xA3),
            Some(ModifierKey::RightControl)
        );

        assert_eq!(windows_vk_to_logical(0x41), LogicalKey::A);
        assert_eq!(windows_vk_to_logical(0xBA), LogicalKey::Semicolon);
        assert_eq!(windows_vk_to_logical(0xBF), LogicalKey::Slash);
        assert_eq!(windows_vk_to_logical(0x20), LogicalKey::Space);
        assert_eq!(windows_vk_to_logical(0x08), LogicalKey::Backspace);
        assert_eq!(windows_vk_to_logical(0x1B), LogicalKey::Escape);
        assert_eq!(windows_vk_to_logical(0x26), LogicalKey::ArrowUp);
    }

    #[test]
    fn linux_evdev_and_x11_keymaps_match_with_offset_8() {
        assert_eq!(linux_evdev_to_modifier(125), Some(ModifierKey::LeftCommand));
        assert_eq!(x11_keycode_to_modifier(133), Some(ModifierKey::LeftCommand));
        assert_eq!(linux_evdev_to_modifier(56), Some(ModifierKey::LeftOption));
        assert_eq!(x11_keycode_to_modifier(64), Some(ModifierKey::LeftOption));

        assert_eq!(linux_evdev_to_logical(16), LogicalKey::Q);
        assert_eq!(x11_keycode_to_logical(24), LogicalKey::Q);
        assert_eq!(linux_evdev_to_logical(39), LogicalKey::Semicolon);
        assert_eq!(linux_evdev_to_logical(53), LogicalKey::Slash);
        assert_eq!(linux_evdev_to_logical(103), LogicalKey::ArrowUp);
    }
}
