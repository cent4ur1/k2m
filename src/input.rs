//! The staged physical-key state machine: column → row → subcell → action.
//!
//! This module is platform independent so the exact same key logic can be
//! driven by the macOS event tap today and by Windows/Linux backends later.
//! It only ever reports an [`Action`]; it never dispatches one itself.

use crate::action::Action;
use crate::config::{ClickButton, ClickMode};
use crate::grid::{COLUMN_KEYS, ROW_KEYS, column_index, row_index, subcell_for_key, subcell_key};

/// A partially or fully entered selection.
///
/// * `column` is a 0-based overlay column (`A` = 0 … `;` = 9).
/// * `row` is a 0-based overlay row (`Q` = 0 … `/` = 29).
/// * `subcell` is `(subcolumn, subrow)` inside the chosen cell, with the
///   subgrid laid out as `QWERTYUIOP` / `ASDFGHJKL;` / `ZXCVBNM,./`.
///
/// A subcell can only exist once the column and row are both chosen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Sequence {
    pub column: Option<u8>,
    pub row: Option<u8>,
    pub subcell: Option<(u8, u8)>,
}

impl Sequence {
    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// Whether the overlay coordinate (column and row) has been chosen. The
    /// subgrid is visible at this point, but no action may run yet.
    #[cfg(test)]
    pub fn is_complete(&self) -> bool {
        self.column.is_some() && self.row.is_some()
    }

    /// Whether a subgrid cell has been chosen. Only then can an action run.
    pub fn is_action_ready(&self) -> bool {
        self.column.is_some() && self.row.is_some() && self.subcell.is_some()
    }

    /// Number of selection steps completed so far (0 to 3).
    #[cfg(test)]
    pub fn progress(&self) -> u8 {
        u8::from(self.column.is_some())
            + u8::from(self.row.is_some())
            + u8::from(self.subcell.is_some())
    }

    pub fn column_letter(&self) -> Option<char> {
        self.column
            .and_then(|index| COLUMN_KEYS.get(index as usize).copied())
    }

    pub fn row_letter(&self) -> Option<char> {
        self.row
            .and_then(|index| ROW_KEYS.get(index as usize).copied())
    }

    pub fn subcell_letter(&self) -> Option<char> {
        self.subcell.and_then(|(col, row)| subcell_key(col, row))
    }

    /// The overlay coordinate, such as `A ·`, `A Q` or `· ·`.
    pub fn coordinate_label(&self) -> String {
        match (self.column_letter(), self.row_letter()) {
            (Some(col), Some(row)) => format!("{col} {row}"),
            (Some(col), None) => format!("{col} ·"),
            _ => "· ·".to_owned(),
        }
    }

    /// The whole selection, such as `A Q` or `A Q G` once a subcell is chosen.
    pub fn selection_label(&self) -> String {
        match (self.coordinate_label(), self.subcell_letter()) {
            (coordinate, Some(subcell)) => format!("{coordinate} {subcell}"),
            (coordinate, None) => coordinate,
        }
    }
}

/// A logical key press after the platform layer has mapped a hardware key.
///
/// `Char` carries every printable physical key K2M understands: `A`–`Z` plus
/// the punctuation keys `; , . /`. Digits and other symbols reach `press` too
/// so they can be rejected without changing the selection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    Char(char),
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
    /// The selection changed; redraw.
    Updated,
    /// A subcell was already chosen and the key selected an action. The caller
    /// performs it; the state machine never dispatches anything itself.
    Action(Action),
    /// Close the overlay without clicking.
    Dismiss,
    /// Invalid key for the current step; show this hint briefly. The selection
    /// is left exactly as it was.
    Rejected(String),
}

/// Human-friendly rendering of an arbitrary key for feedback messages.
fn key_label(key: char) -> String {
    let upper = key.to_ascii_uppercase();
    if upper.is_ascii_graphic() {
        upper.to_string()
    } else {
        format!("{upper:?}")
    }
}

