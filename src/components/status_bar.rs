//! # Status Bar Module
//!
//! The row at the top of the game: its level, the mistakes made out of the
//! [`MAX_MISTAKES`] allowed, and the time played.

use dioxus::prelude::*;

use crate::components::timer::TimerDisplay;
use crate::game::{Game, MAX_MISTAKES};

/// Component to render the status row of the [`Game`] in context.
///
/// It re-renders when the game changes; the time inside it is its own
/// component, [`TimerDisplay`], so that a tick re-renders only that.
#[allow(clippy::module_name_repetitions)]
#[component]
pub fn StatusBar() -> Element {
    let game = use_context::<Signal<Game>>();
    let state = game.read();
    let level = state.difficulty().name();
    let mistakes = state.mistakes();

    rsx!(div {
        class: "hud",
        span { class: "level", "{level}" }
        span {
            class: if mistakes > 0 { "mistakes made" } else { "mistakes" },
            aria_live: "polite",
            aria_atomic: "true",
            "Mistakes: {mistakes}/{MAX_MISTAKES}"
        }
        TimerDisplay {}
        if mistakes > 0 && mistakes < MAX_MISTAKES {
            small { class: "mistake-rule", "Undo keeps the mistake count." }
        }
    })
}
