//! The three-step coordinate → action state machine.
//!
//! This module is platform independent so the exact same key logic can be
//! driven by the macOS event tap today and by Windows/Linux backends later.

use crate::action::Action;

/// Number of selectable columns / rows (A–Z).
pub const GRID_SIZE: u8 = 26;

/// A partially or fully entered grid coordinate. Indices are 0-based: A = 0,
/// Z = 25.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Sequence {
    pub column: Option<u8>,
    pub row: Option<u8>,
}

impl Sequence {
    pub fn clear(&mut self) {
        self.column = None;
        self.row = None;
    }

    pub fn is_complete(&self) -> bool {
        self.column.is_some() && self.row.is_some()
    }

    /// Number of coordinate letters entered so far (0, 1 or 2).
    pub fn progress(&self) -> u8 {
        u8::from(self.column.is_some()) + u8::from(self.row.is_some())
    }

    pub fn column_letter(&self) -> Option<char> {
        self.column.map(letter_for_index)
    }

    pub fn row_letter(&self) -> Option<char> {
        self.row.map(letter_for_index)
    }

    /// Compact display such as `A ·` or `M A`.
    pub fn coordinate_label(&self) -> String {
        match (self.column_letter(), self.row_letter()) {
            (Some(col), Some(row)) => format!("{col} {row}"),
            (Some(col), None) => format!("{col} ·"),
            _ => "· ·".to_owned(),
        }
    }
}

/// Convert a 0-based index (0..26) into its A–Z letter.
pub const fn letter_for_index(index: u8) -> char {
    (b'A' + (index % GRID_SIZE)) as char
}

/// Convert an ASCII letter into its 0-based column/row index.
pub fn index_for_letter(letter: char) -> Option<u8> {
    let upper = letter.to_ascii_uppercase();
    if upper.is_ascii_uppercase() {
        Some(upper as u8 - b'A')
    } else {
        None
    }
}

/// A logical key press after the platform layer has mapped a hardware key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    Letter(char),
    Space,
    Enter,
    Backspace,
    Escape,
}

/// What the caller should do after feeding a key to [`press`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InputResult {
    /// Nothing changed (for example Backspace on an empty sequence).
    None,
    /// The coordinate changed; redraw.
    Updated,
    /// A full coordinate was complete and the key selected an action.
    Action(Action),
    /// Close the overlay without clicking.
    Dismiss,
    /// Invalid key for the current step; show this hint briefly.
    Rejected(String),
}

