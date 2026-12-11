//! # Storage Module
//!
//! Keeps the game in the browser's `localStorage`, so that it survives the
//! page being closed or the phone killing the app in the background, along
//! with the time played on it.
//!
//! This is a thin layer: the text format and every check on what is read
//! back live in [`Game::encode`] and [`Game::decode`]. Here we only move
//! that text in and out of storage. Storage that is missing or refuses
//! access (private browsing, disabled site data, a full quota) is not an
//! error: [`load`] then finds nothing and [`save`] does nothing.
//!
//! Outside the browser (native builds and tests) there is no storage at all.

use crate::game::Game;

/// The `localStorage` key holding the saved game.
pub const KEY: &str = "sudoku.game";

/// Reads the saved game and the seconds played on it, if there is a valid
/// one.
///
/// Returns `None` when storage is unavailable, nothing is saved, or the
/// saved text is not a game [`Game::decode`] accepts.
#[cfg(target_arch = "wasm32")]
#[must_use]
pub fn load() -> Option<(Game, u32)> {
    Game::decode(&read(KEY)?)
}

/// Saves `game`, played for `elapsed` seconds, replacing any previous save.
/// Failures are ignored: the game simply won't be restored next time.
#[cfg(target_arch = "wasm32")]
pub fn save(game: &Game, elapsed: u32) {
    write(KEY, &game.encode(elapsed));
}

#[cfg(target_arch = "wasm32")]
fn read(key: &str) -> Option<String> {
    storage()?.get_item(key).ok()?
}

#[cfg(target_arch = "wasm32")]
fn write(key: &str, value: &str) {
    if let Some(storage) = storage() {
        // A full or read-only storage only costs us the save.
        drop(storage.set_item(key, value));
    }
}

/// The page's `localStorage`, if it exists and we may use it.
#[cfg(target_arch = "wasm32")]
fn storage() -> Option<web_sys::Storage> {
    web_sys::window()?.local_storage().ok()?
}

/// Reads the saved game. Outside the browser there is none.
#[cfg(not(target_arch = "wasm32"))]
#[must_use]
pub const fn load() -> Option<(Game, u32)> {
    None
}

/// Saves `game`. Outside the browser this does nothing.
#[cfg(not(target_arch = "wasm32"))]
pub const fn save(_game: &Game, _elapsed: u32) {}
