//! # Board Module
//!
//! The `board` module is responsible for defining and rendering the Sudoku
//! board.
//! It includes the logic for laying out the cells in a grid
//! and the buttons that act on the game.
//!
//! This module provides the [`SudokuBoard()`] component,
//! which is the central element of the Sudoku game interface,
//! displaying the puzzle to the user and allowing interaction
//! with individual cells.
//!
//! All game state lives in a single [`Signal<Game>`](Game) provided as
//! context by [`App`](crate::app::App). The components here only render it
//! and call one [`Game`] method per user action.

use dioxus::prelude::*;

use crate::components::cell::Cell;
use crate::components::new_game::{NewButton, NewGame};
use crate::game::{Game, MAX_MISTAKES, Snapshot, are_peers};
use crate::storage::Session;

/// Component Props for [`NumberButton`]
///
/// - `number: u8`: the digit rendered in the button, which the button writes
///   to the selected cell.
/// - `disabled: bool`: whether the button is off, as on a finished game.
#[derive(Props, Copy, Clone, PartialEq, Eq)]
struct NumberButtonProps {
    number: u8,
    complete: bool,
    pencil: bool,
    disabled: bool,
}

/// Component to render a number button
///
/// This component renders buttons that are used to interact with the board.
/// They write their digit to the selected cell, unless it is a given.
#[component]
fn NumberButton(props: NumberButtonProps) -> Element {
    let number = props.number;
    let mut game = use_context::<Signal<Game>>();
    let mut edits = use_context::<Session>().edits;

    rsx!(
        button {
            class: if props.complete { "number complete" } else { "number" },
            aria_label: props.complete.then(|| format!("{number}, complete")),
            disabled: props.disabled,
            onclick: move |_| {
                let changed = if props.pencil {
                    game.write().pencil(number)
                } else {
                    game.write().enter(number)
                };
                if changed {
                    edits.set(());
                }
            },
            "{number}"
        }
    )
}

/// Component Props for [`IconButton`]
///
/// - `kind: &'static str`: the CSS class that picks the button's icon.
/// - `label: &'static str`: the text under the icon, which is also the
///   button's accessible name.
/// - `disabled: bool`: whether the button is off, as on a finished game.
/// - `onclick: EventHandler<MouseEvent>`: what the button does.
#[derive(Props, Clone, PartialEq)]
struct IconButtonProps {
    kind: &'static str,
    label: &'static str,
    disabled: bool,
    onclick: EventHandler<MouseEvent>,
}

/// Component to render a button that shows an icon over a text label
///
/// The icon is drawn by the stylesheet from the button's `kind` class and
/// hidden from assistive technology; the label names the button.
#[component]
fn IconButton(props: IconButtonProps) -> Element {
    rsx!(button {
        class: "icon {props.kind}",
        disabled: props.disabled,
        onclick: move |event| props.onclick.call(event),
        span { class: "glyph", aria_hidden: "true" }
        span { class: "label", "{props.label}" }
    })
}

/// Component to render the solved or game over message.
///
/// The live region is always in the page, so that screen readers announce
/// the message when it appears; it is empty until the game is finished.
/// The message offers a new game, through the new game dialog.
#[component]
fn SolvedMessage(solved: bool, over: bool) -> Element {
    let new_game = use_context::<NewGame>();

    rsx!(div {
        class: if over { "status over" } else { "status" },
        role: "status",
        if solved {
            p {
                strong { "Solved!" }
                " Well done."
            }
        }
        if over {
            p {
                strong { "Game over." }
                " You made {MAX_MISTAKES} mistakes."
            }
        }
        if solved || over {
            button {
                class: "play-again",
                onclick: move |_| new_game.open(),
                "New game"
            }
        }
    })
}

