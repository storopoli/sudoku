//! # App Module
//!
//! The `app` module contains the main application logic for the Sudoku game.
//! It includes the setup and rendering of the main application component,
//! along with any global context or state required for the game.
//!
//! This module is responsible for initializing and launching the game,
//! setting up the environment, and managing the application lifecycle.

use dioxus::prelude::*;

use crate::components::board::SudokuBoard;
use crate::components::new_game::{NewGameDialog, use_new_game};
use crate::components::status_bar::StatusBar;
use crate::components::timer::use_timer;

use crate::storage;

/// This function sets up the main environment for
/// the Sudoku game in a web browser, provides the game state,
/// a single [`Signal<Game>`](crate::game::Game), as context, along with its
/// [`Timer`](crate::components::timer::Timer),
/// and renders the status row and the main [`SudokuBoard()`] component.
///
/// The game starts from the one [saved](crate::storage) in the browser, if
/// there is a valid one, and is saved again, with its time, after every
/// move. Selection is included with the next move or on page hide. Otherwise a new game starts at the level last chosen, or at
/// [`Medium`](crate::game::Difficulty::Medium) on a first visit.
///
/// It is designed to be used as the root of the web application,
/// orchestrating the entire Sudoku game and its user interface.
///
/// Its styles are in `public/style.css`, which `index.html` links so that
/// they apply before the app has loaded.
#[component]
pub fn App() -> Element {
    // the whole game state, shared with every component,
    // resumed from the last visit when possible
    let (session, game, elapsed, level) = use_hook(|| {
        let (session, game, elapsed, level) = storage::Session::load();
        (session, Signal::new(game), elapsed, level)
    });
    use_context_provider(|| session);
    use_context_provider(|| game);
    let snapshot = use_memo(move || {
        drop(session.edits.read());
        game.peek().snapshot()
    });
    use_context_provider(|| snapshot);
    let timer = use_timer(game, elapsed, session, snapshot);
    // runs again whenever the game changes, but not on a tick
    use_effect(move || {
        // Subscribe here, then read the latest state once we own the lock.
        drop(session.edits.read());
        storage::schedule_save(move || session.save(&game.peek(), timer.seconds()));
    });
    use_context_provider(|| Signal::new(false)); // pencil mode
    let new_game = use_new_game(level, timer);

    rsx!(
        main {
            class: "app",
            // only the new game question can be reached while it is open
            inert: new_game.is_asking().then_some(true),
            h1 { "Sudoku" }

            if let Some(problem) = (session.problem)() {
                p { class: "save-warning", role: "alert", "{problem.message()}" }
            }
            StatusBar {}

            SudokuBoard {}

            footer {
                class: "footer",
                details {
                    class: "help",
                    summary { "How to play & shortcuts" }
                    p { "Fill each row, column and 3×3 box with 1–9. Three mistakes end the game. Undo keeps the mistake count." }
                    p { "Turn on Notes to mark possible digits in empty cells. Tap a digit again to remove it. Entering an answer clears that cell’s notes. A check mark means all nine copies are correct." }
                    p { "Use arrows to move, 1–9 to enter, P for Notes, 0 or Delete to erase, H for a hint, Ctrl or Cmd + Z to undo, N for a new game and Esc to cancel." }
                }
                a {
                    href: "https://github.com/storopoli/sudoku",
                    target: "_blank",
                    rel: "noopener noreferrer",
                    svg {
                        view_box: "0 0 24 24",
                        "aria-hidden": "true",
                        path {
                            d: "M12 2C6.477 2 2 6.477 2 12c0 4.418 2.865 8.166 6.839 9.489.5.092.682-.217.682-.482 0-.237-.009-.866-.014-1.7-2.782.603-3.369-1.34-3.369-1.34-.454-1.156-1.11-1.462-1.11-1.462-.908-.62.069-.608.069-.608 1.003.07 1.532 1.03 1.532 1.03.891 1.529 2.341 1.088 2.912.833.091-.646.349-1.086.635-1.337-2.22-.253-4.555-1.11-4.555-4.943 0-1.091.39-1.984 1.03-2.682-.103-.253-.447-1.27.098-2.646 0 0 .84-.27 2.75 1.026A9.564 9.564 0 0112 7.07c.85.004 1.705.115 2.504.337 1.909-1.296 2.747-1.026 2.747-1.026.547 1.376.203 2.394.1 2.646.64.699 1.028 1.591 1.028 2.682 0 3.841-2.337 4.687-4.565 4.934.359.31.678.92.678 1.852 0 1.336-.012 2.415-.012 2.741 0 .267.18.578.688.48A10.017 10.017 0 0022 12C22 6.477 17.523 2 12 2z"
                        }
                    }
                    "storopoli/sudoku"
                }
            }
        }

        NewGameDialog {}
    )
}
