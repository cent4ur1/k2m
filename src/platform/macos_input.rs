//! Pure input policy for the macOS event tap.
//!
//! Keeping modifier recognition and hover-motion transitions here makes the
//! side-sensitive rules exercisable without a live CoreGraphics event tap.

use std::collections::HashSet;

use crate::config::{ClickButton, ClickMode, Hotkey};
use crate::hover::HoverDirection;

// Hardware virtual key codes. The sides of a modifier have distinct codes,
// whereas CGEventFlags only report the modifier family.
pub const LEFT_SHIFT: u16 = 56;
pub const RIGHT_SHIFT: u16 = 60;
pub const LEFT_COMMAND: u16 = 55;
pub const RIGHT_COMMAND: u16 = 54;
pub const LEFT_OPTION: u16 = 58;
pub const RIGHT_OPTION: u16 = 61;
pub const LEFT_CONTROL: u16 = 59;
pub const RIGHT_CONTROL: u16 = 62;
#[cfg(test)]
pub const CAPS_LOCK: u16 = 57;
pub const FUNCTION: u16 = 63;

// CGEventFlags bits (modifier families only).
const SHIFT_FLAG: u64 = 0x0002_0000;
const CONTROL_FLAG: u64 = 0x0004_0000;
const OPTION_FLAG: u64 = 0x0008_0000;
const COMMAND_FLAG: u64 = 0x0010_0000;
const FUNCTION_FLAG: u64 = 0x0080_0000;
const RELEVANT_FLAGS: u64 = SHIFT_FLAG | CONTROL_FLAG | OPTION_FLAG | COMMAND_FLAG | FUNCTION_FLAG;

// Bit indices in ModifierGesture::held.
const B_LEFT_COMMAND: u16 = 1 << 0;
const B_RIGHT_COMMAND: u16 = 1 << 1;
const B_LEFT_OPTION: u16 = 1 << 2;
const B_RIGHT_OPTION: u16 = 1 << 3;
const B_LEFT_CONTROL: u16 = 1 << 4;
const B_RIGHT_CONTROL: u16 = 1 << 5;
const B_LEFT_SHIFT: u16 = 1 << 6;
const B_RIGHT_SHIFT: u16 = 1 << 7;
const B_FUNCTION: u16 = 1 << 8;

fn bit_for_keycode(keycode: u16) -> Option<u16> {
    Some(match keycode {
        LEFT_COMMAND => B_LEFT_COMMAND,
        RIGHT_COMMAND => B_RIGHT_COMMAND,
        LEFT_OPTION => B_LEFT_OPTION,
        RIGHT_OPTION => B_RIGHT_OPTION,
        LEFT_CONTROL => B_LEFT_CONTROL,
        RIGHT_CONTROL => B_RIGHT_CONTROL,
        LEFT_SHIFT => B_LEFT_SHIFT,
        RIGHT_SHIFT => B_RIGHT_SHIFT,
        FUNCTION => B_FUNCTION,
        _ => return None,
    })
}

fn flag_for_bit(bit: u16) -> u64 {
    match bit {
        B_LEFT_COMMAND | B_RIGHT_COMMAND => COMMAND_FLAG,
        B_LEFT_OPTION | B_RIGHT_OPTION => OPTION_FLAG,
        B_LEFT_CONTROL | B_RIGHT_CONTROL => CONTROL_FLAG,
        B_LEFT_SHIFT | B_RIGHT_SHIFT => SHIFT_FLAG,
        _ => FUNCTION_FLAG,
    }
}

fn hotkey_for_bit(bit: u16) -> Option<Hotkey> {
    Some(match bit {
        B_LEFT_COMMAND => Hotkey::LeftCommand,
        B_RIGHT_COMMAND => Hotkey::RightCommand,
        B_LEFT_OPTION => Hotkey::LeftOption,
        B_RIGHT_OPTION => Hotkey::RightOption,
        B_LEFT_CONTROL => Hotkey::LeftControl,
        B_RIGHT_CONTROL => Hotkey::RightControl,
        _ => return None,
    })
}

fn flags_for_held(held: u16) -> u64 {
    let mut flags = 0;
    for bit in [
        B_LEFT_COMMAND,
        B_RIGHT_COMMAND,
        B_LEFT_OPTION,
        B_RIGHT_OPTION,
        B_LEFT_CONTROL,
        B_RIGHT_CONTROL,
        B_LEFT_SHIFT,
        B_RIGHT_SHIFT,
        B_FUNCTION,
    ] {
        if held & bit != 0 {
            flags |= flag_for_bit(bit);
        }
    }
    flags
}

