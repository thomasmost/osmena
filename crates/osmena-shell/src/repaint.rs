//! When egui wants the next frame. egui asks through a callback, either
//! at once (an animation, a response to input) or after a delay (the
//! caret blink in a focused text field, a tooltip about to appear). A
//! request that is due becomes a redraw request on the window; one that
//! is not becomes a deadline the application waits for with
//! `ControlFlow::WaitUntil`. Treating a delayed request as an immediate
//! one, which `Context::has_requested_repaint` invites, redraws the
//! window continuously while the address bar has focus.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use winit::window::Window;

/// The log target of the repaint tally (`RepaintTally`): one line a beat
/// per window, naming why its frames were drawn. It is recorded only on
/// request: the browser's logger must show it at debug (`RUST_LOG`, or a
/// level above it), and then it is written to that logger and to the run
/// log, see `diagnostics::logger`.
pub(crate) const TALLY_TARGET: &str = "osmena_shell::repaint";

/// The repaint requests of one egui context, and the deadline not yet
/// reached.
pub struct RepaintSchedule {
    /// The earliest moment requested since the last poll; written by
    /// egui's callback from inside a pass.
    requested: Arc<Mutex<Option<Instant>>>,
    /// The earliest moment a frame is wanted at, past the last poll.
    due: Option<Instant>,
}

impl RepaintSchedule {
    /// Install the callback on `ctx` and return the schedule to poll.
    pub fn install(ctx: &egui::Context) -> RepaintSchedule {
        let requested: Arc<Mutex<Option<Instant>>> = Arc::default();
        let shared = requested.clone();
        ctx.set_request_repaint_callback(move |info| request(&shared, info.delay));
        RepaintSchedule {
            requested,
            due: None,
        }
    }

    /// Act on what egui asked for since the last poll: request a redraw
    /// of `window` if a frame is due, and return the moment the next one
    /// is wanted at otherwise, for the event loop to wait until.
    pub fn poll(&mut self, window: &Window) -> Option<Instant> {
        let requested = lock(&self.requested).take();
        self.due = earliest(self.due, requested);
        if self.due.is_some_and(|at| at <= Instant::now()) {
            self.due = None;
            window.request_redraw();
        }
        self.due
    }
}

fn request(requested: &Mutex<Option<Instant>>, delay: Duration) {
    let Some(at) = Instant::now().checked_add(delay) else {
        return;
    };
    let mut earliest_requested = lock(requested);
    *earliest_requested = earliest(*earliest_requested, Some(at));
}

fn lock(requested: &Mutex<Option<Instant>>) -> std::sync::MutexGuard<'_, Option<Instant>> {
    requested
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// The earlier of two optional moments.
pub fn earliest(a: Option<Instant>, b: Option<Instant>) -> Option<Instant> {
    match (a, b) {
        (Some(a), Some(b)) => Some(a.min(b)),
        (a, b) => a.or(b),
    }
}

/// Why this window's frames were drawn, counted between two beats, for
/// the run log: an idle browser that keeps drawing has a cause, and this
/// names it. A frame counts once for each cause of egui's
/// (`Context::repaint_causes`, by the line that asked) and once for each
/// reason the shell itself noted before the frame.
#[derive(Debug, Default)]
pub struct RepaintTally {
    frames: u32,
    unnamed: u32,
    causes: Vec<(String, u32)>,
}

/// The causes a tally's line names; the rest are counted as "more".
const TALLY_NAMES: usize = 6;

impl RepaintTally {
    /// A frame was drawn. `egui` is each cause as egui displays it;
    /// `shell` is what the shell noted since the last frame.
    pub fn frame(&mut self, egui: &[String], shell: &[&str]) {
        self.frames += 1;
        if egui.is_empty() && shell.is_empty() {
            self.unnamed += 1;
        }
        for cause in egui.iter().map(|c| c.trim()).chain(shell.iter().copied()) {
            match self.causes.iter_mut().find(|(name, _)| name == cause) {
                Some((_, count)) => *count += 1,
                None => self.causes.push((cause.to_string(), 1)),
            }
        }
    }

    /// The line for the frames since the last one taken, most frequent
    /// cause first; `None` when no frame was drawn.
    pub fn take_line(&mut self) -> Option<String> {
        let tally = std::mem::take(self);
        if tally.frames == 0 {
            return None;
        }
        let mut causes = tally.causes;
        causes.sort_by_key(|(_, count)| std::cmp::Reverse(*count));
        let more = causes.len().saturating_sub(TALLY_NAMES);
        let mut parts: Vec<String> = causes
            .iter()
            .take(TALLY_NAMES)
            .map(|(name, count)| format!("{count} for {name}"))
            .collect();
        if tally.unnamed > 0 {
            parts.push(format!("{} with no cause named", tally.unnamed));
        }
        if more > 0 {
            parts.push(format!("and {more} more"));
        }
        let frames = if tally.frames == 1 { "frame" } else { "frames" };
        Some(format!(
            "{} {frames} since the last beat: {}",
            tally.frames,
            parts.join(", ")
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_earliest_of_two_moments_wins_and_none_is_ignored() {
        let now = Instant::now();
        let later = now + Duration::from_secs(1);
        assert_eq!(earliest(Some(later), Some(now)), Some(now));
        assert_eq!(earliest(None, Some(later)), Some(later));
        assert_eq!(earliest(Some(now), None), Some(now));
        assert_eq!(earliest(None, None), None);
    }

    #[test]
    fn a_request_keeps_the_earliest_moment() {
        let requested = Mutex::new(None);
        request(&requested, Duration::from_secs(5));
        let far = lock(&requested).expect("a moment was requested");
        request(&requested, Duration::ZERO);
        let near = lock(&requested).expect("a moment was requested");
        assert!(near < far);
        request(&requested, Duration::from_secs(5));
        assert_eq!(
            *lock(&requested),
            Some(near),
            "a later request does not push it back"
        );
        request(&requested, Duration::MAX);
        assert_eq!(
            *lock(&requested),
            Some(near),
            "an overflowing delay is ignored"
        );
    }

    #[test]
    fn a_tally_counts_frames_by_what_asked_for_them() {
        let mut tally = RepaintTally::default();
        tally.frame(&["chrome.rs:5353 ".to_string()], &[]);
        tally.frame(&["chrome.rs:5353 ".to_string()], &["FrameReady"]);
        tally.frame(&[], &[]);
        assert_eq!(
            tally.take_line().as_deref(),
            Some(
                "3 frames since the last beat: 2 for chrome.rs:5353, 1 for FrameReady, 1 with no cause named"
            )
        );
    }

    #[test]
    fn a_tally_with_no_frames_says_nothing_and_starts_over_once_taken() {
        let mut tally = RepaintTally::default();
        assert_eq!(tally.take_line(), None);
        tally.frame(&[], &["input"]);
        assert!(tally.take_line().is_some());
        assert_eq!(tally.take_line(), None);
    }

    #[test]
    fn a_tally_names_at_most_its_six_largest_causes() {
        let mut tally = RepaintTally::default();
        let causes: Vec<String> = (0..9).map(|n| format!("cause-{n}")).collect();
        tally.frame(&causes, &[]);
        let line = tally.take_line().unwrap();
        assert_eq!(line.matches(" for cause-").count(), 6, "{line}");
        assert!(line.ends_with("and 3 more"), "{line}");
    }
}
