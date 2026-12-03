//! What the shell hands the Diagnostics panel, and what the panel's
//! actions write: pure, so tested here. The window and the profile call
//! these with what they hold.

use std::path::PathBuf;
use std::time::Duration;

use osmena_core::diagnostics::{
    DiagnosticsView, Fact, Incident, IncidentKind, PointerTest, ProfileFacts, Report, Snapshot,
    WindowFacts, findings, render,
};

/// The summary of a report the user asked for.
pub(crate) const REQUESTED: &str = "requested from the Diagnostics panel";

/// What the window received of the pointer since its panel opened.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct PointerTestCounts {
    moves: u64,
    presses: u64,
    wheel: u64,
}

impl PointerTestCounts {
    /// Starts every count again at zero.
    pub(crate) fn reset(&mut self) {
        *self = PointerTestCounts::default();
    }

    /// Counts a pointer move.
    pub(crate) fn note_move(&mut self) {
        self.moves += 1;
    }

    /// Counts a press of a pointer button.
    pub(crate) fn note_press(&mut self) {
        self.presses += 1;
    }

    /// Counts a wheel step.
    pub(crate) fn note_wheel(&mut self) {
        self.wheel += 1;
    }

    /// The test as a report and the panel show it, with what the system
    /// says of the pointer beside what arrived.
    pub(crate) fn test(&self, system: Vec<Fact>) -> PointerTest {
        PointerTest {
            moves: self.moves,
            presses: self.presses,
            wheel: self.wheel,
            system,
        }
    }
}

/// The last published snapshot with `window`'s facts as they are now,
/// in the profile named `profile`: the panel's window is always fresh,
/// the rest as old as the last publication (a second at most).
pub(crate) fn with_window(
    last: Option<Snapshot>,
    uptime: Duration,
    profile: &str,
    window: WindowFacts,
) -> Snapshot {
    let mut snapshot = last.unwrap_or_else(|| empty(uptime));
    snapshot.uptime = uptime;
    let index = profile_index(&mut snapshot, profile);
    let windows = &mut snapshot.profiles[index].windows;
    match windows.iter().position(|w| w.id == window.id) {
        Some(at) => windows[at] = window,
        None => windows.push(window),
    }
    snapshot
}

/// The same for a whole profile, for a report the user asks for.
pub(crate) fn with_profile(
    last: Option<Snapshot>,
    uptime: Duration,
    profile: ProfileFacts,
) -> Snapshot {
    let mut snapshot = last.unwrap_or_else(|| empty(uptime));
    snapshot.uptime = uptime;
    match snapshot
        .profiles
        .iter()
        .position(|p| p.name == profile.name)
    {
        Some(at) => snapshot.profiles[at] = profile,
        None => snapshot.profiles.push(profile),
    }
    snapshot
}

/// What the panel draws.
pub(crate) fn view(
    snapshot: Snapshot,
    incidents: Vec<Incident>,
    pointer_test: PointerTest,
    last_saved: Option<PathBuf>,
    can_save: bool,
) -> DiagnosticsView {
    DiagnosticsView {
        findings: findings(&snapshot),
        snapshot: Some(snapshot),
        incidents,
        pointer_test,
        last_saved,
        cannot_save: (!can_save)
            .then(|| "the diagnostics folder could not be made or written".to_string()),
    }
}

/// The text of a `requested` report with no journal and no log: what
/// "Copy report" gives when the recorder is not running.
pub(crate) fn bare_report(snapshot: &Snapshot, pointer_test: &PointerTest, at_unix: u64) -> String {
    let incident = Incident {
        kind: IncidentKind::Requested,
        at_unix,
        uptime: snapshot.uptime,
        summary: REQUESTED.to_string(),
        healed: false,
        report: None,
    };
    render(&Report {
        incident: &incident,
        detail: "",
        earlier: &[],
        snapshot: Some(snapshot),
        pointer_test: Some(pointer_test),
        journal: &[],
        log: &[],
        stacks: &[],
        system_reports: &[],
    })
}

