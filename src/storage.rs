//! Persistence for one browser tab. The exact string we read or last wrote is
//! our revision, including for legacy saves. Never replace a different revision.

use crate::game::{Difficulty, Game, NOTES_VERSION, SAVE_VERSION};
use dioxus::prelude::*;

pub const KEY: &str = "sudoku.game";
pub const LEVEL_KEY: &str = "sudoku.level";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Problem {
    Unavailable,
    Corrupt,
    Unsupported,
    Changed,
    WriteFailed,
}

impl Problem {
    #[must_use]
    pub const fn message(self) -> &'static str {
        match self {
            Self::Unavailable => "Storage is unavailable. Progress here won’t be saved.",
            Self::Corrupt => "The saved game is damaged. Start a new game to replace it.",
            Self::Unsupported => {
                "This save needs a different app version. Start a new game to replace it."
            }
            Self::Changed => {
                "Another tab changed the save. This tab won’t save. Reload to resume the latest game."
            }
            Self::WriteFailed => {
                "Couldn’t save progress. Check available storage and site permissions."
            }
        }
    }

    #[must_use]
    pub const fn protected(self) -> bool {
        matches!(self, Self::Corrupt | Self::Unsupported)
    }
}

fn decode(text: &str) -> Result<(Game, u32), Problem> {
    let version = text.split(';').next().unwrap_or_default();
    if !matches!(version, "1" | SAVE_VERSION | NOTES_VERSION) && version.parse::<u32>().is_ok() {
        return Err(Problem::Unsupported);
    }
    Game::decode(text).ok_or(Problem::Corrupt)
}

/// Shared by normal updates and synchronous page lifecycle callbacks.
#[derive(Clone, Copy)]
pub struct Session {
    revision: Signal<Option<String>>,
    /// The save effect tracks accepted moves, not transient cell selection.
    pub edits: Signal<()>,
    pub problem: Signal<Option<Problem>>,
}

impl Session {
    #[must_use]
    pub fn load() -> (Self, Game, u32, Difficulty) {
        let level = read(LEVEL_KEY)
            .ok()
            .flatten()
            .as_deref()
            .and_then(Difficulty::from_code)
            .unwrap_or_default();
        let raw = read(KEY);
        let result = raw
            .as_ref()
            .map_err(|&e| e)
            .and_then(|s| s.as_deref().map(decode).transpose());
        let session = Self {
            revision: Signal::new(raw.ok().flatten()),
            edits: Signal::new(()),
            problem: Signal::new(result.as_ref().err().copied()),
        };
        let (game, elapsed) = result
            .ok()
            .flatten()
            .unwrap_or_else(|| (Game::new(level), 0));
        (session, game, elapsed, level)
    }

    /// Called only after the new game dialog warns about replacing the save.
    pub fn allow_replacement(mut self) {
        if self.problem.peek().is_some_and(Problem::protected) {
            self.problem.set(None);
        }
    }

    fn report(mut self, problem: Option<Problem>) {
        if *self.problem.peek() != problem {
            self.problem.set(problem);
        }
    }

    #[must_use]
    pub fn check(self) -> bool {
        if !matches!(*self.problem.peek(), None | Some(Problem::WriteFailed)) {
            return false;
        }
        match read(KEY) {
            Ok(raw) if raw == *self.revision.peek() => return true,
            Ok(_) => self.report(Some(Problem::Changed)),
            Err(e) => self.report(Some(e)),
        }
        false
    }

    pub fn save(mut self, game: &Game, elapsed: u32) {
        if !self.check() {
            return;
        }
        let text = game.encode(elapsed);
        if self.revision.peek().as_ref() == Some(&text) {
            return;
        }
        if write(KEY, &text).is_err() {
            self.report(Some(Problem::WriteFailed));
            return;
        }
        self.revision.set(Some(text));
        self.report(None);
    }
}

/// Serialize concurrent foreground saves across tabs when Web Locks are available.
///
/// Lifecycle events still flush synchronously because a page can be discarded
/// before an asynchronous lock is granted. Both paths check the revision.
#[cfg(target_arch = "wasm32")]
pub fn schedule_save(save: impl Fn() + 'static) {
    use wasm_bindgen::prelude::*;

    #[wasm_bindgen(inline_js = "
        export function withSaveLock(save) {
            if (!navigator.locks) return save();
            navigator.locks.request('sudoku.game', () => save());
        }
    ")]
    extern "C" {
        fn withSaveLock(save: JsValue);
    }
    let callback = dioxus::core::Runtime::wrap_closure(move |()| save());
    withSaveLock(Closure::once_into_js(move || callback(())));
}

#[cfg(not(target_arch = "wasm32"))]
pub fn schedule_save(save: impl FnOnce()) {
    save();
}

pub fn save_level(level: Difficulty) {
    // The preference is optional. Only game save failures need a warning.
    let _ = write(LEVEL_KEY, level.code());
}

#[cfg(target_arch = "wasm32")]
fn storage() -> Result<web_sys::Storage, Problem> {
    web_sys::window()
        .and_then(|w| w.local_storage().ok().flatten())
        .ok_or(Problem::Unavailable)
}

#[cfg(target_arch = "wasm32")]
fn read(key: &str) -> Result<Option<String>, Problem> {
    storage()?.get_item(key).map_err(|_| Problem::Unavailable)
}

#[cfg(target_arch = "wasm32")]
fn write(key: &str, value: &str) -> Result<(), Problem> {
    storage()?
        .set_item(key, value)
        .map_err(|_| Problem::WriteFailed)
}

#[cfg(not(target_arch = "wasm32"))]
const fn read(_: &str) -> Result<Option<String>, Problem> {
    Err(Problem::Unavailable)
}

#[cfg(not(target_arch = "wasm32"))]
#[allow(clippy::missing_const_for_fn)]
fn write(_: &str, _: &str) -> Result<(), Problem> {
    Err(Problem::Unavailable)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn distinguishes_unknown_versions_from_damaged_saves() {
        assert_eq!(decode("99;future"), Err(Problem::Unsupported));
        for bad in ["garbage", "", "2;truncated", "1;invalid"] {
            assert_eq!(decode(bad), Err(Problem::Corrupt));
        }
    }
}
