//! The boundary round a profile's turn of the event loop. A panic
//! inside one open profile must not take the others with it: the shell
//! reaches a profile only through [`Guarded::turn`], which catches the
//! panic, tears that profile down and files a [`Fault`]; [`Faults`]
//! says whether the profile is opened again. What a caught panic left
//! half-changed is thrown away with the profile, which is why the
//! boundary is here and no finer.
#![allow(dead_code)]

use std::any::Any;
use std::collections::HashMap;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::time::{Duration, Instant};

/// A profile that faults again this soon after being reopened stays
/// closed.
pub(crate) const REFAULT_WINDOW: Duration = Duration::from_secs(60);

/// Run `f`; a panic inside it comes back as its message. The panic hook
/// has already written the report by the time this returns.
pub(crate) fn contain<R>(f: impl FnOnce() -> R) -> Result<R, String> {
    catch_unwind(AssertUnwindSafe(f)).map_err(|payload| message_of(payload.as_ref()))
}

fn message_of(payload: &(dyn Any + Send)) -> String {
    if let Some(text) = payload.downcast_ref::<&'static str>() {
        (*text).to_string()
    } else if let Some(text) = payload.downcast_ref::<String>() {
        text.clone()
    } else {
        "a panic with no message".to_string()
    }
}

/// What the shell may ask of an open profile without a turn: answers
/// read off a field, which cannot panic. Everything else is a turn.
pub(crate) trait Contained {
    /// The profile's directory name.
    fn name(&self) -> &str;
    /// The profile's windows are gone and it is on its way out.
    fn is_exiting(&self) -> bool;
    /// One of the profile's windows has the keyboard.
    fn has_focus(&self) -> bool;
    /// `id` is one of the profile's windows.
    fn owns_window(&self, id: winit::window::WindowId) -> bool;
    /// The profile's first window could not be opened.
    fn window_failed(&self) -> bool;
    /// The profile is a guest.
    fn is_guest(&self) -> bool;
    /// Let go of everything after a panic in a turn, each step on its
    /// own, so that what one step cannot do does not keep the next from
    /// being tried.
    fn teardown_after_panic(&mut self);
}

/// Whether a faulted profile is opened again.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Verdict {
    /// Opened again from its session.
    Reopen,
    /// Left closed: it faulted again soon after its last reopening.
    StayClosed,
}

/// A profile's turn panicked.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Fault {
    /// The profile's directory name.
    pub name: String,
    /// The panic's message.
    pub message: String,
    /// Whether the profile is opened again.
    pub verdict: Verdict,
}

/// The faults not yet settled, and when each profile was last reopened
/// after one.
#[derive(Default)]
pub(crate) struct Faults {
    reopened: HashMap<String, Instant>,
    pending: Vec<Fault>,
}

impl Faults {
    /// `name`'s turn panicked at `now`.
    pub(crate) fn record(&mut self, name: &str, message: String, now: Instant) {
        let verdict = match self.reopened.get(name) {
            Some(at) if now.saturating_duration_since(*at) < REFAULT_WINDOW => Verdict::StayClosed,
            _ => Verdict::Reopen,
        };
        self.pending.push(Fault {
            name: name.to_string(),
            message,
            verdict,
        });
    }

    /// The faults since the last call, oldest first.
    pub(crate) fn take(&mut self) -> Vec<Fault> {
        std::mem::take(&mut self.pending)
    }

    /// `name` is about to be opened again. Said before the opening, so
    /// that a panic in the opening itself is a second fault.
    pub(crate) fn reopening(&mut self, name: &str, now: Instant) {
        self.reopened.insert(name.to_string(), now);
    }
}

/// Whether the browser goes on once the faults are settled.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Outcome {
    /// Something is open, or waiting to be reopened.
    GoOn,
    /// Nothing is open and nothing is waiting to be reopened: the
    /// browser ends, and says it failed.
    Fail,
}

/// Whether the browser goes on, given how many profiles are open and
/// how many are waiting to be reopened.
pub(crate) fn outcome(open: usize, waiting_to_reopen: usize) -> Outcome {
    if open == 0 && waiting_to_reopen == 0 {
        Outcome::Fail
    } else {
        Outcome::GoOn
    }
}

/// An open profile behind the boundary.
pub(crate) struct Guarded<P: Contained> {
    inner: P,
    /// Kept apart, so naming a faulted profile reads nothing of it.
    name: String,
    faulted: bool,
}

