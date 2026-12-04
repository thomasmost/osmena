//! Faults a scripted run induces, to see that they are recorded. Only
//! with the `test-hooks` feature, which no packaged build has.
//!
//! `OSMENA_TEST_FAULT` is a comma list of
//! `<name>[:<argument>]@<seconds after start>`:
//! `panic@4` panics in the front profile's turn four seconds in;
//! `block:20@4` blocks the main thread for twenty seconds;
//! `minimise@15` minimises the first window fifteen seconds in and
//! `restore@80` brings it back; `next@4,next@6,next@8` switches the first
//! window to its next tab three times, at those seconds.

use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use osmena_core::{Command, WindowId};

/// The variable a scripted run sets.
pub(crate) const VARIABLE: &str = "OSMENA_TEST_FAULT";

/// A fault a scripted run asked for in `OSMENA_TEST_FAULT`, due at its time.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Fault {
    /// A panic in the front profile's turn.
    Panic,
    /// The main thread asleep for this long.
    Block(Duration),
    /// A press recorded in the pointer capture of the profile's first
    /// window with no release to follow: the wedge a native menu leaves
    /// behind. The first window is the model's, not the focused one; a
    /// scripted run has one window.
    Wedge,
    /// Run `Command::ShowDiagnostics` for the profile's first window (the
    /// model's, not the focused one; a scripted run has one window).
    Show,
    /// Run `Command::SaveDiagnosticReport` for the profile's first window
    /// (the model's, not the focused one; a scripted run has one window).
    Save,
    /// Minimise the profile's first window (the model's, not the focused
    /// one; a scripted run has one window), as the user's click would.
    Minimise,
    /// Bring that window back from minimised.
    Restore,
    /// Switch the profile's first window to its next tab (the model's, not
    /// the focused one; a scripted run has one window), as the next-tab
    /// key would. Given several times, it switches several times.
    NextTab,
}

/// The command a fault that switches tabs runs for `window`; `None` for a
/// fault that is not one.
pub(crate) fn tab_command(fault: Fault, window: WindowId) -> Option<Command> {
    match fault {
        Fault::NextTab => Some(Command::NextTab(window)),
        _ => None,
    }
}

/// The faults in `spec` with when each is due, and what could not be read.
fn parse(spec: &str) -> (Vec<(Duration, Fault)>, Vec<String>) {
    let mut faults = Vec::new();
    let mut complaints = Vec::new();
    for item in spec
        .split(',')
        .map(str::trim)
        .filter(|item| !item.is_empty())
    {
        let read = item.split_once('@').and_then(|(what, at)| {
            let at = Duration::try_from_secs_f64(at.trim().parse().ok()?).ok()?;
            let (name, argument) = match what.split_once(':') {
                Some((name, argument)) => (name.trim(), Some(argument.trim())),
                None => (what.trim(), None),
            };
            let fault = match (name, argument) {
                ("panic", None) => Fault::Panic,
                ("block", Some(seconds)) => {
                    Fault::Block(Duration::try_from_secs_f64(seconds.parse().ok()?).ok()?)
                }
                ("wedge", None) => Fault::Wedge,
                ("show", None) => Fault::Show,
                ("save", None) => Fault::Save,
                ("minimise", None) => Fault::Minimise,
                ("restore", None) => Fault::Restore,
                ("next", None) => Fault::NextTab,
                _ => return None,
            };
            Some((at, fault))
        });
        match read {
            Some(fault) => faults.push(fault),
            None => complaints.push(format!("{VARIABLE}: cannot read {item:?}")),
        }
    }
    (faults, complaints)
}

/// Take out of `pending` the faults due by `uptime`.
fn take_due(pending: &mut Vec<(Duration, Fault)>, uptime: Duration) -> Vec<Fault> {
    let mut due = Vec::new();
    pending.retain(|(at, fault)| {
        let now = *at <= uptime;
        if now {
            due.push(*fault);
        }
        !now
    });
    due
}

/// The faults still to come; `None` until the variable has been read.
static PENDING: Mutex<Option<Vec<(Duration, Fault)>>> = Mutex::new(None);

fn pending() -> std::sync::MutexGuard<'static, Option<Vec<(Duration, Fault)>>> {
    PENDING.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Read the variable and say what will happen. Once, at start.
pub(crate) fn announce() {
    let spec = std::env::var(VARIABLE).unwrap_or_default();
    let (faults, complaints) = parse(&spec);
    for complaint in complaints {
        log::warn!("TEST HOOK: {complaint}");
    }
    for (at, fault) in &faults {
        log::warn!(
            "TEST HOOK: {fault:?} will be induced {:.1} s after start",
            at.as_secs_f64()
        );
    }
    *pending() = Some(faults);
}