/// Recognises a clean, solo release of one of the six configurable modifier
/// keys. The event stream is authoritative for side-specific key codes; the
/// flags snapshot is used to reject chords and sticky/missed-edge ambiguity.
#[derive(Debug)]
pub struct ModifierGesture {
    held: u16,
    /// Non-modifier key codes currently down. A key held across a modifier
    /// press means the modifier was not a solo tap.
    keys_down: HashSet<u16>,
    candidate: Option<Hotkey>,
    /// A release seen before the first press of a fresh gesture instance.
    /// Ignore the following press too: it may be another stale flag snapshot
    /// from a key that was already down when the tap started.
    stale_sides: u16,
    pristine: bool,
}

impl Default for ModifierGesture {
    fn default() -> Self {
        Self {
            held: 0,
            keys_down: HashSet::new(),
            candidate: None,
            stale_sides: 0,
            pristine: true,
        }
    }
}

impl ModifierGesture {
    pub fn new() -> Self {
        Self::default()
    }

    /// Forget everything after an event-tap gap. No hotkey can fire until all
    /// keys observed before the gap have been released.
    pub fn reset(&mut self) {
        self.candidate = None;
        // An interruption does not release keys. Retain every observed hold
        // (and an unseen startup release) so late ups cannot complete an old
        // tap and the next clean press requires a neutral observed state.
        self.pristine = false;
    }

    /// Handle `FlagsChanged`. Returns a hotkey only for a clean release edge.
    pub fn on_flags_changed(&mut self, keycode: u16, flags: u64) -> Option<Hotkey> {
        let Some(bit) = bit_for_keycode(keycode) else {
            // Caps Lock and other modifier-like keys use FlagsChanged too.
            // They are not one of our modifier families, but pressing one
            // still intervenes in an in-progress modifier chord.
            self.candidate = None;
            return None;
        };
        let family = flag_for_bit(bit);
        let was_held = self.held & bit != 0;

        if !was_held {
            // A flags event for a key we never saw go down can be an unseen
            // release (tap installed mid-gesture). Never invent a press.
            if flags & family == 0 {
                if self.pristine {
                    self.stale_sides |= bit;
                }
                self.pristine = false;
                self.candidate = None;
                return None;
            }
            self.pristine = false;
            self.held |= bit;
            let clean = self.held == bit
                && self.keys_down.is_empty()
                && (flags & RELEVANT_FLAGS) == flags_for_held(self.held)
                && self.stale_sides & bit == 0;
            self.stale_sides &= !bit;
            self.candidate = if clean { hotkey_for_bit(bit) } else { None };
            None
        } else {
            self.held &= !bit;
            let candidate = self.candidate.take();
            let clean = candidate == hotkey_for_bit(bit)
                && self.held == 0
                && self.keys_down.is_empty()
                && flags & family == 0
                && (flags & RELEVANT_FLAGS) == flags_for_held(self.held);
            if clean { candidate } else { None }
        }
    }

    /// Handle a non-modifier `KeyDown` (including repeats). Any key down at a
    /// modifier press, or pressed during the chord, spoils the candidate.
    pub fn on_key_down(&mut self, keycode: u16, is_repeat: bool) {
        // Caps Lock, help and other modifier-like keys can arrive as key
        // events. Keep them occupied until their key-up so they intervene in
        // the chord rather than disappearing from the held-key set.
        if bit_for_keycode(keycode).is_some() {
            self.candidate = None;
            return;
        }
        self.keys_down.insert(keycode);
        self.candidate = None;
        let _ = is_repeat;
    }

    pub fn on_key_up(&mut self, keycode: u16) {
        if bit_for_keycode(keycode).is_none() {
            self.keys_down.remove(&keycode);
        }
    }

    /// Whether this exact side-specific modifier is down according to the key
    /// events seen so far. A pointer chord requires this observation, not just
    /// a family flag: the other side's modifier must not trigger Quick.
    pub fn is_held(&self, hotkey: Hotkey) -> bool {
        let bit = match hotkey {
            Hotkey::LeftCommand => B_LEFT_COMMAND,
            Hotkey::RightCommand => B_RIGHT_COMMAND,
            Hotkey::LeftOption => B_LEFT_OPTION,
            Hotkey::RightOption => B_RIGHT_OPTION,
            Hotkey::LeftControl => B_LEFT_CONTROL,
            Hotkey::RightControl => B_RIGHT_CONTROL,
        };
        self.held & bit != 0
    }