/// Component to render a Sudoku board and its controls.
///
/// This component renders the board of the [`Game`] found in context,
/// the solved message, the number pad (digits 1 to 9 and an erase button,
/// laid out as two rows of five by the stylesheet) and the hint, undo and
/// new game buttons:
///
/// - The digits write themselves to the selected cell, unless it is a given.
/// - Erase empties the selected cell, unless it is a given.
/// - Hint fills one empty cell with its correct value, or, on a full board,
///   corrects one wrong entry, and selects that cell. See [`Game::hint`].
/// - Undo takes back the last move (a digit, a deletion or a hint) and
///   selects the cell it changed.
/// - New opens the new game dialog, which asks for a level and warns if
///   there is work to lose. See [`NewGame`].
///
/// Each wrong digit is a mistake, and stays marked while it is on the
/// board. Once the puzzle is solved, or the last mistake is made, every
/// button but New is off: a finished game is final.
///
/// The board is a single Tab stop and a `listbox` of 81 cells; see the
/// [`cell`](crate::components::cell) module. Every button also has a key,
/// handled by `public/keys.js` through the same buttons.
///
/// Each cell in the board is represented as a [`Cell`].
/// Cells that were generated by the initial puzzle are givens,
/// i.e cannot have their values changed by the user.
#[allow(clippy::module_name_repetitions)]
#[component]
pub fn SudokuBoard() -> Element {
    let mut game = use_context::<Signal<Game>>();
    let mut edits = use_context::<Session>().edits;
    let mut pencil = use_context::<Signal<bool>>();
    let marking = pencil();
    let state = game.read();
    let Snapshot {
        board,
        wrong,
        conflicts,
        solved,
        over,
        can_undo,
        notes,
        complete,
    } = use_context::<Memo<Snapshot>>()();
    let selected = state.selected();
    let finished = solved || over;
    let editable = !finished && selected.is_some_and(|cell| !state.is_given(cell));
    let highlighted = selected.map_or(0, |i| board[usize::from(i)]);
    let erasable =
        editable && (highlighted != 0 || selected.is_some_and(|i| notes[usize::from(i)] != 0));

    let cells = (0..81u8).zip(board).zip(conflicts).zip(wrong).map(
        |(((index, value), conflicting), wrong)| {
            rsx!(Cell {
                key: "{index}",
                index,
                value,
                given: state.is_given(index),
                notes: notes[usize::from(index)],
                matching: highlighted != 0 && value == highlighted && selected != Some(index),
                selected: selected == Some(index),
                related: selected.is_some_and(|s| are_peers(s, index)),
                conflicting,
                // the board's single Tab stop
                focusable: index == selected.unwrap_or(0),
                wrong,
            })
        },
    );

    rsx!(
        div {
            id: "container",
            class: if solved { "board solved" } else if over { "board over" } else { "board" },
            role: "listbox",
            aria_label: "Sudoku board",
            {cells}
        }

        SolvedMessage { solved, over }

        div {
            class: "pad",
            for number in 1..=9 {
                NumberButton {
                    number,
                    complete: complete[usize::from(number)],
                    pencil: marking,
                    disabled: !editable || if marking { highlighted != 0 } else { highlighted == number },
                }
            }
            IconButton {
                kind: "delete",
                label: "Erase",
                disabled: !erasable,
                onclick: move |_| {
                    if game.write().erase() { edits.set(()); }
                },
            }
        }

        div {
            class: "actions",
            IconButton {
                kind: "hint",
                label: "Hint",
                disabled: finished,
                onclick: move |_| {
                    if game.write().hint(&mut rand::thread_rng()).is_some() { edits.set(()); }
                },
            }
            IconButton {
                kind: "undo",
                label: "Undo",
                disabled: !can_undo,
                onclick: move |_| {
                    if game.write().undo().is_some() { edits.set(()); }
                },
            }
            button {
                class: "icon pencil",
                aria_pressed: if marking { "true" } else { "false" },
                disabled: finished,
                onclick: move |_| pencil.toggle(),
                svg {
                    width: "24", height: "24", view_box: "0 0 24 24",
                    fill: "none", stroke: "currentColor", stroke_width: "1.5",
                    "aria-hidden": "true",
                    path { d: "M4 16 17 3 21 7 8 20 3 21Z M14 6 18 10 M4 16 8 20" }
                }
                span { class: "label", "Notes" }
            }
            NewButton {}
        }
    )
}
