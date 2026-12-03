//! The boundary round a profile's turn of the event loop. A panic
//! inside one open profile must not take the others with it: the shell
//! reaches a profile only through [`Guarded::turn`], which catches the
//! panic, tears that profile down and files a [`Fault`]; [`Faults`]
//! says whether the profile is opened again. What a caught panic left
//! half-changed is thrown away with the profile, which is why the
//! boundary is here and no finer.
//!
//! A profile that faults while it is closing is ended and never opened
//! again, whatever its clock says: it was closing when its turn panicked
//! (its windows are gone, or a Quit is under way), so there is nothing to
//! bring back. The fault is still a fault: when nothing is left open or
//! waiting to be reopened, the browser ends and says it failed.

use std::any::Any;
use std::collections::{HashMap, HashSet};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::time::{Duration, Instant};

use crate::diagnostics::{PanicNote, take_panic_note};

/// A profile that faults again this soon after being reopened stays
/// closed.
pub(crate) const REFAULT_WINDOW: Duration = Duration::from_secs(60);

/// A caught panic: its message, and what the panic hook did about it on
/// the thread it happened on.
pub(crate) struct Caught {
    /// The panic's message.
    pub message: String,
    /// What the hook did about this panic, taken before anything else ran
    /// on the thread (a teardown's panic would replace it).
    pub note: PanicNote,
}

/// Run `f`; a panic inside it comes back as a [`Caught`]. The panic hook
/// has run for it by the time this returns, and what the hook left is
/// taken here. A note left by an earlier call is discarded first, so a
/// call reads only the note of its own panic.
pub(crate) fn contain_noted<R>(f: impl FnOnce() -> R) -> Result<R, Caught> {
    drop(take_panic_note());
    catch_unwind(AssertUnwindSafe(f)).map_err(|payload| Caught {
        message: message_of(payload.as_ref()),
        note: take_panic_note(),
    })
}