/// A snapshot with no facts yet, at `uptime`.
fn empty(uptime: Duration) -> Snapshot {
    Snapshot {
        uptime,
        process: Vec::new(),
        system: Vec::new(),
        system_windows: Vec::new(),
        profiles: Vec::new(),
    }
}

/// The index of the profile named `name` in `snapshot`, added with no
/// windows when it is not there.
fn profile_index(snapshot: &mut Snapshot, name: &str) -> usize {
    match snapshot.profiles.iter().position(|p| p.name == name) {
        Some(at) => at,
        None => {
            snapshot.profiles.push(ProfileFacts {
                name: name.to_string(),
                engine: Vec::new(),
                windows: Vec::new(),
            });
            snapshot.profiles.len() - 1
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use osmena_core::diagnostics::{EventCount, InputFacts, PointerSide};
    use osmena_core::model::{TabId, WindowId};

    /// A window of the profile with the pointer on `side`, and nothing else.
    fn window(id: u64, side: PointerSide) -> WindowFacts {
        WindowFacts {
            id: WindowId(id),
            focused: false,
            fullscreen: false,
            active: TabId(1),
            input: InputFacts {
                cursor: None,
                side,
                capture: None,
                holds: Vec::new(),
                system_buttons: None,
                pointer_events: EventCount {
                    count: 0,
                    since_last: None,
                },
                key_events: EventCount {
                    count: 0,
                    since_last: None,
                },
                chrome_draws_page: false,
                keyboard_view: None,
                chrome: Vec::new(),
            },
            tabs: Vec::new(),
            views: Vec::new(),
        }
    }

    /// A profile named `name` with `windows` and no engine facts.
    fn profile(name: &str, windows: Vec<WindowFacts>) -> ProfileFacts {
        ProfileFacts {
            name: name.into(),
            engine: Vec::new(),
            windows,
        }
    }

    /// Two profiles: "default" with windows 1 and 2, "work" with window 1,
    /// all with the pointer in the chrome.
    fn last() -> Snapshot {
        Snapshot {
            uptime: Duration::from_secs(4),
            process: Vec::new(),
            system: Vec::new(),
            system_windows: Vec::new(),
            profiles: vec![
                profile(
                    "default",
                    vec![
                        window(1, PointerSide::Chrome),
                        window(2, PointerSide::Chrome),
                    ],
                ),
                profile("work", vec![window(1, PointerSide::Chrome)]),
            ],
        }
    }

    /// The side the pointer was on for window `id` of `name` in `snapshot`.
    fn side_of(snapshot: &Snapshot, name: &str, id: u64) -> PointerSide {
        snapshot
            .profiles
            .iter()
            .find(|p| p.name == name)
            .unwrap()
            .windows
            .iter()
            .find(|w| w.id == WindowId(id))
            .unwrap()
            .input
            .side
    }

    #[test]
    fn the_counts_start_at_nothing_count_each_kind_and_reset() {
        let mut counts = PointerTestCounts::default();
        assert_eq!(
            counts.test(Vec::new()),
            PointerTest {
                moves: 0,
                presses: 0,
                wheel: 0,
                system: Vec::new(),
            }
        );
        counts.note_move();
        counts.note_move();
        counts.note_move();
        counts.note_press();
        counts.note_wheel();
        counts.note_wheel();
        assert_eq!(
            counts.test(Vec::new()),
            PointerTest {
                moves: 3,
                presses: 1,
                wheel: 2,
                system: Vec::new(),
            }
        );
        let fact = Fact {
            label: "pointer in window (system)".into(),
            value: "(10, 20)".into(),
            concern: None,
        };
        assert_eq!(counts.test(vec![fact.clone()]).system, vec![fact]);
        counts.reset();
        assert_eq!(counts, PointerTestCounts::default());
        assert_eq!(counts.test(Vec::new()).moves, 0);
    }

    #[test]
    fn a_windows_fresh_facts_replace_its_old_ones_and_no_one_elses() {
        let snapshot = with_window(
            Some(last()),
            Duration::from_secs(9),
            "default",
            window(1, PointerSide::Page),
        );
        assert_eq!(snapshot.uptime, Duration::from_secs(9));
        assert_eq!(side_of(&snapshot, "default", 1), PointerSide::Page);
        assert_eq!(side_of(&snapshot, "default", 2), PointerSide::Chrome);
        assert_eq!(side_of(&snapshot, "work", 1), PointerSide::Chrome);
    }

    #[test]
    fn a_window_with_no_snapshot_yet_makes_one_of_its_own() {
        let snapshot = with_window(
            None,
            Duration::from_secs(2),
            "default",
            window(1, PointerSide::Page),
        );
        assert_eq!(snapshot.profiles.len(), 1);
        assert_eq!(snapshot.profiles[0].name, "default");
        assert_eq!(snapshot.profiles[0].windows.len(), 1);
        assert_eq!(side_of(&snapshot, "default", 1), PointerSide::Page);
    }

    #[test]
    fn a_profiles_fresh_facts_replace_its_old_ones() {
        let snapshot = with_profile(
            Some(last()),
            Duration::from_secs(9),
            profile(
                "work",
                vec![window(1, PointerSide::Page), window(2, PointerSide::Page)],
            ),
        );
        let work = snapshot.profiles.iter().find(|p| p.name == "work").unwrap();
        assert_eq!(work.windows.len(), 2);
        assert_eq!(side_of(&snapshot, "work", 1), PointerSide::Page);
        assert_eq!(side_of(&snapshot, "work", 2), PointerSide::Page);
        let default = snapshot
            .profiles
            .iter()
            .find(|p| p.name == "default")
            .unwrap();
        assert_eq!(default.windows.len(), 2);
        assert_eq!(side_of(&snapshot, "default", 1), PointerSide::Chrome);

        let appended = with_profile(
            Some(last()),
            Duration::from_secs(9),
            profile("guest", vec![window(7, PointerSide::Page)]),
        );
        assert_eq!(appended.profiles.len(), 3);
        assert_eq!(appended.profiles[2].name, "guest");
        assert_eq!(side_of(&appended, "guest", 7), PointerSide::Page);
    }

    #[test]
    fn the_view_has_the_findings_of_its_snapshot_and_says_when_nothing_can_be_saved() {
        let mut snapshot = last();
        snapshot.profiles[0].windows[0].input.chrome.push(Fact {
            label: "toolbar".into(),
            value: "holds the pointer".into(),
            concern: Some("the toolbar holds the pointer".into()),
        });
        let test = PointerTest {
            moves: 1,
            presses: 0,
            wheel: 0,
            system: Vec::new(),
        };

        let saved = view(snapshot.clone(), Vec::new(), test.clone(), None, true);
        assert_eq!(saved.findings, findings(&snapshot));
        assert!(!saved.findings.is_empty());
        assert_eq!(saved.cannot_save, None);

        let unsaved = view(snapshot, Vec::new(), test, None, false);
        assert!(unsaved.cannot_save.as_deref().unwrap().contains("folder"));
    }

    #[test]
    fn a_bare_report_is_a_requested_report_with_the_pointer_test() {
        let snapshot = last();
        let test = PointerTest {
            moves: 37,
            presses: 2,
            wheel: 0,
            system: Vec::new(),
        };
        let text = bare_report(&snapshot, &test, 1_796_225_500);
        assert!(text.contains("requested"));
        assert!(text.contains(REQUESTED));
        assert!(text.contains("37"));

        let incident = Incident {
            kind: IncidentKind::Requested,
            at_unix: 1_796_225_500,
            uptime: snapshot.uptime,
            summary: REQUESTED.to_string(),
            healed: false,
            report: None,
        };
        let by_hand = render(&Report {
            incident: &incident,
            detail: "",
            earlier: &[],
            snapshot: Some(&snapshot),
            pointer_test: Some(&test),
            journal: &[],
            log: &[],
            stacks: &[],
            system_reports: &[],
        });
        assert_eq!(text, by_hand);
    }
}
