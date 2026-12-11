//! # Status Bar Module
//!
//! The row at the top of the game: the mistakes made out of the
//! [`MAX_MISTAKES`] allowed.

use dioxus::prelude::*;

use crate::game::{Game, MAX_MISTAKES};

/// Component to render the status row of the [`Game`] in context.
#[allow(clippy::module_name_repetitions)]
#[component]
pub fn StatusBar() -> Element {
    let game = use_context::<Signal<Game>>();
    let mistakes = game.read().mistakes();

    rsx!(div {
        class: "hud",
        span {
            class: if mistakes > 0 { "mistakes made" } else { "mistakes" },
            "Mistakes: {mistakes}/{MAX_MISTAKES}"
        }
    })
}
