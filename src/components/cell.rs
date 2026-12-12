//! # Cell Module
//!
//! The `cell` module contains components representing individual cells in a
//! Sudoku puzzle.
//! It includes a single component, [`Cell`],
//! that represents a cell in a  Sudoku board.
//!
//! [`Cell`] is integral to the Sudoku puzzle,
//! providing interactive elements that players use to input their answers.
//! Each cell component is responsible for rendering its content
//! and handling user input,
//! while conforming to the overall style and rules of the Sudoku game.
//!
//! # Accessibility
//!
//! The board is a `listbox` and each cell one of its 81 `option`s, with
//! `aria-selected` on the selected cell. The cells are flat siblings with no
//! row elements, so the `grid` pattern (which needs `row` parents) does not
//! fit; a single-select listbox is valid on a flat list, and screen readers
//! switch to focus mode in it, so the arrow keys reach the page.
//! Each cell's name, from [`label`], says where it is and what it holds.
//!
//! The board is a single Tab stop (a roving `tabindex`): only the selected
//! cell, or the top-left cell when nothing is selected, is in the Tab order.
//! The keys themselves (arrows, digits, ...) are handled by
//! `public/keys.js`, which acts through the cells and buttons.

use dioxus::prelude::*;

use crate::game::Game;

/// Component Props for [`Cell`]
///
/// - `index: u8`: The unique identifier of the cell in the grid,
///   ranging from 0 to 80.
///   Cells are rendered in index order, so the stylesheet derives each
///   cell's position, and its border lines, from its place in the board.
/// - `value: u8`: The current value of the cell, `0` for an empty cell.
/// - `given: bool`: If the cell is one of the puzzle's clues.
///   Givens cannot be changed by the user.
/// - `selected: bool`: If the cell is the selected one.
/// - `related: bool`: If the cell shares a row, column, or sub-grid with the
///   selected cell.
/// - `conflicting: bool`: If the cell's digit also appears in a related cell.
/// - `focusable: bool`: If the cell is the board's Tab stop: the selected
///   cell, or the top-left cell when nothing is selected.
/// - `wrong: bool`: If the cell holds a player entry that is not its answer.
#[allow(clippy::module_name_repetitions)]
#[allow(clippy::struct_excessive_bools)]
#[derive(Props, Clone, PartialEq, Eq)]
pub struct CellProps {
    index: u8,
    value: u8,
    notes: u16,
    matching: bool,
    given: bool,
    selected: bool,
    related: bool,
    conflicting: bool,
    focusable: bool,
    wrong: bool,
}

/// The accessible name of the cell at `index` holding `value` (`0` when
/// empty).
///
/// It gives the row and column, counted from 1, the digit or "empty", and
/// then whether the cell is a given, a wrong entry, or in conflict.
///
/// For example `"Row 1, column 3: 5, given"`, `"Row 2, column 4: 7, wrong"`
/// or `"Row 9, column 9: empty"`.
#[must_use]
pub fn label(index: u8, value: u8, given: bool, wrong: bool, conflicting: bool) -> String {
    let (row, column) = (index / 9 + 1, index % 9 + 1);
    let mut label = if value == 0 {
        format!("Row {row}, column {column}: empty")
    } else {
        format!("Row {row}, column {column}: {value}")
    };
    if given {
        label.push_str(", given");
    }
    if wrong {
        label.push_str(", wrong");
    }
    if conflicting {
        label.push_str(", conflict");
    }
    label
}

/// Represents a cell in a Sudoku puzzle.
///
/// Clicking the cell (or Enter or Space while it has focus) selects it in
/// the shared [`Game`].
/// Its highlighting states (selected, related, conflicting) are CSS classes,
/// so they compose: a selected cell in conflict shows both.
///
/// # Props
///
/// See [`CellProps`].
///
/// # Errors
///
/// Rendering never fails; the `Result` in [`Element`] is part of the
/// Dioxus component signature.
#[allow(clippy::module_name_repetitions)]
#[allow(clippy::needless_pass_by_value)]
pub fn Cell(props: CellProps) -> Element {
    let mut game = use_context::<Signal<Game>>();
    let index = props.index;

    let mut class = String::new();
    for (on, name) in [
        (!props.given, "input"),
        (props.selected, "selected"),
        (props.related, "related"),
        (props.matching, "matching"),
        (props.conflicting, "conflict"),
        (props.wrong, "wrong"),
    ] {
        if on {
            if !class.is_empty() {
                class.push(' ');
            }
            class.push_str(name);
        }
    }

    let mut name = label(
        index,
        props.value,
        props.given,
        props.wrong,
        props.conflicting,
    );
    if props.notes != 0 {
        name.push_str(", notes");
        for digit in 1..=9u8 {
            if props.notes & (1 << digit) != 0 {
                name.push(' ');
                name.push(char::from(b'0' + digit));
            }
        }
    }

    // Empty cells show nothing
    let value = if props.value == 0 {
        String::new()
    } else {
        props.value.to_string()
    };

    rsx!(
        div {
            onclick: move |_| {
                if game.peek().selected() != Some(index) {
                    game.write().select(index);
                }
            },
            class: "{class}",
            id: "{index}",
            role: "option",
            aria_selected: if props.selected { "true" } else { "false" },
            aria_label: name,
            tabindex: if props.focusable { "0" } else { "-1" },
            if props.notes == 0 {
                "{value}"
            } else {
                span { class: "marks", aria_hidden: "true",
                    for digit in 1..=9u8 {
                        span {
                            if props.notes & (1 << digit) != 0 { "{digit}" }
                        }
                    }
                }
            }
        }
    )
}

#[cfg(test)]
mod tests {
    use super::label;

    #[test]
    fn label_names_the_position_counted_from_one() {
        assert_eq!(label(0, 0, false, false, false), "Row 1, column 1: empty");
        assert_eq!(label(8, 0, false, false, false), "Row 1, column 9: empty");
        assert_eq!(label(9, 0, false, false, false), "Row 2, column 1: empty");
        assert_eq!(label(40, 0, false, false, false), "Row 5, column 5: empty");
        assert_eq!(label(80, 0, false, false, false), "Row 9, column 9: empty");
    }

    #[test]
    fn label_says_what_the_cell_holds() {
        assert_eq!(label(2, 5, true, false, false), "Row 1, column 3: 5, given");
        assert_eq!(label(12, 7, false, false, false), "Row 2, column 4: 7");
        assert_eq!(
            label(12, 7, false, false, true),
            "Row 2, column 4: 7, conflict"
        );
        assert_eq!(
            label(12, 7, false, true, false),
            "Row 2, column 4: 7, wrong"
        );
        assert_eq!(
            label(12, 7, false, true, true),
            "Row 2, column 4: 7, wrong, conflict"
        );
        assert_eq!(
            label(2, 5, true, false, true),
            "Row 1, column 3: 5, given, conflict"
        );
    }
}
