//! # Clock Module
//!
//! The time played on a game, kept apart from [`Game`](crate::game::Game) so
//! that the clock can run without touching the game state, and therefore
//! without re-rendering the board.
//!
//! [`Clock`] is a stopwatch that knows nothing about real time: every
//! method takes the current time, in milliseconds, from the caller. The UI
//! passes the browser's clock; the tests pass whatever they like.

/// A stopwatch counting the time a game has been played.
///
/// It is either paused or running. Time only counts while it runs. Time
/// going backwards (the device clock being set back) counts as no time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Clock {
    /// Milliseconds counted before the current run.
    banked: u64,
    /// When the current run started, if the clock is running.
    since: Option<u64>,
}

impl Clock {
    /// A paused clock showing `seconds`.
    #[must_use]
    pub const fn new(seconds: u32) -> Self {
        Self {
            banked: seconds as u64 * 1000,
            since: None,
        }
    }

    /// Whether the clock is running.
    #[must_use]
    pub const fn is_running(&self) -> bool {
        self.since.is_some()
    }

    /// Starts the clock at `now`. Does nothing if it is already running.
    pub const fn start(&mut self, now: u64) {
        if self.since.is_none() {
            self.since = Some(now);
        }
    }

    /// Pauses the clock at `now`, keeping the time counted so far. Does
    /// nothing if it is already paused.
    pub const fn pause(&mut self, now: u64) {
        self.banked = self.millis(now);
        self.since = None;
    }

    /// The milliseconds counted up to `now`.
    #[must_use]
    pub const fn millis(&self, now: u64) -> u64 {
        match self.since {
            Some(since) => self.banked.saturating_add(now.saturating_sub(since)),
            None => self.banked,
        }
    }

    /// The whole seconds counted up to `now`.
    #[must_use]
    pub fn seconds(&self, now: u64) -> u32 {
        u32::try_from(self.millis(now) / 1000).unwrap_or(u32::MAX)
    }

    /// The milliseconds from `now` until the shown seconds next change, or
    /// a full second if the clock is paused.
    #[must_use]
    pub const fn until_next_second(&self, now: u64) -> u64 {
        if self.is_running() {
            1000 - self.millis(now) % 1000
        } else {
            1000
        }
    }
}

/// Writes `seconds` as `m:ss`, or `h:mm:ss` from one hour on.
#[must_use]
pub fn format_elapsed(seconds: u32) -> String {
    let (hours, minutes, seconds) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes}:{seconds:02}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_clock_is_paused_at_its_seconds() {
        let clock = Clock::new(90);
        assert!(!clock.is_running());
        assert_eq!(clock.seconds(0), 90);
        assert_eq!(clock.seconds(1_000_000), 90, "paused: time does not count");
        assert_eq!(Clock::new(u32::MAX).seconds(0), u32::MAX);
    }

    #[test]
    fn time_counts_only_while_running() {
        let mut clock = Clock::new(0);
        clock.start(10_000);
        assert!(clock.is_running());
        assert_eq!(clock.seconds(10_999), 0);
        assert_eq!(clock.seconds(11_000), 1);
        clock.pause(12_500);
        assert!(!clock.is_running());
        assert_eq!(clock.millis(99_000), 2_500);
        clock.start(50_000);
        assert_eq!(clock.millis(50_400), 2_900, "fractions are kept");
        assert_eq!(clock.seconds(50_500), 3);
    }

    #[test]
    fn start_and_pause_twice_change_nothing() {
        let mut clock = Clock::new(5);
        clock.start(1_000);
        clock.start(4_000);
        assert_eq!(clock.seconds(5_000), 9, "the first start counts");
        clock.pause(6_000);
        clock.pause(9_000);
        assert_eq!(clock.seconds(20_000), 10, "the first pause counts");
    }

    #[test]
    fn time_going_backwards_counts_as_none() {
        let mut clock = Clock::new(3);
        clock.start(10_000);
        assert_eq!(clock.seconds(4_000), 3);
        clock.pause(4_000);
        assert_eq!(clock.seconds(0), 3);
    }

    #[test]
    fn until_next_second_lines_ticks_up_with_the_display() {
        let mut clock = Clock::new(0);
        assert_eq!(clock.until_next_second(123), 1000, "paused");
        clock.start(1_000);
        assert_eq!(clock.until_next_second(1_000), 1000);
        assert_eq!(clock.until_next_second(1_250), 750);
        assert_eq!(clock.until_next_second(1_999), 1);
        let next = 1_250 + clock.until_next_second(1_250);
        assert_eq!(clock.seconds(next), clock.seconds(1_250) + 1);
    }

    #[test]
    fn format_elapsed_uses_minutes_then_hours() {
        for (seconds, text) in [
            (0, "0:00"),
            (5, "0:05"),
            (59, "0:59"),
            (60, "1:00"),
            (754, "12:34"),
            (3599, "59:59"),
            (3600, "1:00:00"),
            (3661, "1:01:01"),
            (36_000 + 59 * 60 + 9, "10:59:09"),
            (u32::MAX, "1193046:28:15"),
        ] {
            assert_eq!(format_elapsed(seconds), text, "{seconds}");
        }
    }
}
