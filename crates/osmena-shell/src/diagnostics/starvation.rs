//! Pointer starvation: the pointer is inside the focused browser window
//! and moving, and no pointer event arrives. A pure state machine the
//! window feeds once a beat with what the system says; it answers once
//! per starvation, and once more when events come back.
//!
//! What is ordinary and must never count (each has a test): the window
//! is not focused; the pointer is outside it or the system does not say
//! where it is; a button is down (a drag the system or another view
//! owns); another window is on top under the pointer; files are being
//! dragged in from another application (the system sends no pointer
//! events then, see `file_drop.rs`); a native menu or dialog was open
//! since the last beat; the pointer is not moving; the process stood
//! still between two beats (a suspension is not the pointer's fault).

use std::time::{Duration, Instant};

/// How long a moving pointer may go without an event.
pub(crate) const STARVED_AFTER: Duration = Duration::from_secs(3);

/// A gap between two beats longer than this is a process that stood still
/// (the watchdog's own threshold for a late tick, `TICK` plus `LATE`), so
/// nothing is judged across it.
const SUSPENDED_AFTER: Duration = Duration::from_secs(4);

/// What the window knows at one beat.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Beat {
    /// The time of the beat.
    pub now: Instant,
    /// The window has the keyboard.
    pub focused: bool,
    /// Where the system says the pointer is, in the window's own
    /// pixels, when it is inside the window.
    pub inside: Option<(f64, f64)>,
    /// The system reports a button down.
    pub button_down: bool,
    /// The topmost window under the pointer is this one.
    pub topmost: bool,
    /// Files are being dragged in from another application.
    pub file_drag: bool,
    /// A native menu, a dialog or a window drag ran since the last beat.
    pub modal: bool,
    /// Pointer events the window received since the last beat.
    pub events: u64,
}

/// What one beat concluded about the pointer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Verdict {
    /// Nothing to report.
    Nothing,
    /// No event for `quiet` while the pointer moved: record it, once.
    Starved {
        /// How long the pointer moved with no event.
        quiet: Duration,
    },
}

/// The pointer's history over the beats: where it was, when its quiet
/// began, and whether that quiet was already reported.
#[derive(Debug, Default)]
pub(crate) struct Starvation {
    /// Where the pointer was at the last beat.
    last: Option<(f64, f64)>,
    /// The time of the last beat, for the suspension check.
    last_beat: Option<Instant>,
    /// The first beat that saw the pointer moved with no event.
    quiet_since: Option<Instant>,
    /// Set when `Starved` was answered; holds when the quiet began.
    reported: Option<Instant>,
}

impl Starvation {
    /// Judges one beat, and returns what it concluded.
    pub(crate) fn beat(&mut self, beat: Beat) -> Verdict {
        let moved = match (self.last, beat.inside) {
            (Some(before), Some(now)) => before != now,
            _ => false,
        };
        self.last = beat.inside;
        let suspended = self
            .last_beat
            .replace(beat.now)
            .is_some_and(|before| beat.now.saturating_duration_since(before) > SUSPENDED_AFTER);
        if suspended {
            // Nothing is known of the pointer across a standstill of the
            // process: the quiet is counted again from the next beat.
            self.quiet_since = None;
            return Verdict::Nothing;
        }
        let counts = beat.focused
            && beat.inside.is_some()
            && !beat.button_down
            && beat.topmost
            && !beat.file_drag
            && !beat.modal
            && beat.events == 0;
        if !counts {
            self.quiet_since = None;
            return Verdict::Nothing;
        }
        if !moved {
            // A pointer at rest sends nothing and proves nothing; the
            // clock neither runs out on it nor starts again.
            return Verdict::Nothing;
        }
        let since = *self.quiet_since.get_or_insert(beat.now);
        let quiet = beat.now.saturating_duration_since(since);
        if quiet >= STARVED_AFTER && self.reported.is_none() {
            self.reported = Some(since);
            return Verdict::Starved { quiet };
        }
        Verdict::Nothing
    }

