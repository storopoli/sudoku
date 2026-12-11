//! # New Game Module
//!
//! Starting a new game throws the current one away, so the "New" button asks
//! first when there is work to lose: a game with at least one move that is
//! not finished yet (see [`Game::is_in_progress`]). Otherwise it starts the
//! new game at once. Either way the new game's timer starts from zero.
//!
//! The question is shown inside the page by [`NewGameDialog`], not with
//! `window.confirm`. While it is open, the rest of the page is inert (see
//! [`NewGame::is_asking`]). It is answered by touch or keyboard:
//!
//! - "New game" starts the new game.
//! - "Keep playing", <kbd>Esc</kbd> or a tap outside the dialog closes it
//!   and keeps the game.
//!
//! Either way the dialog closes and focus goes back to the "New" button.
//!
//! <kbd>Esc</kbd> is handled by `public/keys.js`, which presses "Keep
//! playing": any Dioxus keyboard handler links its whole keyboard event
//! conversion, about 26 KB of wasm.

use std::rc::Rc;

use dioxus::prelude::*;

use crate::components::timer::Timer;
use crate::game::Game;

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
    /// The clock, which a new game sets back to zero.
    timer: Timer,
}

impl NewGame {
    /// Starts a new game, after asking if the current one is in progress.
    pub fn request(mut self, game: Signal<Game>) {
        if game.read().is_in_progress() {
            self.question.set(Question::Open);
        } else {
            self.start(game);
        }
    }

    /// Starts a new game, with its timer at zero.
    fn start(self, mut game: Signal<Game>) {
        game.write().new_game();
        self.timer.restart();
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

/// Provides the [`NewGame`] question to every component below, with the
/// `timer` to restart, and gives focus back to the "New" button after each
/// answer.
///
/// Call it once, in the root component.
#[must_use]
pub fn use_new_game(timer: Timer) -> NewGame {
    let new_game = use_context_provider(|| NewGame {
        question: Signal::new(Question::Closed),
        button: Signal::new(None),
        timer,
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
    let game = use_context::<Signal<Game>>();
    let new_game = use_context::<NewGame>();
    let mut button = new_game.button;

    rsx!(button {
        class: "icon new",
        onmounted: move |event: MountedEvent| button.set(Some(event.data())),
        onclick: move |_| new_game.request(game),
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

    rsx!(div {
        class: "overlay",
        // a tap outside the dialog
        onclick: move |_| new_game.dismiss(),
        div {
            class: "dialog",
            role: "dialog",
            aria_modal: "true",
            aria_labelledby: "new-game-title",
            aria_describedby: "new-game-text",
            // keeps focus inside the dialog when its text is tapped
            tabindex: "-1",
            onclick: move |event: MouseEvent| event.stop_propagation(),
            h2 { id: "new-game-title", "Start a new game?" }
            p { id: "new-game-text", "The game you are playing will be lost." }
            div {
                class: "dialog-actions",
                button {
                    class: "keep",
                    onmounted: move |event: MountedEvent| async move {
                        // Losing focus is harmless; there is nothing to report.
                        drop(event.set_focus(true).await);
                    },
                    onclick: move |_| new_game.dismiss(),
                    "Keep playing"
                }
                button {
                    class: "confirm",
                    onclick: move |_| {
                        new_game.start(game);
                        new_game.dismiss();
                    },
                    "New game"
                }
            }
        }
    })
}