/// Run `f`; a panic inside it comes back as its message (see
/// [`contain_noted`] for what the hook left).
pub(crate) fn contain<R>(f: impl FnOnce() -> R) -> Result<R, String> {
    contain_noted(f).map_err(|caught| caught.message)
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

/// What the shell may ask of an open profile without a turn. Each read
/// takes no lock, borrows no cell and indexes nothing, so it cannot
/// panic; `has_focus` and `owns_window` ask the window system, which
/// answers without panicking. A new read must be one that cannot panic.
/// Everything else is a turn.
pub(crate) trait Contained {
    /// The profile's directory name.
    fn name(&self) -> &str;
    /// The profile's windows are gone and it is on its way out.
    fn is_exiting(&self) -> bool;
    /// The profile's close has begun: its flag is set before any of the
    /// close's work runs, and never cleared. A profile can be closing
    /// before it is exiting (its windows are still standing while the
    /// session is written and its actions run).
    fn is_closing(&self) -> bool;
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
    /// What the panic hook did about this panic.
    pub note: PanicNote,
    /// Whether the profile was closing when its turn panicked, read before
    /// the teardown. A closing fault is ended and never reopened.
    pub closing: bool,
}

/// The faults not yet settled, and when each profile was last reopened
/// after one.
#[derive(Default)]
pub(crate) struct Faults {
    reopened: HashMap<String, Instant>,
    pending: Vec<Fault>,
}

impl Faults {
    /// `name`'s turn panicked at `now`, with `note` what the hook did, and
    /// `closing` whether the profile was closing then.
    pub(crate) fn record(
        &mut self,
        name: &str,
        message: String,
        note: PanicNote,
        closing: bool,
        now: Instant,
    ) {
        let verdict = match self.reopened.get(name) {
            Some(at) if now.saturating_duration_since(*at) < REFAULT_WINDOW => Verdict::StayClosed,
            _ => Verdict::Reopen,
        };
        self.pending.push(Fault {
            name: name.to_string(),
            message,
            verdict,
            note,
            closing,
        });
    }

    /// The faults since the last call, oldest first.
    pub(crate) fn take(&mut self) -> Vec<Fault> {
        std::mem::take(&mut self.pending)
    }

    /// Whether a fault of `name` is pending (not yet taken).
    pub(crate) fn pending_for(&self, name: &str) -> bool {
        self.pending.iter().any(|fault| fault.name == name)
    }

    /// No fault is pending.
    pub(crate) fn is_empty(&self) -> bool {
        self.pending.is_empty()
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

/// How opening a profile again came out, as the shell reports it. A panic
/// inside the opening is a fault of its own, recorded in [`Faults`]; the
/// settling sees it there, whatever the shell returned.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Opening {
    /// The profile is open again.
    Opened,
    /// The engine refused it, without a panic.
    Refused,
    /// It failed in another way (a panic outside any turn): left closed.
    Failed,
}

/// What settling needs of the shell: its faults and its queue, the end of
/// a faulted profile, what a profile that stays closed costs, and an
/// opening. The shell implements it on `Shell`; the tests on a stand-in.
pub(crate) trait Settles {
    /// What an opening needs beside the shell (the event loop).
    type Ctx;
    /// The shell's faults.
    fn faults(&mut self) -> &mut Faults;
    /// The refused openings waiting for the next beat.
    fn waiting(&mut self) -> &mut Vec<Fault>;
    /// A faulted profile is taken out of the open list and dropped (its
    /// turn was torn down already).
    fn end(&mut self, fault: &Fault);
    /// The fault stays closed: nothing is opened for it.
    fn stays_closed(&mut self, fault: &Fault, ctx: &Self::Ctx);
    /// The profile faulted while it was closing: it stays ended, and
    /// nothing is opened or queued for it, whatever its verdict.
    fn ended_closing(&mut self, fault: &Fault);
    /// Open the profile of `fault` again. `again` is false for the last
    /// try of a refused opening.
    fn open(&mut self, fault: &Fault, again: bool, ctx: &Self::Ctx) -> Opening;
}

/// Settle every pending fault, to a fixed point: the profile of each
/// fault is ended, then opened again or left closed, and whatever a
/// reopening faults is settled too before this returns, so nothing
/// pending is left for the caller's next step to see. `retrying` first
/// tries again every opening that was refused before, once.
///
/// Termination: a name is opened at most once in one call (`opened`). A
/// later fault of that name stays closed, whatever its clock says. An
/// opening adds at most one fault, of the name it opens (only the
/// profile being opened takes a turn), and that fault stays closed. So
/// the faults that open something are finite, and the loop ends once they
/// are all taken.
pub(crate) fn settle<S: Settles>(s: &mut S, ctx: &S::Ctx, retrying: bool) {
    let mut opened: HashSet<String> = HashSet::new();
    if retrying {
        for fault in std::mem::take(s.waiting()) {
            opened.insert(fault.name.clone());
            open_once(s, &fault, false, ctx);
        }
    }
    loop {
        let batch = s.faults().take();
        if batch.is_empty() {
            break;
        }
        for fault in batch {
            s.end(&fault);
            // A name that is reopened (or is opening now) is not queued
            // twice, and a closed one leaves the queue.
            s.waiting().retain(|waiting| waiting.name != fault.name);
            if fault.closing {
                s.ended_closing(&fault);
                continue;
            }
            if fault.verdict == Verdict::StayClosed || opened.contains(&fault.name) {
                s.stays_closed(&fault, ctx);
                continue;
            }
            opened.insert(fault.name.clone());
            // A refusal queues the profile for the next beat, unless its
            // opening faulted: that fault is settled by the next round.
            if open_once(s, &fault, true, ctx) {
                s.waiting().push(fault);
            }
        }
    }
}

/// Open `fault`'s profile again, its reopening stamped first so that a
/// panic in the opening is a second fault. `true` when the opening was
/// refused and nothing faulted in it.
fn open_once<S: Settles>(s: &mut S, fault: &Fault, again: bool, ctx: &S::Ctx) -> bool {
    s.faults().reopening(&fault.name, Instant::now());
    let opening = s.open(fault, again, ctx);
    opening == Opening::Refused && !s.faults().pending_for(&fault.name)
}

/// What [`Guarded::end`] found out: the closure's value when it ran and
/// returned, and the panic when the closure or the profile's drop
/// panicked (the first of the two, when both did).
pub(crate) struct Ended<R> {
    /// The closure's value; `None` for a faulted profile (its closure is
    /// not run) and for a closure that panicked.
    pub value: Option<R>,
    /// The panic that ended the profile's closing, if one did.
    pub panic: Option<Caught>,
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
        match contain_noted(|| f(inner)) {
            Ok(value) => Some(value),
            Err(Caught { message, note }) => {
                // Read before the teardown, which may change what the
                // profile is: a profile closing now stays closed.
                let closing = self.inner.is_exiting() || self.inner.is_closing();
                self.faulted = true;
                log::error!("profile {:?} panicked: {message}", self.name);
                if let Err(again) = contain(|| self.inner.teardown_after_panic()) {
                    log::error!("profile {:?}: its teardown panicked: {again}", self.name);
                }
                faults.record(&self.name, message, note, closing, now);
                None
            }
        }
    }

    /// The profile's last turn (`f` is its shutdown), and its drop. A
    /// faulted profile was torn down already and is only dropped, so its
    /// `panic` is `None` unless its drop panicked.
    pub(crate) fn end<R>(mut self, f: impl FnOnce(&mut P) -> R) -> Ended<R> {
        let mut panic = None;
        let value = if self.faulted {
            None
        } else {
            match contain_noted(|| f(&mut self.inner)) {
                Ok(value) => Some(value),
                Err(caught) => {
                    log::error!(
                        "profile {:?} panicked while closing: {}",
                        self.name,
                        caught.message
                    );
                    if let Err(again) = contain(|| self.inner.teardown_after_panic()) {
                        log::error!("profile {:?}: its teardown panicked: {again}", self.name);
                    }
                    panic = Some(caught);
                    None
                }
            }
        };
        let name = self.name.clone();
        if let Err(caught) = contain_noted(move || drop(self)) {
            log::error!("profile {name:?}: dropping it panicked: {}", caught.message);
            panic.get_or_insert(caught);
        }
        Ended { value, panic }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;
    use std::path::PathBuf;

    #[derive(Default)]
    struct Stand {
        name: &'static str,
        turns: u32,
        torn_down: u32,
        teardown_panics: bool,
        /// Whether the profile is closing; its teardown stops it.
        exiting: bool,
        /// Whether the profile's close has begun. Its teardown does not
        /// clear it, as the profile's own flag never is cleared.
        closing: bool,
        /// Whether dropping the profile panics.
        drop_panics: bool,
    }

    impl Drop for Stand {
        fn drop(&mut self) {
            if self.drop_panics {
                panic!("the drop failed");
            }
        }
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
            self.exiting
        }
        fn is_closing(&self) -> bool {
            self.closing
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
            self.exiting = false;
            if self.teardown_panics {
                // What the panic hook leaves for this later panic.
                crate::diagnostics::note_panic_for_test(PanicNote::Written(PathBuf::from(
                    "/reports/teardown-panic.md",
                )));
                panic!("the teardown failed too");
            }
        }
    }

    fn take_turn(profile: &mut Stand) -> u32 {
        profile.turns += 1;
        profile.turns
    }

    /// Stands in for the shell: the open profiles, the faults and the
    /// queue, and what each opening does, one script entry per opening:
    /// `Some(true)` opens, `Some(false)` is refused, `None` panics in the
    /// opening (a fault of its own, and a refusal). An empty script opens.
    #[derive(Default)]
    struct Board {
        faults: Faults,
        waiting: Vec<Fault>,
        open: Vec<String>,
        events: Vec<String>,
        script: VecDeque<Option<bool>>,
        /// Whether a panic in an opening is recorded a minute after the
        /// reopening (at which `Faults` alone would reopen it again).
        late_faults: bool,
        /// For each opening, whether the name was stamped as reopening
        /// when the opening was called.
        stamped: Vec<bool>,
    }

    impl Settles for Board {
        type Ctx = ();
        fn faults(&mut self) -> &mut Faults {
            &mut self.faults
        }
        fn waiting(&mut self) -> &mut Vec<Fault> {
            &mut self.waiting
        }
        fn end(&mut self, fault: &Fault) {
            self.events.push(format!("ended {}", fault.name));
            self.open.retain(|name| *name != fault.name);
        }
        fn stays_closed(&mut self, fault: &Fault, _ctx: &()) {
            self.events.push(format!("stays closed {}", fault.name));
        }
        fn ended_closing(&mut self, fault: &Fault) {
            self.events.push(format!("closing {}", fault.name));
        }
        fn open(&mut self, fault: &Fault, again: bool, _ctx: &()) -> Opening {
            let last = if again { "" } else { " (last try)" };
            self.events.push(format!("open {}{last}", fault.name));
            self.stamped
                .push(self.faults.reopened.contains_key(&fault.name));
            match self.script.pop_front().unwrap_or(Some(true)) {
                Some(true) => {
                    self.open.push(fault.name.clone());
                    Opening::Opened
                }
                Some(false) => Opening::Refused,
                None => {
                    let at = if self.late_faults {
                        Instant::now() + REFAULT_WINDOW
                    } else {
                        Instant::now()
                    };
                    self.faults.record(
                        &fault.name,
                        "boom in the opening".to_string(),
                        PanicNote::Nothing,
                        false,
                        at,
                    );
                    Opening::Refused
                }
            }
        }
    }

    /// A board with `open` profiles, and a fault of each of `faulted`
    /// recorded now, as their turns panicking would.
    fn board_with(open: &[&str], faulted: &[&str]) -> Board {
        let mut board = Board {
            open: open.iter().map(|name| name.to_string()).collect(),
            ..Board::default()
        };
        for name in faulted {
            board.faults.record(
                name,
                "boom".to_string(),
                PanicNote::Nothing,
                false,
                Instant::now(),
            );
        }
        board
    }

    /// A fault of `name` recorded now, while the profile was closing.
    fn closing_fault(board: &mut Board, name: &str) {
        board.faults.record(
            name,
            "boom while closing".to_string(),
            PanicNote::Nothing,
            true,
            Instant::now(),
        );
    }

    #[test]
    fn a_profile_that_faults_again_while_being_reopened_stays_closed_and_is_not_queued() {
        let mut board = board_with(&["work"], &["work"]);
        board.script = VecDeque::from([None]);
        settle(&mut board, &(), false);
        assert_eq!(
            board.events,
            ["ended work", "open work", "ended work", "stays closed work"]
        );
        assert!(board.waiting.is_empty(), "a fault is not a refusal");
        assert!(board.open.is_empty());
        assert!(board.faults.is_empty());
    }

    #[test]
    fn a_refused_opening_is_queued_once_and_tried_once_more_on_the_next_beat() {
        let mut board = board_with(&["work"], &["work"]);
        board.script = VecDeque::from([Some(false), Some(false)]);
        settle(&mut board, &(), false);
        assert_eq!(board.events, ["ended work", "open work"]);
        assert_eq!(board.waiting.len(), 1, "queued once");
        assert_eq!(board.waiting[0].name, "work");
        settle(&mut board, &(), true);
        assert_eq!(
            board.events,
            ["ended work", "open work", "open work (last try)"]
        );
        assert!(board.waiting.is_empty(), "the last try is not queued again");
        assert_eq!(
            outcome(board.open.len(), board.waiting.len()),
            Outcome::Fail
        );
    }

    #[test]
    fn a_fault_that_stays_closed_takes_its_name_off_the_queue() {
        let mut board = board_with(&[], &[]);
        board.waiting.push(Fault {
            name: "work".to_string(),
            message: "refused".to_string(),
            verdict: Verdict::Reopen,
            note: PanicNote::Nothing,
            closing: false,
        });
        board.faults.reopening("work", Instant::now());
        board.faults.record(
            "work",
            "again".to_string(),
            PanicNote::Nothing,
            false,
            Instant::now(),
        );
        settle(&mut board, &(), false);
        assert_eq!(board.events, ["ended work", "stays closed work"]);
        assert!(board.waiting.is_empty());
    }

    #[test]
    fn a_fault_while_closing_is_ended_and_not_reopened_though_its_verdict_says_reopen() {
        let mut board = board_with(&["work"], &[]);
        closing_fault(&mut board, "work");
        assert_eq!(board.faults.pending[0].verdict, Verdict::Reopen);
        settle(&mut board, &(), false);
        assert_eq!(board.events, ["ended work", "closing work"]);
        assert!(board.open.is_empty());
        assert!(board.waiting.is_empty(), "a closing fault is not queued");
        assert!(board.faults.is_empty());
    }

    #[test]
    fn a_fault_while_closing_with_nothing_else_open_leaves_the_browser_to_fail() {
        let mut board = board_with(&["work"], &[]);
        closing_fault(&mut board, "work");
        settle(&mut board, &(), false);
        assert_eq!(
            outcome(board.open.len(), board.waiting.len()),
            Outcome::Fail
        );
    }

    #[test]
    fn a_fault_while_closing_with_another_profile_open_leaves_that_one_running() {
        let mut board = board_with(&["work", "home"], &[]);
        closing_fault(&mut board, "work");
        settle(&mut board, &(), false);
        assert_eq!(board.events, ["ended work", "closing work"]);
        assert_eq!(board.open, ["home"]);
        assert!(board.waiting.is_empty());
        assert_eq!(
            outcome(board.open.len(), board.waiting.len()),
            Outcome::GoOn
        );
    }

    #[test]
    fn a_fault_while_closing_takes_its_name_off_the_queue() {
        let mut board = board_with(&[], &[]);
        board.waiting.push(Fault {
            name: "work".to_string(),
            message: "refused".to_string(),
            verdict: Verdict::Reopen,
            note: PanicNote::Nothing,
            closing: false,
        });
        closing_fault(&mut board, "work");
        settle(&mut board, &(), false);
        assert_eq!(board.events, ["ended work", "closing work"]);
        assert!(board.waiting.is_empty());
    }

    #[test]
    fn a_turn_records_closing_from_the_profile_as_it_was_before_its_teardown() {
        let mut faults = Faults::default();
        let mut closing = stand("work");
        closing.inner.exiting = true;
        assert_eq!(
            closing.turn(&mut faults, Instant::now(), |_| -> u32 { panic!("boom") }),
            None
        );
        assert!(
            faults.take()[0].closing,
            "closing was read before the teardown stopped the profile"
        );
        let mut open = stand("home");
        assert_eq!(
            open.turn(&mut faults, Instant::now(), |_| -> u32 { panic!("boom") }),
            None
        );
        assert!(!faults.take()[0].closing);
    }

    #[test]
    fn a_reopening_that_files_a_fault_a_minute_later_is_still_opened_once() {
        let mut board = board_with(&["work"], &["work"]);
        board.script = VecDeque::from([None]);
        board.late_faults = true;
        settle(&mut board, &(), false);
        assert_eq!(
            board.events,
            ["ended work", "open work", "ended work", "stays closed work"]
        );
        assert!(board.open.is_empty());
        assert!(board.faults.is_empty());
    }

    #[test]
    fn a_reopening_holds_the_name_when_the_opening_is_called() {
        let mut board = board_with(&["work"], &["work"]);
        settle(&mut board, &(), false);
        assert_eq!(board.stamped, [true], "stamped before the opening");
    }

    #[test]
    fn a_fault_whose_reopening_faults_with_no_other_profile_leaves_the_browser_to_fail() {
        let mut board = board_with(&["work"], &["work"]);
        board.script = VecDeque::from([None]);
        settle(&mut board, &(), false);
        assert_eq!(
            outcome(board.open.len(), board.waiting.len()),
            Outcome::Fail
        );
    }

    #[test]
    fn two_profiles_faulting_in_one_turn_are_each_settled() {
        let mut board = board_with(&["work", "home"], &["work", "home"]);
        settle(&mut board, &(), false);
        assert_eq!(
            board.events,
            ["ended work", "open work", "ended home", "open home"]
        );
        assert_eq!(board.open, ["work", "home"]);
        assert!(board.waiting.is_empty() && board.faults.is_empty());
        assert_eq!(
            outcome(board.open.len(), board.waiting.len()),
            Outcome::GoOn
        );
    }

    #[test]
    fn a_reopening_that_always_faults_is_tried_once_and_settling_ends() {
        let mut board = board_with(&["work"], &["work"]);
        board.script = VecDeque::from(vec![None; 3]);
        settle(&mut board, &(), false);
        let openings = board
            .events
            .iter()
            .filter(|event| event.starts_with("open "))
            .count();
        assert_eq!(openings, 1);
        assert_eq!(board.script.len(), 2, "no second opening was tried");
    }

    #[test]
    fn a_fault_carries_what_the_hook_left_for_its_own_panic_and_not_a_later_one_in_its_teardown() {
        let mut faults = Faults::default();
        let mut profile = Guarded::new(Stand {
            name: "work",
            teardown_panics: true,
            ..Stand::default()
        });
        let own = PathBuf::from("/reports/own-panic.md");
        let for_hook = own.clone();
        assert_eq!(
            profile.turn(&mut faults, Instant::now(), move |_| -> u32 {
                crate::diagnostics::note_panic_for_test(PanicNote::Written(for_hook));
                panic!("boom")
            }),
            None
        );
        assert_eq!(faults.take()[0].note, PanicNote::Written(own));
    }

    #[test]
    fn a_contained_call_reads_only_the_note_of_its_own_panic() {
        crate::diagnostics::note_panic_for_test(PanicNote::Written(PathBuf::from(
            "/reports/stale.md",
        )));
        let caught = contain_noted(|| -> u32 { panic!("fresh") }).unwrap_err();
        assert_eq!(caught.message, "fresh");
        assert_eq!(caught.note, PanicNote::Nothing);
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
                note: PanicNote::Nothing,
                closing: false,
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
        faults.record(
            "work",
            "first".to_string(),
            PanicNote::Nothing,
            false,
            start,
        );
        assert_eq!(faults.take()[0].verdict, Verdict::Reopen);
        faults.reopening("work", start);
        faults.record(
            "work",
            "second".to_string(),
            PanicNote::Nothing,
            false,
            start + Duration::from_secs(59),
        );
        assert_eq!(faults.take()[0].verdict, Verdict::StayClosed);
        // Another profile's fault is its own first.
        faults.record(
            "home",
            "first".to_string(),
            PanicNote::Nothing,
            false,
            start + Duration::from_secs(59),
        );
        assert_eq!(faults.take()[0].verdict, Verdict::Reopen);
    }

    #[test]
    fn a_fault_a_minute_after_the_reopening_reopens_again() {
        let mut faults = Faults::default();
        let start = Instant::now();
        faults.reopening("work", start);
        faults.record(
            "work",
            "later".to_string(),
            PanicNote::Nothing,
            false,
            start + REFAULT_WINDOW,
        );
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
        let ended = healthy.end(|inner| {
            inner.turns += 1;
            7
        });
        assert_eq!(ended.value, Some(7));
        assert!(ended.panic.is_none(), "a clean end reports nothing");
        let mut faults = Faults::default();
        let mut faulted = stand("home");
        faulted.turn(&mut faults, Instant::now(), |_| panic!("boom"));
        let ended = faulted.end(|_| 7);
        assert_eq!(ended.value, None, "its shutdown is not run");
        assert!(
            ended.panic.is_none(),
            "a faulted profile that is only dropped reports nothing"
        );
        // A shutdown that panics is finished by the teardown.
        let closing = stand("play");
        let ended = closing.end(|_| -> u32 { panic!("boom") });
        assert_eq!(ended.value, None);
        assert_eq!(
            ended.panic.map(|caught| caught.message),
            Some("boom".to_string())
        );
    }

    #[test]
    fn ending_a_profile_reports_a_panic_in_its_drop_and_keeps_the_value() {
        let dropping = Guarded::new(Stand {
            name: "work",
            drop_panics: true,
            ..Stand::default()
        });
        let ended = dropping.end(|inner| {
            inner.turns += 1;
            7
        });
        assert_eq!(ended.value, Some(7), "the shutdown ran and returned");
        assert_eq!(
            ended.panic.map(|caught| caught.message),
            Some("the drop failed".to_string())
        );
    }

    #[test]
    fn ending_a_profile_whose_shutdown_and_drop_both_panic_reports_the_shutdown() {
        let both = Guarded::new(Stand {
            name: "work",
            drop_panics: true,
            ..Stand::default()
        });
        let ended = both.end(|_| -> u32 { panic!("the shutdown failed") });
        assert_eq!(
            ended.panic.map(|caught| caught.message),
            Some("the shutdown failed".to_string())
        );
    }

    #[test]
    fn a_turn_that_sets_the_closing_flag_and_panics_is_a_closing_fault_before_the_profile_is_exiting()
     {
        let mut board = board_with(&["work"], &[]);
        let mut profile = stand("work");
        let result = profile.turn(&mut board.faults, Instant::now(), |inner| -> u32 {
            inner.closing = true;
            panic!("boom while closing")
        });
        assert_eq!(result, None);
        assert!(
            board.faults.pending[0].closing,
            "the flag counts although the profile is not exiting"
        );
        settle(&mut board, &(), false);
        assert_eq!(board.events, ["ended work", "closing work"]);
        assert!(board.open.is_empty(), "not reopened");
        assert!(board.waiting.is_empty());
    }

    #[test]
    fn a_turn_that_panics_without_the_closing_flag_is_reopened_as_before() {
        let mut board = board_with(&["work"], &[]);
        let mut profile = stand("work");
        assert_eq!(
            profile.turn(&mut board.faults, Instant::now(), |_| -> u32 {
                panic!("boom")
            }),
            None
        );
        assert!(!board.faults.pending[0].closing);
        settle(&mut board, &(), false);
        assert_eq!(board.events, ["ended work", "open work"]);
        assert_eq!(board.open, ["work"]);
    }

    #[test]
    fn a_closing_fault_of_a_profile_reopened_a_moment_ago_is_ended_not_stays_closed() {
        let mut board = board_with(&["work"], &[]);
        let start = Instant::now();
        board.faults.reopening("work", start);
        board.faults.record(
            "work",
            "boom while closing".to_string(),
            PanicNote::Nothing,
            true,
            start + Duration::from_secs(1),
        );
        assert_eq!(board.faults.pending[0].verdict, Verdict::StayClosed);
        settle(&mut board, &(), false);
        assert_eq!(board.events, ["ended work", "closing work"]);
        assert!(board.open.is_empty());
        assert!(board.waiting.is_empty());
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
