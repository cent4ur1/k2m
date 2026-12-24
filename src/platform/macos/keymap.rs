//! macOS virtual keycode and modifier flag translation to pure `core::keys` types.

use crate::core::keys::{LogicalKey, ModifierKey};

// Device-specific modifier flag masks from IOKit/hidsystem/IOLLEvent.h.
const NX_DEVICELCTLKEYMASK: u64 = 0x0000_0001;
const NX_DEVICERCTLKEYMASK: u64 = 0x0000_2000;
const NX_DEVICELCMDKEYMASK: u64 = 0x0000_0008;
const NX_DEVICERCMDKEYMASK: u64 = 0x0000_0010;
const NX_DEVICELALTKEYMASK: u64 = 0x0000_0020;
const NX_DEVICERALTKEYMASK: u64 = 0x0000_0040;

const GENERAL_CTL_MASK: u64 = 0x0004_0000;
const GENERAL_ALT_MASK: u64 = 0x0008_0000;
const GENERAL_CMD_MASK: u64 = 0x0010_0000;

/// Maps a macOS hardware virtual keycode (`kCGKeyboardEventKeycode`) to a solo-tap `ModifierKey`.
pub const fn modifier_from_keycode(keycode: u16) -> Option<ModifierKey> {
    match keycode {
        55 => Some(ModifierKey::LeftCommand),
        54 => Some(ModifierKey::RightCommand),
        58 => Some(ModifierKey::LeftOption),
        61 => Some(ModifierKey::RightOption),
        59 => Some(ModifierKey::LeftControl),
        62 => Some(ModifierKey::RightControl),
        _ => None,
    }
}

/// Determines whether `modifier` is currently pressed given raw `CGEventFlags` bits.
pub const fn is_modifier_down(modifier: ModifierKey, raw_flags: u64) -> bool {
    let (device_mask, general_mask) = match modifier {
        ModifierKey::LeftCommand => (NX_DEVICELCMDKEYMASK, GENERAL_CMD_MASK),
        ModifierKey::RightCommand => (NX_DEVICERCMDKEYMASK, GENERAL_CMD_MASK),
        ModifierKey::LeftOption => (NX_DEVICELALTKEYMASK, GENERAL_ALT_MASK),
        ModifierKey::RightOption => (NX_DEVICERALTKEYMASK, GENERAL_ALT_MASK),
        ModifierKey::LeftControl => (NX_DEVICELCTLKEYMASK, GENERAL_CTL_MASK),
        ModifierKey::RightControl => (NX_DEVICERCTLKEYMASK, GENERAL_CTL_MASK),
    };
    if (raw_flags & device_mask) != 0 {
        return true;
    }
    // Fallback when a synthetic keyboard does not set device-specific lower-16 flag bits.
    let any_device_bits = raw_flags & 0xFFFF;
    any_device_bits == 0 && (raw_flags & general_mask) != 0
}