    /// Pointer activity is an intervention like an ordinary key press. Cancel
    /// a pending solo-modifier release without forgetting the modifiers that
    /// are still physically down (their eventual release still updates state).
    pub fn cancel_candidate(&mut self) {
        self.candidate = None;
    }
}

/// The private value written to `kCGEventSourceUserData` on K2M's own posted
/// events. CoreGraphics exposes this field to event taps.
pub const SYNTHETIC_EVENT_USER_DATA: i64 = 0x4b32_4d01;

/// Pointer events created by software must never take part in Quick or hover
/// click dispatch. Hardware events carry process id zero; our posted events
/// additionally carry a private marker (and may run in this same process).
pub fn is_synthetic_mouse_event(process_id: i64, user_data: i64) -> bool {
    process_id != 0 || user_data == SYNTHETIC_EVENT_USER_DATA
}

/// A Quick opener is deliberately narrower than either modifier or click
/// alone: the configured exact side must be observed down and the configured
/// mouse button must be pressed while Quick mode and K2M are enabled.
pub fn quick_opener_matches(
    modifier_held: bool,
    enabled: bool,
    click_mode: ClickMode,
    configured_button: ClickButton,
    event_button: ClickButton,
) -> bool {
    modifier_held && enabled && click_mode == ClickMode::Quick && configured_button == event_button
}

/// Mouse up/down pairing across modifier release. The opener's matching up
/// must still be swallowed after its modifier has gone up; unrelated buttons
/// and ups remain available to the focused application.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct QuickMouse {
    opened_with: Option<ClickButton>,
}

impl QuickMouse {
    pub fn new() -> Self {
        Self::default()
    }

    /// Remember the matching release only after the opener was accepted (the
    /// handler calls this after the overlay successfully opened).
    pub fn opened(&mut self, button: ClickButton) {
        self.opened_with = Some(button);
    }

    pub fn pending_up(&self) -> Option<ClickButton> {
        self.opened_with
    }

    /// Consume exactly one matching mouse-up, regardless of what modifier is
    /// held now. A nonmatching up is not consumed and leaves the pairing intact.
    pub fn consume_up(&mut self, button: ClickButton) -> bool {
        if self.opened_with == Some(button) {
            self.opened_with = None;
            true
        } else {
            false
        }
    }
}

/// Directional motion state, independent of the hover-mode lock. `HoverMotion`
/// starts idle on every activation and never turns hover mode itself off.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct HoverMotion {
    direction: Option<HoverDirection>,
}

impl HoverMotion {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn direction(&self) -> Option<HoverDirection> {
        self.direction
    }
    pub fn is_moving(&self) -> bool {
        self.direction.is_some()
    }

    /// Stop motion but leave hover mode active.
    pub fn stop(&mut self) {
        self.direction = None;
    }

    /// Reset stale motion for a fresh hover activation.
    pub fn activate(&mut self) {
        self.direction = None;
    }