/// Feed one key press into the coordinate state machine.
///
/// Order is column first (left to right), then row (top to bottom), then an
/// action key. Action keys are letters too, so they are only interpreted as
/// actions once both coordinate letters exist.
pub fn press(sequence: &mut Sequence, key: Key) -> InputResult {
    match key {
        Key::Escape => InputResult::Dismiss,
        Key::Backspace => {
            if sequence.row.take().is_some() {
                InputResult::Updated
            } else if sequence.column.take().is_some() {
                InputResult::Updated
            } else {
                InputResult::None
            }
        }
        Key::Letter(letter) => {
            if sequence.column.is_none() {
                match index_for_letter(letter) {
                    Some(index) => {
                        sequence.column = Some(index);
                        InputResult::Updated
                    }
                    None => InputResult::None,
                }
            } else if sequence.row.is_none() {
                match index_for_letter(letter) {
                    Some(index) => {
                        sequence.row = Some(index);
                        InputResult::Updated
                    }
                    None => InputResult::None,
                }
            } else {
                match Action::from_letter(letter) {
                    Some(action) => InputResult::Action(action),
                    None => InputResult::Rejected(format!(
                        "{} isn't an action key. Try G (left) or H (right).",
                        letter.to_ascii_uppercase()
                    )),
                }
            }
        }
        Key::Space | Key::Enter => {
            if sequence.is_complete() {
                InputResult::Action(Action::from_non_letter_key())
            } else {
                InputResult::Rejected("Pick a column and a row first.".to_owned())
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn letters(sequence: &mut Sequence, text: &str) -> Vec<InputResult> {
        text.chars()
            .map(|c| press(sequence, Key::Letter(c)))
            .collect()
    }

    #[test]
    fn top_left_left_click() {
        let mut seq = Sequence::default();
        assert_eq!(press(&mut seq, Key::Letter('a')), InputResult::Updated);
        assert_eq!(seq.column_letter(), Some('A'));
        assert_eq!(press(&mut seq, Key::Letter('a')), InputResult::Updated);
        assert_eq!(seq.coordinate_label(), "A A");
        assert_eq!(
            press(&mut seq, Key::Letter('g')),
            InputResult::Action(Action::LeftClick)
        );
    }

    #[test]
    fn bottom_right_right_click() {
        let mut seq = Sequence::default();
        assert_eq!(
            letters(&mut seq, "zz"),
            vec![InputResult::Updated, InputResult::Updated]
        );
        assert_eq!(seq.column_letter(), Some('Z'));
        assert_eq!(seq.row_letter(), Some('Z'));
        assert_eq!(
            press(&mut seq, Key::Letter('h')),
            InputResult::Action(Action::RightClick)
        );
    }

    #[test]
    fn column_is_chosen_before_row() {
        let mut seq = Sequence::default();
        letters(&mut seq, "ma");
        assert_eq!(seq.coordinate_label(), "M A");
        assert_eq!(seq.column, Some(index_for_letter('M').unwrap()));
        assert_eq!(seq.row, Some(0));
    }

    #[test]
    fn action_letters_work_as_coordinates_first() {
        let mut seq = Sequence::default();
        letters(&mut seq, "gh");
        assert_eq!(seq.coordinate_label(), "G H");
        assert_eq!(
            press(&mut seq, Key::Letter('g')),
            InputResult::Action(Action::LeftClick)
        );
    }

    #[test]
    fn backspace_steps_back_one_letter() {
        let mut seq = Sequence::default();
        letters(&mut seq, "ab");
        assert_eq!(press(&mut seq, Key::Backspace), InputResult::Updated);
        assert_eq!(seq.coordinate_label(), "A ·");
        assert_eq!(press(&mut seq, Key::Backspace), InputResult::Updated);
        assert_eq!(seq.coordinate_label(), "· ·");
        assert_eq!(press(&mut seq, Key::Backspace), InputResult::None);
    }

    #[test]
    fn escape_dismisses_at_any_step() {
        let mut seq = Sequence::default();
        assert_eq!(press(&mut seq, Key::Escape), InputResult::Dismiss);
        letters(&mut seq, "q");
        assert_eq!(press(&mut seq, Key::Escape), InputResult::Dismiss);
    }

    #[test]
    fn unknown_action_letter_is_rejected() {
        let mut seq = Sequence::default();
        letters(&mut seq, "aa");
        let result = press(&mut seq, Key::Letter('r'));
        assert!(matches!(result, InputResult::Rejected(message) if message.contains('R')));
        // The sequence is preserved so another action can be tried immediately.
        assert_eq!(seq.coordinate_label(), "A A");
        assert_eq!(
            press(&mut seq, Key::Letter('h')),
            InputResult::Action(Action::RightClick)
        );
    }

    #[test]
    fn space_moves_only_when_coordinate_is_complete() {
        let mut seq = Sequence::default();
        assert!(matches!(
            press(&mut seq, Key::Space),
            InputResult::Rejected(_)
        ));
        letters(&mut seq, "zz");
        assert_eq!(
            press(&mut seq, Key::Space),
            InputResult::Action(Action::MoveOnly)
        );
        // Nothing was cleared by the rejected attempt.
        assert_eq!(seq.coordinate_label(), "Z Z");
    }

    #[test]
    fn every_coordinate_resolves_in_order() {
        for col in 0..GRID_SIZE {
            for row in 0..GRID_SIZE {
                let mut seq = Sequence::default();
                press(&mut seq, Key::Letter(letter_for_index(col)));
                press(&mut seq, Key::Letter(letter_for_index(row)));
                assert_eq!(seq.is_complete(), true);
                assert_eq!(seq.column, Some(col));
                assert_eq!(seq.row, Some(row));
            }
        }
    }
}