impl<P: Contained> Guarded<P> {
    /// Wrap an open profile.
    pub(crate) fn new(inner: P) -> Guarded<P> {
        let name = inner.name().to_string();
        Guarded {
            inner,
            name,
            faulted: false,
        }
    }

    /// The profile's directory name.
    pub(crate) fn name(&self) -> &str {
        &self.name
    }

    /// The profile's turn panicked, and it was torn down.
    pub(crate) fn faulted(&self) -> bool {
        self.faulted
    }

    /// A faulted profile is on its way out like a closed one.
    pub(crate) fn is_exiting(&self) -> bool {
        self.faulted || self.inner.is_exiting()
    }

    /// One of the profile's windows has the keyboard; never for a
    /// faulted profile.
    pub(crate) fn has_focus(&self) -> bool {
        !self.faulted && self.inner.has_focus()
    }

    /// `id` is one of the profile's windows; never for a faulted profile.
    pub(crate) fn owns_window(&self, id: winit::window::WindowId) -> bool {
        !self.faulted && self.inner.owns_window(id)
    }

    /// The profile's first window could not be opened.
    pub(crate) fn window_failed(&self) -> bool {
        self.inner.window_failed()
    }

    /// The profile is a guest.
    pub(crate) fn is_guest(&self) -> bool {
        self.inner.is_guest()
    }

    /// One turn of the profile. `None` when it panicked, now or in an
    /// earlier turn: the profile is torn down and takes no more turns.
    pub(crate) fn turn<R>(
        &mut self,
        faults: &mut Faults,
        now: Instant,
        f: impl FnOnce(&mut P) -> R,
    ) -> Option<R> {
        if self.faulted {
            return None;
        }
        let inner = &mut self.inner;
        match contain(|| f(inner)) {
            Ok(value) => Some(value),
            Err(message) => {
                self.faulted = true;
                log::error!("profile {:?} panicked: {message}", self.name);
                if let Err(again) = contain(|| self.inner.teardown_after_panic()) {
                    log::error!("profile {:?}: its teardown panicked: {again}", self.name);
                }
                faults.record(&self.name, message, now);
                None
            }
        }
    }

