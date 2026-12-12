//! # Timer Module
//!
//! Shows the time played on the current game, as `m:ss`, or `h:mm:ss` from
//! one hour on.
//!
//! The time is a [`Clock`], kept outside the [`Game`] signal: a tick only
//! re-renders the [`TimerDisplay`], never the board. The clock runs while
//! the game is not [finished](Game::is_finished) and the page is visible.
//! It pauses when the page is hidden (phone locked, another app or tab in
//! front), and stops for good once the game is solved or lost.
//!
//! The time is saved with the game (see [`storage`]): with every change to
//! the game, through [`Timer::seconds`], and whenever the page is hidden,
//! shown, closed or reloaded; on a phone, hiding may be the last chance
//! before the browser drops the page. It is not saved on every tick.

use dioxus::prelude::*;

use crate::clock::{Clock, format_elapsed};
use crate::game::Game;
use crate::storage;

/// The clock of the current game, shared through context by [`use_timer`].
#[derive(Clone, Copy)]
pub struct Timer {
    /// The clock itself. Nothing renders from it; it is only ever peeked.
    clock: Signal<Clock>,
    /// The whole seconds shown, which is what the display renders from.
    shown: Signal<u32>,
}

impl Timer {
    /// The whole seconds played so far, without subscribing to them.
    #[must_use]
    pub fn seconds(self) -> u32 {
        self.clock.peek().seconds(now())
    }

    /// Sets the clock back to zero for a new game, running if the page is
    /// visible.
    pub fn restart(mut self) {
        let mut clock = Clock::new(0);
        if !is_hidden() {
            clock.start(now());
        }
        self.clock.set(clock);
        self.refresh();
    }

    /// Runs or pauses the clock: it runs only while the game is in play and
    /// the page is visible.
    fn run(mut self, running: bool) {
        let now = now();
        let mut clock = self.clock.write();
        if running {
            clock.start(now);
        } else {
            clock.pause(now);
        }
        drop(clock);
        self.refresh();
    }

    /// Updates the seconds shown, if they changed.
    fn refresh(mut self) {
        let seconds = self.seconds();
        if *self.shown.peek() != seconds {
            self.shown.set(seconds);
        }
    }
}

/// Provides the [`Timer`] of `game` to every component below, starting from
/// `elapsed` seconds, and keeps it ticking, pausing and saving.
///
/// Call it once, in the root component, with the game signal it provides.
#[must_use]
pub fn use_timer(game: Signal<Game>, elapsed: u32, session: storage::Session) -> Timer {
    let timer = use_context_provider(|| Timer {
        clock: Signal::new(Clock::new(elapsed)),
        shown: Signal::new(elapsed),
    });

    // Runs again whenever the game changes, e.g. when it is finished.
    use_effect(move || {
        let finished = game.read().is_finished();
        timer.run(!finished && !is_hidden());
    });

    // Hiding the page pauses the clock and showing it again resumes it.
    // Either way, and when the page is closed or reloaded (when it may not
    // count as hidden yet), the game is saved with its time.
    use_hook(move || {
        #[cfg(target_arch = "wasm32")]
        if let Some(window) = web_sys::window() {
            let check = js_function(move || {
                let _ = session.check();
            });
            drop(window.add_event_listener_with_callback("storage", &check));
        }
        on_visibility_change(move || {
            timer.run(!is_hidden() && !game.peek().is_finished());
            session.save(&game.peek(), timer.seconds());
        });
    });

    // Checks the clock four times a second, so that the time shown is never
    // more than a quarter of a second behind; it re-renders only when the
    // seconds change.
    use_hook(move || every(TICK, move || timer.refresh()));

    timer
}

/// Component to render the time played, from the [`Timer`] in context.
///
/// Only this component re-renders on a tick.
#[component]
pub fn TimerDisplay() -> Element {
    let timer = use_context::<Timer>();
    let time = format_elapsed((timer.shown)());

    rsx!(span {
        class: "timer",
        // a timer is not announced on every change
        role: "timer",
        "Time {time}"
    })
}

/// How often, in milliseconds, the clock is checked for a new second.
const TICK: i32 = 250;

/// The current time in milliseconds.
#[cfg(target_arch = "wasm32")]
fn now() -> u64 {
    let millis = js_sys::Date::now();
    // A date before 1970 or beyond `u64` is not a clock worth trusting;
    // both saturate, which `Clock` tolerates.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let millis = millis as u64;
    millis
}

/// Whether the page is hidden.
#[cfg(target_arch = "wasm32")]
fn is_hidden() -> bool {
    web_sys::window()
        .and_then(|window| window.document())
        .is_some_and(|document| document.hidden())
}

/// Calls `handler` whenever the page is hidden or shown, and when it is
/// closed. It runs synchronously within the browser event, so that a save
/// it makes is done before the page can go away.
#[cfg(target_arch = "wasm32")]
fn on_visibility_change(handler: impl Fn() + 'static) {
    let Some(window) = web_sys::window() else {
        return;
    };
    let handler = js_function(handler);
    if let Some(document) = window.document() {
        drop(document.add_event_listener_with_callback("visibilitychange", &handler));
    }
    drop(window.add_event_listener_with_callback("pagehide", &handler));
}

/// Calls `handler` every `millis` milliseconds.
#[cfg(target_arch = "wasm32")]
fn every(millis: i32, handler: impl Fn() + 'static) {
    if let Some(window) = web_sys::window() {
        let handler = js_function(handler);
        drop(window.set_interval_with_callback_and_timeout_and_arguments_0(&handler, millis));
    }
}

/// Makes `handler` a JavaScript function that runs it in the Dioxus
/// runtime, which signals need. The function lasts as long as the page.
#[cfg(target_arch = "wasm32")]
fn js_function(handler: impl Fn() + 'static) -> js_sys::Function {
    use wasm_bindgen::JsCast;
    use wasm_bindgen::closure::Closure;

    let handler = dioxus::core::Runtime::wrap_closure(move |()| handler());
    Closure::<dyn Fn()>::new(move || handler(()))
        .into_js_value()
        .unchecked_into()
}

/// The current time. Outside the browser the clock stands still.
#[cfg(not(target_arch = "wasm32"))]
const fn now() -> u64 {
    0
}

/// Whether the page is hidden. Outside the browser there is no page.
#[cfg(not(target_arch = "wasm32"))]
const fn is_hidden() -> bool {
    false
}

/// Outside the browser there is no page to hide.
#[cfg(not(target_arch = "wasm32"))]
fn on_visibility_change(_handler: impl Fn() + 'static) {}

/// Outside the browser nothing ticks.
#[cfg(not(target_arch = "wasm32"))]
fn every(_millis: i32, _handler: impl Fn() + 'static) {}