/// Maps a macOS hardware virtual keycode (US-QWERTY physical layout) to `LogicalKey`.
pub const fn logical_key_from_keycode(keycode: u16) -> LogicalKey {
    match keycode {
        0 => LogicalKey::A,
        1 => LogicalKey::S,
        2 => LogicalKey::D,
        3 => LogicalKey::F,
        4 => LogicalKey::H,
        5 => LogicalKey::G,
        6 => LogicalKey::Z,
        7 => LogicalKey::X,
        8 => LogicalKey::C,
        9 => LogicalKey::V,
        11 => LogicalKey::B,
        12 => LogicalKey::Q,
        13 => LogicalKey::W,
        14 => LogicalKey::E,
        15 => LogicalKey::R,
        16 => LogicalKey::Y,
        17 => LogicalKey::T,
        18 => LogicalKey::Digit1,
        19 => LogicalKey::Digit2,
        20 => LogicalKey::Digit3,
        21 => LogicalKey::Digit4,
        22 => LogicalKey::Digit6,
        23 => LogicalKey::Digit5,
        24 => LogicalKey::Equal,
        25 => LogicalKey::Digit9,
        26 => LogicalKey::Digit7,
        27 => LogicalKey::Minus,
        28 => LogicalKey::Digit8,
        29 => LogicalKey::Digit0,
        30 => LogicalKey::RightBracket,
        31 => LogicalKey::O,
        32 => LogicalKey::U,
        33 => LogicalKey::LeftBracket,
        34 => LogicalKey::I,
        35 => LogicalKey::P,
        36 => LogicalKey::Enter,
        37 => LogicalKey::L,
        38 => LogicalKey::J,
        39 => LogicalKey::Apostrophe,
        40 => LogicalKey::K,
        41 => LogicalKey::Semicolon,
        42 => LogicalKey::Backslash,
        43 => LogicalKey::Comma,
        44 => LogicalKey::Slash,
        45 => LogicalKey::N,
        46 => LogicalKey::M,
        47 => LogicalKey::Period,
        48 => LogicalKey::Tab,
        49 => LogicalKey::Space,
        50 => LogicalKey::Grave,
        51 => LogicalKey::Backspace,
        53 => LogicalKey::Escape,
        96 => LogicalKey::F5,
        97 => LogicalKey::F6,
        98 => LogicalKey::F7,
        99 => LogicalKey::F3,
        100 => LogicalKey::F8,
        101 => LogicalKey::F9,
        103 => LogicalKey::F11,
        109 => LogicalKey::F10,
        111 => LogicalKey::F12,
        115 => LogicalKey::Home,
        116 => LogicalKey::PageUp,
        117 => LogicalKey::Delete,
        118 => LogicalKey::F4,
        119 => LogicalKey::End,
        120 => LogicalKey::F2,
        121 => LogicalKey::PageDown,
        122 => LogicalKey::F1,
        123 => LogicalKey::ArrowLeft,
        124 => LogicalKey::ArrowRight,
        125 => LogicalKey::ArrowDown,
        126 => LogicalKey::ArrowUp,
        _ => LogicalKey::Other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_all_six_side_specific_modifiers() {
        assert_eq!(modifier_from_keycode(55), Some(ModifierKey::LeftCommand));
        assert_eq!(modifier_from_keycode(54), Some(ModifierKey::RightCommand));
        assert_eq!(modifier_from_keycode(58), Some(ModifierKey::LeftOption));
        assert_eq!(modifier_from_keycode(61), Some(ModifierKey::RightOption));
        assert_eq!(modifier_from_keycode(59), Some(ModifierKey::LeftControl));
        assert_eq!(modifier_from_keycode(62), Some(ModifierKey::RightControl));
        assert_eq!(modifier_from_keycode(0), None);
    }

    #[test]
    fn detects_device_specific_modifier_down_and_up() {
        assert!(is_modifier_down(
            ModifierKey::LeftCommand,
            GENERAL_CMD_MASK | NX_DEVICELCMDKEYMASK
        ));
        assert!(!is_modifier_down(
            ModifierKey::RightCommand,
            GENERAL_CMD_MASK | NX_DEVICELCMDKEYMASK
        ));
        assert!(is_modifier_down(
            ModifierKey::RightOption,
            GENERAL_ALT_MASK | NX_DEVICERALTKEYMASK
        ));
    }

    #[test]
    fn maps_core_grid_and_navigation_keycodes() {
        assert_eq!(logical_key_from_keycode(0), LogicalKey::A);
        assert_eq!(logical_key_from_keycode(41), LogicalKey::Semicolon);
        assert_eq!(logical_key_from_keycode(12), LogicalKey::Q);
        assert_eq!(logical_key_from_keycode(44), LogicalKey::Slash);
        assert_eq!(logical_key_from_keycode(49), LogicalKey::Space);
        assert_eq!(logical_key_from_keycode(51), LogicalKey::Backspace);
        assert_eq!(logical_key_from_keycode(53), LogicalKey::Escape);
        assert_eq!(logical_key_from_keycode(126), LogicalKey::ArrowUp);
    }
}
