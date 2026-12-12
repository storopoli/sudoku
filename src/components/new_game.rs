//! # New Game Module
//!
//! The "New" button, and the "New game" buttons of the solved and game over
//! messages, open the new game dialog, [`NewGameDialog`], which asks for the
//! level of the next game. It is shown inside the page, not with
//! `window.confirm`. While it is open, the rest of the page is inert (see
//! [`NewGame::is_asking`]). It is answered by touch or keyboard:
//!
//! - "Easy", "Medium" or "Hard" starts a new game of that
//!   [`Difficulty`]. The level last chosen is marked, and remembered across
//!   visits (see [`storage::save_level`]).
//! - "Keep playing", <kbd>Esc</kbd> or a tap outside the dialog closes it
//!   and keeps the game.
//!
//! Starting a new game throws the current one away, so the dialog warns
//! about it when there is work to lose: a game with at least one move that
//! is not finished yet (see [`Game::is_in_progress`]). Focus then starts on
//! "Keep playing"; otherwise on the level last chosen.
//!
//! Either way the dialog closes and focus goes back to the "New" button.
//!
//! <kbd>Esc</kbd> is handled by `public/keys.js`, which presses "Keep
//! playing": any Dioxus keyboard handler links its whole keyboard event
//! conversion, about 26 KB of wasm.

use std::rc::Rc;

use dioxus::prelude::*;

use crate::components::timer::Timer;
use crate::game::{Difficulty, Game};
use crate::storage;

/// Where the new game question stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Question {
    /// Not asked.
    Closed,
    /// Showing, waiting for an answer.
    Open,
    /// Just answered: the dialog is gone and focus should go back to the
    /// "New" button once the page is no longer inert.
    Answered,
}

/// The new game question, shared through context by [`use_new_game`].
#[derive(Clone, Copy)]
pub struct NewGame {
    question: Signal<Question>,
    /// The "New" button, which gets focus back when the question closes.
    button: Signal<Option<Rc<MountedData>>>,
    /// The level last chosen, which the dialog marks.
    level: Signal<Difficulty>,
    /// The clock, which a new game sets back to zero.
    timer: Timer,
    session: storage::Session,
}

impl NewGame {
    /// Opens the new game dialog.
    pub fn open(mut self) {
        self.question.set(Question::Open);
    }

    /// Starts a new game of `level`, remembers the choice and closes the
    /// question.
    fn start(mut self, mut game: Signal<Game>, level: Difficulty) {
        self.session.allow_replacement();
        game.write().new_game(level);
        self.timer.restart();
        self.level.set(level);
        if self.session.check() {
            storage::save_level(level);
        }
        self.dismiss();
    }

    /// Whether the question is showing. The rest of the page should then be
    /// inert, so that only the dialog can be reached.
    #[must_use]
    pub fn is_asking(self) -> bool {
        (self.question)() == Question::Open
    }

    /// Closes the question, keeping the current game.
    fn dismiss(mut self) {
        self.question.set(Question::Answered);
    }
}

/// Provides the [`NewGame`] question to every component below, with `level`
/// as the level last chosen and the `timer` to restart, and gives focus back
/// to the "New" button after each answer.
///
/// Call it once, in the root component.
#[must_use]
pub fn use_new_game(level: Difficulty, timer: Timer) -> NewGame {
    let session = use_context::<storage::Session>();
    let new_game = use_context_provider(|| NewGame {
        question: Signal::new(Question::Closed),
        button: Signal::new(None),
        level: Signal::new(level),
        timer,
        session,
    });
    let mut question = new_game.question;
    // Effects run after the DOM is updated, so the page is no longer inert
    // here and the button can take focus.
    use_effect(move || {
        if question() == Question::Answered {
            question.set(Question::Closed);
            if let Some(button) = new_game.button.peek().clone() {
                spawn(async move {
                    // Losing focus is harmless; there is nothing to report.
                    drop(button.set_focus(true).await);
                });
            }
        }
    });
    new_game
}

/// Component to render the "New" button.
///
/// See the [module](self) documentation for what it does. Unlike the other
/// buttons it stays on once the game is finished.
#[component]
pub fn NewButton() -> Element {
    let new_game = use_context::<NewGame>();
    let mut button = new_game.button;

    rsx!(button {
        class: "icon new",
        onmounted: move |event: MountedEvent| button.set(Some(event.data())),
        onclick: move |_| new_game.open(),
        span { class: "glyph", aria_hidden: "true" }
        span { class: "label", "New" }
    })
}

/// Component to render the new game question, while it is open.
///
/// See the [module](self) documentation.
#[component]
pub fn NewGameDialog() -> Element {
    let game = use_context::<Signal<Game>>();
    let new_game = use_context::<NewGame>();

    if !new_game.is_asking() {
        return rsx!();
    }
    let protected = (new_game.session.problem)().is_some_and(storage::Problem::protected);
    let in_progress = protected || game.read().is_in_progress();
    let last = (new_game.level)();

    rsx!(div {
        class: "overlay",
        // a tap outside the dialog
        onclick: move |_| new_game.dismiss(),
        div {
            class: "dialog",
            role: "dialog",
            aria_modal: "true",
            aria_labelledby: "new-game-title",
            aria_describedby: in_progress.then_some("new-game-text"),
            // keeps focus inside the dialog when its text is tapped
            tabindex: "-1",
            onclick: move |event: MouseEvent| event.stop_propagation(),
            h2 { id: "new-game-title", "New game" }
            if in_progress {
                p { id: "new-game-text",
                    if protected { "Starting a new game will replace the unreadable save." }
                    else { "The game you are playing will be lost." }
                }
            }
            p { id: "new-game-levels", class: "choose", "Choose a level:" }
            div {
                class: "levels",
                role: "group",
                aria_labelledby: "new-game-levels",
                for level in Difficulty::ALL {
                    button {
                        key: "{level.code()}",
                        class: if level == last { "level last" } else { "level" },
                        aria_current: (level == last).then_some("true"),
                        onmounted: move |event: MountedEvent| async move {
                            if !in_progress && level == last {
                                // Losing focus is harmless; there is nothing to report.
                                drop(event.set_focus(true).await);
                            }
                        },
                        onclick: move |_| new_game.start(game, level),
                        "{level.name()}"
                    }
                }
            }
            div {
                class: "dialog-actions",
                button {
                    class: "keep",
                    onmounted: move |event: MountedEvent| async move {
                        if in_progress {
                            // Losing focus is harmless; there is nothing to report.
                            drop(event.set_focus(true).await);
                        }
                    },
                    onclick: move |_| new_game.dismiss(),
                    "Keep playing"
                }
            }
        }
    })
}
