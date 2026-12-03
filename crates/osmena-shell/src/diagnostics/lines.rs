//! What the shell writes into the journal and the snapshot about its
//! own doings, decided apart from the windows so that it can be tested.
//! The rule (diagnostics.AC1.4): never typed text, never the name of a
//! key pressed with no command modifier, never a page address's query
//! or fragment.

use std::time::{Duration, Instant};

use keyboard_types::{Code, Modifiers};
use osmena_chrome::routing::PointerTarget;
use osmena_core::diagnostics::{EventCount, FOLDER_FACT, Fact, PointerSide};
use osmena_core::{EngineEvent, LoadState, Tab, TabId};

/// The journal's line for a key press, or `None` when the press may only
/// be counted. A press says its name only with Control or Command held
/// (a shortcut): with neither it is typing or moving in a text, and
/// Alt alone types characters on a Mac. Releases and repeats are never
/// named.
pub(crate) fn key_text(
    modifiers: Modifiers,
    code: Code,
    pressed: bool,
    repeat: bool,
) -> Option<String> {
    let shortcut = modifiers.intersects(Modifiers::CONTROL | Modifiers::META);
    if !pressed || repeat || !shortcut {
        return None;
    }
    let mut text = String::from("key ");
    for (flag, name) in [
        (Modifiers::CONTROL, "Ctrl+"),
        (Modifiers::META, "Cmd+"),
        (Modifiers::ALT, "Alt+"),
        (Modifiers::SHIFT, "Shift+"),
    ] {
        if modifiers.contains(flag) {
            text.push_str(name);
        }
    }
    text.push_str(&format!("{code:?}"));
    Some(text)
}

/// Where routing sent something, as a line's end says it: "chrome",
/// "page tab 7", "panel view 9", or the side alone when no view took it.
pub(crate) fn sent_to(target: PointerTarget, view: Option<TabId>) -> String {
    match (target, view) {
        (PointerTarget::Egui, _) => "chrome".to_string(),
        (PointerTarget::Page, Some(tab)) => format!("page tab {}", tab.0),
        (PointerTarget::Page, None) => "page (no view)".to_string(),
        (PointerTarget::Panel, Some(view)) => format!("panel view {}", view.0),
        (PointerTarget::Panel, None) => "panel (no view)".to_string(),
    }
}

pub(crate) fn side_of(target: PointerTarget) -> PointerSide {
    match target {
        PointerTarget::Egui => PointerSide::Chrome,
        PointerTarget::Page => PointerSide::Page,
        PointerTarget::Panel => PointerSide::Panel,
    }
}

/// Whether an engine event is only counted: the ones that come many a
/// second and say nothing each (a frame, the cursor's shape, the status
/// line under the pointer, a download's progress, a key a page ignored).
pub(crate) fn only_counted(event: &EngineEvent) -> bool {
    matches!(
        event,
        EngineEvent::FrameReady(_)
            | EngineEvent::CursorChanged { .. }
            | EngineEvent::StatusChanged { .. }
            | EngineEvent::DownloadUpdated { .. }
            | EngineEvent::KeyUnhandled { .. }
    )
}

/// How many events of a kind a window got, and when the last came.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Tally {
    count: u64,
    last: Option<Instant>,
}

impl Tally {
    /// Count one event that came at `now`.
    pub(crate) fn note(&mut self, now: Instant) {
        self.count += 1;
        self.last = Some(now);
    }
    /// How many events were counted.
    pub(crate) fn count(&self) -> u64 {
        self.count
    }
    /// The count and the time since the last event, as of `now`.
    pub(crate) fn facts(&self, now: Instant) -> EventCount {
        EventCount {
            count: self.count,
            since_last: self.last.map(|last| now.saturating_duration_since(last)),
        }
    }
}

/// Which buttons a window's pointer capture holds, and since when. The
/// capture itself (`routing::PointerCapture`) does not say.
#[derive(Clone, Debug, Default)]
pub(crate) struct CaptureWatch {
    since: Option<Instant>,
    buttons: Vec<String>,
}