    /// The profile's last turn (`f` is its shutdown), and its drop. A
    /// faulted profile was torn down already and is only dropped.
    pub(crate) fn end<R>(mut self, f: impl FnOnce(&mut P) -> R) -> Option<R> {
        let result = if self.faulted {
            None
        } else {
            match contain(|| f(&mut self.inner)) {
                Ok(value) => Some(value),
                Err(message) => {
                    log::error!("profile {:?} panicked while closing: {message}", self.name);
                    if let Err(again) = contain(|| self.inner.teardown_after_panic()) {
                        log::error!("profile {:?}: its teardown panicked: {again}", self.name);
                    }
                    None
                }
            }
        };
        let name = self.name.clone();
        if let Err(message) = contain(move || drop(self)) {
            log::error!("profile {name:?}: dropping it panicked: {message}");
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct Stand {
        name: &'static str,
        turns: u32,
        torn_down: u32,
        teardown_panics: bool,
    }

    fn stand(name: &'static str) -> Guarded<Stand> {
        Guarded::new(Stand {
            name,
            ..Stand::default()
        })
    }

    impl Contained for Stand {
        fn name(&self) -> &str {
            self.name
        }
        fn is_exiting(&self) -> bool {
            false
        }
        fn has_focus(&self) -> bool {
            true
        }
        fn owns_window(&self, _id: winit::window::WindowId) -> bool {
            true
        }
        fn window_failed(&self) -> bool {
            false
        }
        fn is_guest(&self) -> bool {
            false
        }
        fn teardown_after_panic(&mut self) {
            self.torn_down += 1;
            if self.teardown_panics {
                panic!("the teardown failed too");
            }
        }
    }

    fn take_turn(profile: &mut Stand) -> u32 {
        profile.turns += 1;
        profile.turns
    }

    #[test]
    fn a_turn_that_panics_tears_that_profile_down_and_the_others_take_theirs() {
        let mut faults = Faults::default();
        let now = Instant::now();
        let mut profiles = [stand("work"), stand("home"), stand("play")];
        let results: Vec<Option<u32>> = profiles
            .iter_mut()
            .map(|p| {
                p.turn(&mut faults, now, |inner| {
                    if inner.name == "home" {
                        panic!("boom in {}", inner.name);
                    }
                    take_turn(inner)
                })
            })
            .collect();
        assert_eq!(results, [Some(1), None, Some(1)]);
        assert!(profiles[1].faulted() && profiles[1].is_exiting());
        assert_eq!(profiles[1].inner.torn_down, 1);
        assert!(!profiles[0].faulted() && !profiles[2].faulted());
        assert_eq!(profiles[0].inner.torn_down + profiles[2].inner.torn_down, 0);
        assert_eq!(
            faults.take(),
            [Fault {
                name: "home".to_string(),
                message: "boom in home".to_string(),
                verdict: Verdict::Reopen,
            }]
        );
        assert!(faults.take().is_empty(), "a fault is settled once");
    }

    #[test]
    fn a_faulted_profile_takes_no_more_turns_and_owns_nothing() {
        let mut faults = Faults::default();
        let now = Instant::now();
        let mut profile = stand("work");
        assert!(profile.has_focus());
        assert_eq!(
            profile.turn(&mut faults, now, |_| -> u32 { panic!("boom") }),
            None
        );
        assert_eq!(profile.turn(&mut faults, now, take_turn), None);
        assert_eq!(profile.inner.turns, 0, "the closure never ran");
        assert_eq!(profile.inner.torn_down, 1, "torn down once");
        assert!(!profile.has_focus());
        assert!(!profile.owns_window(winit::window::WindowId::dummy()));
        assert_eq!(faults.take().len(), 1, "and it faulted once");
    }

    #[test]
    fn the_first_fault_reopens_and_a_second_within_a_minute_stays_closed() {
        let mut faults = Faults::default();
        let start = Instant::now();
        faults.record("work", "first".to_string(), start);
        assert_eq!(faults.take()[0].verdict, Verdict::Reopen);
        faults.reopening("work", start);
        faults.record(
            "work",
            "second".to_string(),
            start + Duration::from_secs(59),
        );
        assert_eq!(faults.take()[0].verdict, Verdict::StayClosed);
        // Another profile's fault is its own first.
        faults.record("home", "first".to_string(), start + Duration::from_secs(59));
        assert_eq!(faults.take()[0].verdict, Verdict::Reopen);
    }

    #[test]
    fn a_fault_a_minute_after_the_reopening_reopens_again() {
        let mut faults = Faults::default();
        let start = Instant::now();
        faults.reopening("work", start);
        faults.record("work", "later".to_string(), start + REFAULT_WINDOW);
        assert_eq!(faults.take()[0].verdict, Verdict::Reopen);
    }

    #[test]
    fn a_teardown_that_panics_is_contained_too() {
        let mut faults = Faults::default();
        let mut profile = Guarded::new(Stand {
            name: "work",
            teardown_panics: true,
            ..Stand::default()
        });
        assert_eq!(
            profile.turn(&mut faults, Instant::now(), |_| -> u32 { panic!("boom") }),
            None
        );
        assert!(profile.faulted());
        assert_eq!(faults.take()[0].message, "boom");
    }

    #[test]
    fn ending_a_profile_runs_its_shutdown_and_a_faulted_one_is_only_dropped() {
        let healthy = stand("work");
        assert_eq!(
            healthy.end(|inner| {
                inner.turns += 1;
                7
            }),
            Some(7)
        );
        let mut faults = Faults::default();
        let mut faulted = stand("home");
        faulted.turn(&mut faults, Instant::now(), |_| panic!("boom"));
        assert_eq!(faulted.end(|_| 7), None, "its shutdown is not run");
        // A shutdown that panics is finished by the teardown.
        let closing = stand("play");
        assert_eq!(closing.end(|_| -> u32 { panic!("boom") }), None);
    }

    #[test]
    fn with_nothing_open_and_nothing_to_reopen_the_browser_fails() {
        assert_eq!(outcome(0, 0), Outcome::Fail);
        assert_eq!(outcome(0, 1), Outcome::GoOn);
        assert_eq!(outcome(2, 0), Outcome::GoOn);
    }

    #[test]
    fn a_contained_panic_gives_its_message() {
        assert_eq!(contain(|| 3), Ok(3));
        assert_eq!(
            contain(|| -> u32 { panic!("plain") }),
            Err("plain".to_string())
        );
        let n = 4;
        assert_eq!(
            contain(|| -> u32 { panic!("made of {n}") }),
            Err("made of 4".to_string())
        );
        assert_eq!(
            contain(|| -> u32 { std::panic::panic_any(17_u8) }),
            Err("a panic with no message".to_string())
        );
    }
}