/// The faults whose time has come, each handed out once.
pub(crate) fn due(uptime: Duration) -> Vec<Fault> {
    match pending().as_mut() {
        Some(pending) => take_due(pending, uptime),
        None => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_list_of_faults_is_read_with_their_times() {
        assert_eq!(
            parse("panic@4,block:20@6.5"),
            (
                vec![
                    (Duration::from_secs(4), Fault::Panic),
                    (
                        Duration::from_millis(6500),
                        Fault::Block(Duration::from_secs(20))
                    ),
                ],
                vec![]
            )
        );
    }

    #[test]
    fn the_input_faults_are_read_with_their_times() {
        assert_eq!(
            parse("wedge@3,show@5,save@6"),
            (
                vec![
                    (Duration::from_secs(3), Fault::Wedge),
                    (Duration::from_secs(5), Fault::Show),
                    (Duration::from_secs(6), Fault::Save),
                ],
                vec![]
            )
        );
        // None of the three takes an argument: one given is a complaint.
        let (faults, complaints) = parse("wedge:2@3");
        assert!(faults.is_empty());
        assert_eq!(complaints.len(), 1);
    }

    #[test]
    fn the_window_faults_are_read_with_their_times() {
        assert_eq!(
            parse("minimise@15,restore@80"),
            (
                vec![
                    (Duration::from_secs(15), Fault::Minimise),
                    (Duration::from_secs(80), Fault::Restore),
                ],
                vec![]
            )
        );
    }

    #[test]
    fn the_next_tab_fault_is_read_with_its_time() {
        assert_eq!(
            parse("next@4"),
            (vec![(Duration::from_secs(4), Fault::NextTab)], vec![])
        );
        // It takes no argument: one given is a complaint.
        let (faults, complaints) = parse("next:2@4");
        assert!(faults.is_empty());
        assert_eq!(complaints.len(), 1);
    }

    #[test]
    fn several_next_tab_faults_are_read_in_order() {
        assert_eq!(
            parse("next@4,next@6,next@8"),
            (
                vec![
                    (Duration::from_secs(4), Fault::NextTab),
                    (Duration::from_secs(6), Fault::NextTab),
                    (Duration::from_secs(8), Fault::NextTab),
                ],
                vec![]
            )
        );
    }

    #[test]
    fn each_next_tab_fault_is_due_once_at_its_own_time() {
        let mut pending = parse("next@4,next@6,next@8").0;
        assert!(take_due(&mut pending, Duration::from_secs(3)).is_empty());
        assert_eq!(
            take_due(&mut pending, Duration::from_secs(5)),
            vec![Fault::NextTab]
        );
        assert_eq!(
            take_due(&mut pending, Duration::from_secs(9)),
            vec![Fault::NextTab, Fault::NextTab]
        );
        assert!(pending.is_empty());
    }

    #[test]
    fn the_next_tab_fault_runs_the_models_next_tab_command() {
        assert_eq!(
            tab_command(Fault::NextTab, WindowId(3)),
            Some(Command::NextTab(WindowId(3)))
        );
        assert_eq!(tab_command(Fault::Show, WindowId(3)), None);
    }

    #[test]
    fn what_cannot_be_read_is_said_and_the_rest_kept() {
        let (faults, complaints) = parse("panic, block@3, block:x@3, nap@2, panic@1");
        assert_eq!(faults, vec![(Duration::from_secs(1), Fault::Panic)]);
        assert_eq!(complaints.len(), 4);
        for (complaint, named) in complaints
            .iter()
            .zip(["panic", "block@3", "block:x@3", "nap@2"])
        {
            assert!(complaint.contains(named), "{complaint} names {named}");
        }
    }

    #[test]
    fn spaces_and_an_empty_list_are_nothing() {
        assert_eq!(parse(""), (vec![], vec![]));
        assert_eq!(parse(" , "), (vec![], vec![]));
    }

    #[test]
    fn a_fault_is_due_once_when_its_time_has_come() {
        let mut pending = parse("panic@4,block:1@2").0;
        assert!(take_due(&mut pending, Duration::from_secs(1)).is_empty());
        assert_eq!(
            take_due(&mut pending, Duration::from_secs(3)),
            vec![Fault::Block(Duration::from_secs(1))]
        );
        assert!(take_due(&mut pending, Duration::from_secs(3)).is_empty());
        assert_eq!(
            take_due(&mut pending, Duration::from_secs(10)),
            vec![Fault::Panic]
        );
        assert!(pending.is_empty());
    }
}