impl CaptureWatch {
    /// `button` went down. `capture_was_empty`: the capture held nothing
    /// before this press, so whatever the watch still lists is stale (a
    /// capture cleared without a release).
    pub(crate) fn pressed(&mut self, button: &str, capture_was_empty: bool, now: Instant) {
        if capture_was_empty {
            self.buttons.clear();
            self.since = None;
        }
        if !self.buttons.iter().any(|b| b == button) {
            self.buttons.push(button.to_string());
        }
        self.since.get_or_insert(now);
    }
    /// `button` went up.
    pub(crate) fn released(&mut self, button: &str) {
        self.buttons.retain(|b| b != button);
        if self.buttons.is_empty() {
            self.since = None;
        }
    }
    /// The buttons and the age, while the capture holds anything
    /// (`captured`); nothing otherwise, whatever the watch remembers.
    pub(crate) fn held(&self, captured: bool, now: Instant) -> Option<(Vec<String>, Duration)> {
        let since = self.since.filter(|_| captured)?;
        Some((self.buttons.clone(), now.saturating_duration_since(since)))
    }
}

/// What the model says of a tab, for the snapshot. Nothing of its
/// address beyond what `TabFacts::address` already gives.
pub(crate) fn tab_state(tab: &Tab) -> Vec<Fact> {
    let mut facts = vec![fact(
        "load",
        match tab.load {
            LoadState::Idle => "idle",
            LoadState::Loading => "loading",
            LoadState::Complete => "complete",
        },
    )];
    if let Some(reason) = &tab.crashed {
        facts.push(Fact {
            label: "crashed".to_string(),
            value: super::logger::scrub(reason),
            concern: Some("the tab's page crashed and shows the crash panel".to_string()),
        });
    }
    if let Some(blocked) = &tab.blocked {
        facts.push(fact("blocked", blocked.site.clone()));
    }
    if tab.deferred {
        facts.push(fact(
            "deferred",
            if tab.warming {
                "warming"
            } else {
                "no engine tab yet"
            },
        ));
    }
    if tab.panel.is_some() {
        facts.push(fact("side panel", "open"));
    }
    // The finding about a folder list whose folder left the window reads
    // this: every tab in a folder says which, by the id's number.
    if let Some(folder) = tab.folder {
        facts.push(fact(FOLDER_FACT, folder.0.to_string()));
    }
    facts.push(fact("zoom", format!("{}%", tab.zoom)));
    facts
}