    /// A fresh direction key: same direction toggles motion off, a different
    /// direction switches, and idle starts motion.
    pub fn press(&mut self, direction: HoverDirection) -> Option<HoverDirection> {
        if self.direction == Some(direction) {
            self.direction = None;
        } else {
            self.direction = Some(direction);
        }
        self.direction
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Use raw CGEventFlags values here on purpose: the tests pin the numeric
    // bit positions consumed by the live event tap.
    const CMD: u64 = COMMAND_FLAG;
    const OPT: u64 = OPTION_FLAG;
    const CTRL: u64 = CONTROL_FLAG;
    const SHIFT: u64 = SHIFT_FLAG;
    const FN: u64 = FUNCTION_FLAG;

    fn tap(g: &mut ModifierGesture, keycode: u16, flag: u64) -> Option<Hotkey> {
        g.on_flags_changed(keycode, flag)
    }
    fn release(g: &mut ModifierGesture, keycode: u16, remaining_flags: u64) -> Option<Hotkey> {
        g.on_flags_changed(keycode, remaining_flags)
    }

    #[test]
    fn every_side_fires_once_on_a_clean_tap() {
        for (keycode, hotkey, flag) in [
            (LEFT_COMMAND, Hotkey::LeftCommand, CMD),
            (RIGHT_COMMAND, Hotkey::RightCommand, CMD),
            (LEFT_OPTION, Hotkey::LeftOption, OPT),
            (RIGHT_OPTION, Hotkey::RightOption, OPT),
            (LEFT_CONTROL, Hotkey::LeftControl, CTRL),
            (RIGHT_CONTROL, Hotkey::RightControl, CTRL),
        ] {
            let mut g = ModifierGesture::new();
            assert_eq!(tap(&mut g, keycode, flag), None);
            assert_eq!(release(&mut g, keycode, 0), Some(hotkey));
            assert_eq!(release(&mut g, keycode, 0), None, "release cannot repeat");
        }
    }

    #[test]
    fn releasing_either_side_of_a_two_side_chord_never_fires() {
        for (a, af, b, bf) in [
            (LEFT_COMMAND, CMD, RIGHT_COMMAND, CMD),
            (LEFT_SHIFT, SHIFT, RIGHT_SHIFT, SHIFT),
            (LEFT_CONTROL, CTRL, RIGHT_CONTROL, CTRL),
            (LEFT_OPTION, OPT, RIGHT_OPTION, OPT),
        ] {
            let mut g = ModifierGesture::new();
            g.on_flags_changed(a, af);
            g.on_flags_changed(b, af | bf);
            assert_eq!(release(&mut g, a, bf), None);
            assert_eq!(release(&mut g, b, 0), None);
        }
    }

    #[test]
    fn chords_with_shift_control_or_fn_never_fire() {
        for (extra, extra_code, flag) in [
            (SHIFT, LEFT_SHIFT, SHIFT),
            (CTRL, LEFT_CONTROL, CTRL),
            (FN, FUNCTION, FN),
        ] {
            let mut g = ModifierGesture::new();
            g.on_flags_changed(extra_code, extra | flag);
            g.on_flags_changed(RIGHT_COMMAND, extra | CMD | flag);
            assert_eq!(release(&mut g, RIGHT_COMMAND, extra), None);
            assert_eq!(release(&mut g, extra_code, 0), None);
        }
    }

    #[test]
    fn shift_held_before_command_blocks_and_then_recovers() {
        let mut g = ModifierGesture::new();
        g.on_flags_changed(LEFT_SHIFT, SHIFT);
        g.on_flags_changed(RIGHT_COMMAND, SHIFT | CMD);
        assert_eq!(release(&mut g, RIGHT_COMMAND, SHIFT), None);
        assert_eq!(release(&mut g, LEFT_SHIFT, 0), None);
        g.on_flags_changed(RIGHT_COMMAND, CMD);
        assert_eq!(
            release(&mut g, RIGHT_COMMAND, 0),
            Some(Hotkey::RightCommand)
        );
    }

    #[test]
    fn a_nonmodifier_held_at_press_or_pressed_mid_chord_blocks() {
        let mut g = ModifierGesture::new();
        g.on_key_down(0, false);
        g.on_flags_changed(RIGHT_COMMAND, CMD);
        assert_eq!(release(&mut g, RIGHT_COMMAND, 0), None);
        g.on_key_up(0);

        g.on_flags_changed(RIGHT_COMMAND, CMD);
        g.on_key_down(12, true);
        g.on_key_up(12);
        assert_eq!(
            release(&mut g, RIGHT_COMMAND, 0),
            None,
            "no candidate after interruption"
        );
        g.on_flags_changed(RIGHT_COMMAND, CMD);
        assert_eq!(
            release(&mut g, RIGHT_COMMAND, 0),
            Some(Hotkey::RightCommand)
        );
    }

    #[test]
    fn held_key_does_not_fire_after_its_later_release() {
        let mut g = ModifierGesture::new();
        g.on_flags_changed(LEFT_CONTROL, CTRL);
        g.on_key_down(37, false);
        g.on_key_up(37);
        assert_eq!(release(&mut g, LEFT_CONTROL, 0), None);
    }

    #[test]
    fn an_extra_modifier_down_between_press_and_release_cancels() {
        let mut g = ModifierGesture::new();
        g.on_flags_changed(RIGHT_COMMAND, CMD);
        g.on_flags_changed(LEFT_SHIFT, SHIFT | CMD);
        assert_eq!(release(&mut g, LEFT_SHIFT, CMD), None);
        assert_eq!(release(&mut g, RIGHT_COMMAND, 0), None);
    }

    #[test]
    fn flags_are_required_consistent_with_held_sides() {
        let mut g = ModifierGesture::new();
        // Some other family is flagged although no matching side was seen.
        g.on_flags_changed(RIGHT_COMMAND, CMD | SHIFT);
        assert_eq!(release(&mut g, RIGHT_COMMAND, SHIFT | CMD), None);
        assert_eq!(release(&mut g, RIGHT_COMMAND, 0), None);
    }

    #[test]
    fn reset_retains_a_modifier_hold_until_its_release() {
        let mut g = ModifierGesture::new();
        g.on_flags_changed(RIGHT_COMMAND, CMD);
        g.reset();
        assert_eq!(
            g.on_flags_changed(RIGHT_COMMAND, CMD),
            None,
            "a duplicate down"
        );
        assert_eq!(release(&mut g, RIGHT_COMMAND, 0), None);
        g.on_flags_changed(RIGHT_COMMAND, CMD);
        assert_eq!(
            release(&mut g, RIGHT_COMMAND, 0),
            Some(Hotkey::RightCommand)
        );
    }

    #[test]
    fn reset_retains_a_nonmodifier_hold_without_reviving_a_missed_release() {
        let mut g = ModifierGesture::new();
        g.on_key_down(0, false);
        g.reset();
        g.on_flags_changed(RIGHT_COMMAND, CMD);
        assert_eq!(release(&mut g, RIGHT_COMMAND, 0), None);
        g.on_key_up(0);
        g.on_flags_changed(RIGHT_COMMAND, CMD);
        assert_eq!(
            release(&mut g, RIGHT_COMMAND, 0),
            Some(Hotkey::RightCommand)
        );

        let mut unseen = ModifierGesture::new();
        assert_eq!(unseen.on_flags_changed(RIGHT_COMMAND, 0), None);
        unseen.reset();
        assert_eq!(
            release(&mut unseen, RIGHT_COMMAND, CMD),
            None,
            "reset must not turn an unseen release into a candidate"
        );
    }

    #[test]
    fn an_unseen_startup_release_is_not_a_press() {
        let mut g = ModifierGesture::new();
        assert_eq!(g.on_flags_changed(RIGHT_COMMAND, 0), None);
        assert_eq!(
            g.on_flags_changed(RIGHT_COMMAND, CMD),
            None,
            "same stale release cannot arm"
        );
        assert_eq!(g.on_flags_changed(RIGHT_COMMAND, 0), None);
    }

    #[test]
    fn caps_help_numeric_pad_and_noncoalesced_do_not_spoil_a_clean_tap() {
        let mut g = ModifierGesture::new();
        let ignored = 0x0001_0000 | 0x0020_0000 | 0x0040_0000 | 0x0000_0100;
        g.on_flags_changed(RIGHT_COMMAND, CMD | ignored);
        assert_eq!(
            release(&mut g, RIGHT_COMMAND, ignored),
            Some(Hotkey::RightCommand)
        );
        let mut g = ModifierGesture::new();
        g.on_key_down(CAPS_LOCK, false);
        g.on_flags_changed(RIGHT_COMMAND, CMD);
        assert_eq!(release(&mut g, RIGHT_COMMAND, 0), None);
    }

    #[test]
    fn caps_lock_flags_event_spoils_candidate_and_the_next_tap_recovers() {
        let mut g = ModifierGesture::new();
        assert_eq!(g.on_flags_changed(RIGHT_COMMAND, CMD), None);
        assert_eq!(g.on_flags_changed(CAPS_LOCK, CMD | 0x0001_0000), None);
        assert_eq!(
            release(&mut g, RIGHT_COMMAND, 0x0001_0000),
            None,
            "Caps Lock FlagsChanged must invalidate the candidate"
        );

        assert_eq!(g.on_flags_changed(RIGHT_COMMAND, CMD | 0x0001_0000), None);
        assert_eq!(
            release(&mut g, RIGHT_COMMAND, 0x0001_0000),
            Some(Hotkey::RightCommand),
            "a fresh tap must still work with Caps Lock toggled on"
        );
    }

    #[test]
    fn repeated_key_downs_cannot_arm_a_stale_candidate() {
        let mut g = ModifierGesture::new();
        g.on_key_down(3, false);
        g.on_key_down(3, true);
        g.on_flags_changed(RIGHT_COMMAND, CMD);
        assert_eq!(release(&mut g, RIGHT_COMMAND, 0), None);
        g.on_key_up(3);
    }

    #[test]
    fn hover_motion_toggles_switches_and_stops_independently() {
        let mut m = HoverMotion::new();
        assert_eq!(m.direction(), None);
        assert_eq!(m.press(HoverDirection::Up), Some(HoverDirection::Up));
        assert_eq!(m.press(HoverDirection::Up), None);
        assert!(!m.is_moving());
        assert_eq!(m.press(HoverDirection::Right), Some(HoverDirection::Right));
        assert_eq!(m.press(HoverDirection::Down), Some(HoverDirection::Down));
        m.stop();
        assert!(!m.is_moving());
        assert_eq!(m.press(HoverDirection::Left), Some(HoverDirection::Left));
        m.activate();
        assert!(!m.is_moving(), "activation clears stale motion");
    }

    #[test]
    fn held_modifier_inspection_keeps_sides_distinct() {
        let mut g = ModifierGesture::new();
        assert!(!g.is_held(Hotkey::LeftCommand));
        g.on_flags_changed(RIGHT_COMMAND, CMD);
        assert!(g.is_held(Hotkey::RightCommand));
        assert!(!g.is_held(Hotkey::LeftCommand));
        assert!(!g.is_held(Hotkey::RightOption));

        // The whole command family being flagged down does not make a chord
        // look like the configured right-side modifier.
        g.on_flags_changed(LEFT_COMMAND, CMD);
        assert!(g.is_held(Hotkey::LeftCommand));
        assert!(g.is_held(Hotkey::RightCommand));
        g.on_flags_changed(LEFT_COMMAND, CMD);
        assert!(!g.is_held(Hotkey::LeftCommand));
        assert!(g.is_held(Hotkey::RightCommand));
    }

    #[test]
    fn pointer_intervention_cancels_the_candidate_but_keeps_held_state() {
        let mut g = ModifierGesture::new();
        g.on_flags_changed(RIGHT_COMMAND, CMD);
        g.cancel_candidate();
        assert_eq!(release(&mut g, RIGHT_COMMAND, 0), None);
        assert!(!g.is_held(Hotkey::RightCommand));
        // A fresh press after release can still arm a candidate.
        g.on_flags_changed(RIGHT_COMMAND, CMD);
        assert_eq!(
            release(&mut g, RIGHT_COMMAND, 0),
            Some(Hotkey::RightCommand)
        );
    }

    #[test]
    fn synthetic_pointer_events_never_trigger_a_quick_opener() {
        assert!(is_synthetic_mouse_event(42, 0));
        assert!(is_synthetic_mouse_event(42, SYNTHETIC_EVENT_USER_DATA));
        assert!(is_synthetic_mouse_event(0, SYNTHETIC_EVENT_USER_DATA));
        assert!(!is_synthetic_mouse_event(0, 0));
    }

    #[test]
    fn quick_requires_mode_enable_exact_button_and_held_modifier() {
        use ClickButton::{Left, Right};
        use ClickMode::{Quick, Standard};
        assert!(quick_opener_matches(true, true, Quick, Left, Left));
        assert!(!quick_opener_matches(false, true, Quick, Left, Left));
        assert!(!quick_opener_matches(true, false, Quick, Left, Left));
        assert!(!quick_opener_matches(true, true, Standard, Left, Left));
        assert!(!quick_opener_matches(true, true, Quick, Right, Left));
        assert!(!quick_opener_matches(true, true, Quick, Left, Right));
    }

    #[test]
    fn quick_mouse_consumes_only_its_matching_up_after_modifier_release() {
        use ClickButton::{Left, Right};
        let mut mouse = QuickMouse::new();
        assert_eq!(mouse.pending_up(), None);
        assert!(!mouse.consume_up(Left));
        mouse.opened(Left);
        assert_eq!(mouse.pending_up(), Some(Left));
        assert!(!mouse.consume_up(Right));
        assert_eq!(mouse.pending_up(), Some(Left));
        assert!(mouse.consume_up(Left));
        assert_eq!(mouse.pending_up(), None);
        assert!(!mouse.consume_up(Left));
    }
}