/// Feed one key press into the staged selection state machine.
///
/// 1. A column key (`A S D F G H J K L ;`) chooses the column.
/// 2. A row key (`QWERTYUIOP` `ASDFGHJKL;` `ZXCVBNM,./`) chooses the row and
///    reveals the 3 × 10 subgrid inside that cell.
/// 3. Any of those thirty physical keys chooses the matching subcell. This
///    never dispatches an action, even when the key is an action letter.
/// 4. Only once a subcell exists do `G H D T M B F` select their actions and
///    `Space`/`Enter`/keypad Enter select move-only.
///
/// Invalid or repeated keys are rejected without changing the selection.
/// `Backspace` removes the subcell, then the row, then the column, returning
/// [`InputResult::None`] when there is nothing left to remove.
#[cfg(test)]
pub fn press(sequence: &mut Sequence, key: Key) -> InputResult {
    press_for_mode(sequence, key, ClickMode::Standard, ClickButton::Left)
}

/// Mode-aware input. Standard clicks immediately on `G` (left) or `H` (right)
/// as the third selection. Quick clicks with its configured button on any
/// valid third selection. A fourth key still supports the remaining actions.
pub fn press_for_mode(
    sequence: &mut Sequence,
    key: Key,
    mode: ClickMode,
    quick_button: ClickButton,
) -> InputResult {
    match key {
        Key::Escape => InputResult::Dismiss,
        Key::Backspace => {
            if sequence.subcell.take().is_some()
                || sequence.row.take().is_some()
                || sequence.column.take().is_some()
            {
                InputResult::Updated
            } else {
                InputResult::None
            }
        }
        Key::Space | Key::Enter => {
            if sequence.is_action_ready() {
                InputResult::Action(Action::from_non_letter_key())
            } else {
                InputResult::Rejected(
                    "Pick a column, a row, and a subcell before moving.".to_owned(),
                )
            }
        }
        Key::Char(key) => {
            let upper = key.to_ascii_uppercase();
            if sequence.column.is_none() {
                if let Some(index) = column_index(upper) {
                    sequence.column = Some(index);
                    InputResult::Updated
                } else {
                    InputResult::Rejected(format!(
                        "{} isn't a column key. Columns are A S D F G H J K L ;.",
                        key_label(upper)
                    ))
                }
            } else if sequence.row.is_none() {
                if let Some(index) = row_index(upper) {
                    sequence.row = Some(index);
                    InputResult::Updated
                } else {
                    InputResult::Rejected(format!(
                        "{} isn't a row key. Rows run Q W E R T Y U I O P A S D F G H J K L ; Z X C V B N M , . /.",
                        key_label(upper)
                    ))
                }
            } else if sequence.subcell.is_none() {
                match subcell_for_key(upper) {
                    Some((col, row)) => {
                        sequence.subcell = Some((col, row));
                        match mode {
                            ClickMode::Quick => InputResult::Action(match quick_button {
                                ClickButton::Left => Action::LeftClick,
                                ClickButton::Right => Action::RightClick,
                            }),
                            ClickMode::Standard if upper == 'G' => {
                                InputResult::Action(Action::LeftClick)
                            }
                            ClickMode::Standard if upper == 'H' => {
                                InputResult::Action(Action::RightClick)
                            }
                            ClickMode::Standard => InputResult::Updated,
                        }
                    }
                    None => InputResult::Rejected(format!(
                        "{} isn't a subcell key. The subgrid reuses the QWERTY rows.",
                        key_label(upper)
                    )),
                }
            } else {
                match Action::from_letter(upper) {
                    Some(action) => InputResult::Action(action),
                    None => InputResult::Rejected(format!(
                        "{} isn't an action key. Try G (left) or H (right).",
                        key_label(upper)
                    )),
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::grid::COLUMN_COUNT;

    fn feed(sequence: &mut Sequence, text: &str) -> Vec<InputResult> {
        text.chars()
            .map(|ch| press(sequence, Key::Char(ch)))
            .collect()
    }

    #[test]
    fn columns_run_a_to_semicolon_in_physical_order() {
        for (index, key) in COLUMN_KEYS.iter().enumerate() {
            let mut seq = Sequence::default();
            assert_eq!(press(&mut seq, Key::Char(*key)), InputResult::Updated);
            assert_eq!(seq.column, Some(index as u8));
            assert_eq!(seq.row, None);
            assert_eq!(seq.subcell, None);
            assert_eq!(seq.column_letter(), Some(*key));
            assert_eq!(seq.coordinate_label(), format!("{key} ·"));
        }
        assert_eq!(COLUMN_COUNT, 10);
    }

    #[test]
    fn rows_run_qwerty_top_to_bottom_with_punctuation() {
        for (index, key) in ROW_KEYS.iter().enumerate() {
            let mut seq = Sequence {
                column: Some(0),
                ..Sequence::default()
            };
            assert_eq!(press(&mut seq, Key::Char(*key)), InputResult::Updated);
            assert_eq!(seq.row, Some(index as u8));
            assert_eq!(seq.row_letter(), Some(*key));
            assert!(seq.is_complete());
            assert!(!seq.is_action_ready(), "coordinate alone is not actionable");
            assert_eq!(seq.subcell, None);
        }
        let mut seq = Sequence::default();
        feed(&mut seq, "A/");
        assert_eq!(seq.coordinate_label(), "A /");
        assert_eq!(seq.row, Some(29));
    }

    #[test]
    fn standard_third_key_clicks_on_g_h_and_other_keys_stage() {
        for key in ROW_KEYS {
            for button in ClickButton::ALL {
                let mut seq = Sequence::default();
                feed(&mut seq, "AQ");
                let (subcolumn, subrow) = subcell_for_key(key).unwrap();
                let expected = match key {
                    'G' => InputResult::Action(Action::LeftClick),
                    'H' => InputResult::Action(Action::RightClick),
                    _ => InputResult::Updated,
                };
                assert_eq!(
                    press_for_mode(&mut seq, Key::Char(key), ClickMode::Standard, button),
                    expected
                );
                assert_eq!(seq.subcell, Some((subcolumn, subrow)));
                assert_eq!(seq.subcell_letter(), Some(key));
                assert!(seq.is_action_ready());
            }
        }
    }

    #[test]
    fn quick_third_key_clicks_every_subcell_with_selected_button() {
        for key in ROW_KEYS {
            for button in ClickButton::ALL {
                let mut seq = Sequence::default();
                feed(&mut seq, "A/");
                let (subcolumn, subrow) = subcell_for_key(key).unwrap();
                let expected = if button == ClickButton::Left {
                    Action::LeftClick
                } else {
                    Action::RightClick
                };
                assert_eq!(
                    press_for_mode(&mut seq, Key::Char(key), ClickMode::Quick, button),
                    InputResult::Action(expected)
                );
                assert_eq!(seq.subcell, Some((subcolumn, subrow)));
                assert!(seq.is_action_ready());
            }
        }
    }
    #[test]
    fn mode_shortcuts_do_not_override_selection_recovery_or_move() {
        for mode in [ClickMode::Standard, ClickMode::Quick] {
            for button in ClickButton::ALL {
                for key in [Key::Space, Key::Enter, Key::Backspace, Key::Escape] {
                    let mut staged = Sequence {
                        column: Some(2),
                        row: Some(4),
                        subcell: None,
                    };
                    let got = press_for_mode(&mut staged, key, mode, button);
                    match key {
                        Key::Escape => assert_eq!(got, InputResult::Dismiss),
                        Key::Backspace => assert_eq!(
                            (got, staged.subcell, staged.row, staged.column),
                            (InputResult::Updated, None, None, Some(2))
                        ),
                        _ => assert!(matches!(got, InputResult::Rejected(_))),
                    }
                }
            }
        }
    }

    #[test]
    fn action_letters_stage_or_act_according_to_click_mode() {
        for action in Action::CLICKS {
            let key = action.key().chars().next().unwrap();
            let mut seq = Sequence::default();
            feed(&mut seq, "AQ");
            let expected = if matches!(action, Action::LeftClick | Action::RightClick) {
                InputResult::Action(action)
            } else {
                InputResult::Updated
            };
            assert_eq!(press(&mut seq, Key::Char(key)), expected);
            assert!(seq.subcell.is_some());
        }
    }

    #[test]
    fn action_keys_need_a_subcell() {
        for action in Action::CLICKS {
            let key = action.key().chars().next().unwrap();

            let mut column_only = Sequence {
                column: Some(2),
                ..Sequence::default()
            };
            assert!(
                matches!(
                    press(&mut column_only, Key::Char(key)),
                    InputResult::Updated
                ),
                "{key} must choose a row before it can act"
            );
            assert_eq!(column_only.row, row_index(key));
            assert!(!column_only.is_action_ready());
            let before = column_only;
            assert!(matches!(
                press(&mut column_only, Key::Space),
                InputResult::Rejected(_)
            ));
            assert_eq!(column_only, before);

            let mut coordinate = Sequence {
                column: Some(2),
                row: Some(5),
                subcell: None,
            };
            let before = coordinate;
            assert!(matches!(
                press(&mut coordinate, Key::Space),
                InputResult::Rejected(_)
            ));
            assert!(matches!(
                press(&mut coordinate, Key::Enter),
                InputResult::Rejected(_)
            ));
            assert_eq!(coordinate, before, "incomplete selection is untouched");
            let third = press(&mut coordinate, Key::Char(key));
            assert!(matches!(
                third,
                InputResult::Updated | InputResult::Action(_)
            ));
            assert_eq!(coordinate.subcell, subcell_for_key(key));
            assert!(coordinate.is_action_ready());

            // With a subcell chosen, the same key is the action.
            assert_eq!(
                press(&mut coordinate, Key::Char(key)),
                InputResult::Action(action),
                "{key} → {action:?}"
            );
        }
    }

    #[test]
    fn space_and_enter_move_only_after_a_subcell_is_selected() {
        let mut seq = Sequence {
            column: Some(0),
            row: Some(0),
            subcell: Some((4, 1)),
        };
        let before = seq;
        assert_eq!(
            press(&mut seq, Key::Space),
            InputResult::Action(Action::MoveOnly)
        );
        assert_eq!(seq, before, "press only reports the action");
        assert_eq!(
            press(&mut seq, Key::Enter),
            InputResult::Action(Action::MoveOnly)
        );

        for mut incomplete in [
            Sequence::default(),
            Sequence {
                column: Some(0),
                ..Sequence::default()
            },
            Sequence {
                column: Some(0),
                row: Some(0),
                subcell: None,
            },
        ] {
            let before = incomplete;
            assert!(matches!(
                press(&mut incomplete, Key::Space),
                InputResult::Rejected(_)
            ));
            assert!(matches!(
                press(&mut incomplete, Key::Enter),
                InputResult::Rejected(_)
            ));
            assert_eq!(incomplete, before);
        }
    }

    #[test]
    fn backspace_steps_back_subcell_then_row_then_column_then_none() {
        let mut seq = Sequence::default();
        feed(&mut seq, "AQG");
        assert_eq!(seq.selection_label(), "A Q G");

        assert_eq!(press(&mut seq, Key::Backspace), InputResult::Updated);
        assert_eq!((seq.column, seq.row, seq.subcell), (Some(0), Some(0), None));
        assert_eq!(seq.coordinate_label(), "A Q");

        assert_eq!(press(&mut seq, Key::Backspace), InputResult::Updated);
        assert_eq!((seq.column, seq.row, seq.subcell), (Some(0), None, None));
        assert_eq!(seq.coordinate_label(), "A ·");

        assert_eq!(press(&mut seq, Key::Backspace), InputResult::Updated);
        assert_eq!((seq.column, seq.row, seq.subcell), (None, None, None));
        assert_eq!(seq.coordinate_label(), "· ·");

        assert_eq!(press(&mut seq, Key::Backspace), InputResult::None);
        assert_eq!(seq, Sequence::default());
    }

    #[test]
    fn punctuation_is_a_valid_part_of_every_stage() {
        let mut seq = Sequence::default();
        assert_eq!(feed(&mut seq, ";,."), vec![InputResult::Updated; 3]);
        assert_eq!(seq.column, Some(9), "; is the last column");
        assert_eq!(seq.row, Some(27), ", is row 27");
        assert_eq!(
            seq.subcell,
            Some((8, 2)),
            ". is bottom-right of the subgrid"
        );
        assert_eq!(seq.selection_label(), "; , .");
        assert_eq!(
            press(&mut seq, Key::Space),
            InputResult::Action(Action::MoveOnly)
        );

        let mut slash = Sequence::default();
        assert_eq!(feed(&mut slash, ";;/"), vec![InputResult::Updated; 3]);
        assert_eq!(slash.selection_label(), "; ; /");
    }

    #[test]
    fn invalid_keys_are_rejected_without_changing_selection() {
        let stages = [
            Sequence::default(),
            Sequence {
                column: Some(0),
                ..Sequence::default()
            },
            Sequence {
                column: Some(0),
                row: Some(0),
                subcell: None,
            },
            Sequence {
                column: Some(0),
                row: Some(0),
                subcell: Some((4, 1)),
            },
        ];
        for before in stages {
            for bad in ['1', '[', ' ', '_'] {
                let mut seq = before;
                let result = press(&mut seq, Key::Char(bad));
                let InputResult::Rejected(message) = result else {
                    panic!("{bad:?} should be rejected at {before:?}: {result:?}");
                };
                assert!(!message.is_empty());
                assert_eq!(seq, before, "{bad:?} must not change {before:?}");
            }
        }
    }

    #[test]
    fn non_action_keys_are_rejected_once_subcell_exists() {
        let mut seq = Sequence {
            column: Some(1),
            row: Some(2),
            subcell: Some((0, 0)),
        };
        let before = seq;
        for key in ['Q', 'W', 'A', ';', ',', '.', '/', 'X'] {
            let result = press(&mut seq, Key::Char(key));
            assert!(
                matches!(result, InputResult::Rejected(_)),
                "{key}: {result:?}"
            );
            assert_eq!(seq, before);
        }
    }

    #[test]
    fn lowercase_keys_work_like_their_uppercase_variants() {
        let mut lower = Sequence::default();
        let mut upper = Sequence::default();
        assert_eq!(feed(&mut lower, "ag"), vec![InputResult::Updated; 2]);
        assert_eq!(feed(&mut upper, "AG"), vec![InputResult::Updated; 2]);
        assert_eq!(lower, upper);
        assert_eq!(lower.selection_label(), "A G");
    }

    #[test]
    fn escape_dismisses_without_mutating() {
        let mut seq = Sequence {
            column: Some(3),
            row: Some(4),
            subcell: Some((2, 1)),
        };
        let before = seq;
        assert_eq!(press(&mut seq, Key::Escape), InputResult::Dismiss);
        assert_eq!(seq, before);
    }

    #[test]
    fn clear_resets_every_stage() {
        let mut seq = Sequence::default();
        feed(&mut seq, "AQG");
        seq.clear();
        assert_eq!(seq, Sequence::default());
        assert_eq!(seq.progress(), 0);
        assert!(!seq.is_complete());
        assert!(!seq.is_action_ready());
    }
}