    /// A pointer event arrived at `now`. `Some(after)` when it is the
    /// first since a starvation was reported: how long none had come.
    pub(crate) fn event(&mut self, now: Instant) -> Option<Duration> {
        self.quiet_since = None;
        self.reported
            .take()
            .map(|since| now.saturating_duration_since(since))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A beat `second` seconds in, the pointer moved to a new place each
    /// time, everything else as starvation needs it.
    fn moving(start: Instant, second: u64) -> Beat {
        Beat {
            now: start + Duration::from_secs(second),
            focused: true,
            inside: Some((100.0 + second as f64, 200.0)),
            button_down: false,
            topmost: true,
            file_drag: false,
            modal: false,
            events: 0,
        }
    }

    /// Six beats of a moving pointer with `change` applied to each:
    /// whether any of them was judged starved.
    fn starves(change: impl Fn(&mut Beat)) -> bool {
        let start = Instant::now();
        let mut starvation = Starvation::default();
        (0..6).any(|second| {
            let mut beat = moving(start, second);
            change(&mut beat);
            starvation.beat(beat) != Verdict::Nothing
        })
    }

    #[test]
    fn a_moving_pointer_with_no_events_for_three_seconds_is_starved_once() {
        let start = Instant::now();
        let mut starvation = Starvation::default();
        let verdicts: Vec<Verdict> = (0..8)
            .map(|second| starvation.beat(moving(start, second)))
            .collect();
        // Second 0 has no earlier place to have moved from; the quiet
        // begins at second 1 and is three seconds old at second 4.
        assert_eq!(
            verdicts[4],
            Verdict::Starved {
                quiet: Duration::from_secs(3)
            }
        );
        assert_eq!(
            verdicts.iter().filter(|v| **v != Verdict::Nothing).count(),
            1,
            "recorded once, however long it lasts"
        );
    }

    #[test]
    fn the_first_event_afterwards_says_how_long_none_had_come() {
        let start = Instant::now();
        let mut starvation = Starvation::default();
        for second in 0..5 {
            starvation.beat(moving(start, second));
        }
        assert_eq!(
            starvation.event(start + Duration::from_secs(9)),
            Some(Duration::from_secs(8))
        );
        assert_eq!(starvation.event(start + Duration::from_secs(10)), None);
        // And it can be starved again later.
        let again = start + Duration::from_secs(20);
        let verdicts: Vec<Verdict> = (0..6)
            .map(|second| starvation.beat(moving(again, second)))
            .collect();
        assert!(verdicts.iter().any(|v| *v != Verdict::Nothing));
    }

    #[test]
    fn an_event_before_three_seconds_starts_the_clock_again() {
        let start = Instant::now();
        let mut starvation = Starvation::default();
        for second in 0..8 {
            let mut beat = moving(start, second);
            // An event every third beat: never three quiet seconds.
            beat.events = u64::from(second % 3 == 0);
            assert_eq!(starvation.beat(beat), Verdict::Nothing, "second {second}");
        }
    }

    #[test]
    fn a_pointer_at_rest_is_not_starved() {
        assert!(!starves(|beat| beat.inside = Some((50.0, 50.0))));
    }

    #[test]
    fn nothing_is_starved_while_files_are_dragged_in() {
        assert!(!starves(|beat| beat.file_drag = true));
    }

    #[test]
    fn nothing_is_starved_while_a_button_is_down() {
        assert!(!starves(|beat| beat.button_down = true));
    }

    #[test]
    fn nothing_is_starved_while_a_native_menu_is_open() {
        assert!(!starves(|beat| beat.modal = true));
    }

    #[test]
    fn nothing_is_starved_under_another_window() {
        assert!(!starves(|beat| beat.topmost = false));
    }

    #[test]
    fn nothing_is_starved_in_a_window_without_the_keyboard() {
        assert!(!starves(|beat| beat.focused = false));
    }

    #[test]
    fn nothing_is_starved_while_the_pointer_is_outside_the_window() {
        assert!(!starves(|beat| beat.inside = None));
    }

    #[test]
    fn a_process_suspended_for_a_minute_is_not_starved_on_resuming() {
        let start = Instant::now();
        let mut starvation = Starvation::default();
        for second in 0..4 {
            assert_eq!(starvation.beat(moving(start, second)), Verdict::Nothing);
        }
        // The process stood still for a minute while the pointer moved; the
        // quiet is counted again from the first beat after the standstill,
        // so three seconds from there is the first verdict.
        let resumed: Vec<Verdict> = (63..70)
            .map(|second| starvation.beat(moving(start, second)))
            .collect();
        assert_eq!(
            resumed[4],
            Verdict::Starved {
                quiet: Duration::from_secs(3)
            }
        );
        assert_eq!(
            resumed.iter().filter(|v| **v != Verdict::Nothing).count(),
            1
        );
    }

    #[test]
    fn the_plain_case_does_starve() {
        // The helper the exclusions use does find a starvation when
        // nothing excludes it; otherwise they would all pass vacuously.
        assert!(starves(|_| {}));
    }
}
