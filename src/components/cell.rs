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
#[allow(clippy::module_name_repetitions)]
#[allow(clippy::struct_excessive_bools)]
#[derive(Props, Clone, PartialEq, Eq)]
pub struct CellProps {
    index: u8,
    value: u8,
    given: bool,
    selected: bool,
    related: bool,
    conflicting: bool,
}

/// Represents a cell in a Sudoku puzzle.
///
/// Clicking the cell selects it in the shared [`Game`].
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
        (props.conflicting, "conflict"),
    ] {
        if on {
            if !class.is_empty() {
                class.push(' ');
            }
            class.push_str(name);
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
                game.write().select(index);
            },
            class: "{class}",
            id: "{index}",
            "{value}"
        }
    )
}