fn fact(label: &str, value: impl Into<String>) -> Fact {
    Fact {
        label: label.to_string(),
        value: value.into(),
        concern: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use osmena_core::FolderId;
    use url::Url;

    fn at(ms: u64) -> Duration {
        Duration::from_millis(ms)
    }

    #[test]
    fn a_plain_key_is_never_named() {
        let unmodified = [
            Modifiers::empty(),
            Modifiers::SHIFT,
            Modifiers::ALT,
            Modifiers::ALT | Modifiers::SHIFT,
        ];
        for modifiers in unmodified {
            assert_eq!(key_text(modifiers, Code::KeyA, true, false), None);
        }
        for code in [Code::Escape, Code::Enter, Code::ArrowDown, Code::F5] {
            assert_eq!(key_text(Modifiers::empty(), code, true, false), None);
        }
    }

    #[test]
    fn a_shortcut_is_named_on_its_press_only() {
        assert_eq!(
            key_text(Modifiers::META, Code::KeyF, true, false).as_deref(),
            Some("key Cmd+KeyF")
        );
        assert_eq!(
            key_text(
                Modifiers::CONTROL | Modifiers::SHIFT,
                Code::KeyT,
                true,
                false
            )
            .as_deref(),
            Some("key Ctrl+Shift+KeyT")
        );
        assert_eq!(key_text(Modifiers::META, Code::KeyF, false, false), None);
        assert_eq!(key_text(Modifiers::META, Code::KeyF, true, true), None);
    }

    #[test]
    fn a_line_ends_with_where_routing_sent_it() {
        assert_eq!(sent_to(PointerTarget::Egui, None), "chrome");
        assert_eq!(sent_to(PointerTarget::Egui, Some(TabId(3))), "chrome");
        assert_eq!(sent_to(PointerTarget::Page, Some(TabId(7))), "page tab 7");
        assert_eq!(sent_to(PointerTarget::Page, None), "page (no view)");
        assert_eq!(
            sent_to(PointerTarget::Panel, Some(TabId(9))),
            "panel view 9"
        );
        assert_eq!(sent_to(PointerTarget::Panel, None), "panel (no view)");
    }

    #[test]
    fn frames_cursors_and_progress_are_only_counted() {
        assert!(only_counted(&EngineEvent::FrameReady(TabId(1))));
        assert!(!only_counted(&EngineEvent::TabClosed(TabId(1))));
        assert!(!only_counted(&EngineEvent::TabCrashed {
            tab: TabId(1),
            reason: "gone".into(),
        }));
    }

    #[test]
    fn a_tally_counts_and_knows_how_long_ago() {
        let t0 = Instant::now();
        let t1 = t0 + at(30);
        let t2 = t1 + at(100);
        let mut tally = Tally::default();
        tally.note(t0);
        tally.note(t1);
        assert_eq!(tally.count(), 2);
        assert_eq!(
            tally.facts(t2),
            EventCount {
                count: 2,
                since_last: Some(at(100)),
            }
        );
        assert_eq!(
            Tally::default().facts(t2),
            EventCount {
                count: 0,
                since_last: None,
            }
        );
    }

    #[test]
    fn the_watch_lists_what_is_held_and_since_when() {
        let t0 = Instant::now();
        let t1 = t0 + at(10);
        let t2 = t0 + at(50);
        let mut watch = CaptureWatch::default();
        watch.pressed("Left", true, t0);
        watch.pressed("Right", false, t1);
        assert_eq!(
            watch.held(true, t2),
            Some((vec!["Left".to_string(), "Right".to_string()], at(50)))
        );
        watch.released("Left");
        assert_eq!(
            watch.held(true, t2),
            Some((vec!["Right".to_string()], at(50)))
        );
        watch.released("Right");
        assert_eq!(watch.held(true, t2), None);
    }

    #[test]
    fn a_capture_cleared_without_a_release_leaves_nothing_in_the_watch() {
        let t0 = Instant::now();
        let t1 = t0 + at(20);
        let t2 = t0 + at(40);
        let t3 = t0 + at(70);
        let mut watch = CaptureWatch::default();
        watch.pressed("Left", true, t0);
        assert_eq!(watch.held(false, t1), None);
        watch.pressed("Right", true, t2);
        assert_eq!(
            watch.held(true, t3),
            Some((vec!["Right".to_string()], at(30)))
        );
    }

    #[test]
    fn a_tab_in_a_folder_names_it_under_the_label_the_findings_read() {
        let url = Url::parse("https://a.example/").unwrap();
        let mut tab = Tab::new(TabId(1), url.clone());
        tab.folder = Some(FolderId(3));
        let folder: Vec<Fact> = tab_state(&tab)
            .into_iter()
            .filter(|fact| fact.label == FOLDER_FACT)
            .collect();
        assert_eq!(folder.len(), 1);
        assert_eq!(folder[0].value, "3");

        let loose = Tab::new(TabId(2), url);
        assert!(
            tab_state(&loose)
                .iter()
                .all(|fact| fact.label != FOLDER_FACT)
        );
    }

    #[test]
    fn a_crashed_tab_says_so_with_a_concern_and_no_query() {
        let url = Url::parse("https://a.example/").unwrap();
        let mut tab = Tab::new(TabId(1), url.clone());
        tab.crashed = Some("renderer died loading https://a.example/?q=1".into());
        let facts = tab_state(&tab);
        let crashed = facts
            .iter()
            .find(|fact| fact.label == "crashed")
            .expect("a crashed fact");
        assert!(crashed.concern.is_some());
        assert!(!crashed.value.contains("q=1"));

        let plain = tab_state(&Tab::new(TabId(2), url));
        assert!(plain.iter().all(|fact| fact.concern.is_none()));
    }
}
