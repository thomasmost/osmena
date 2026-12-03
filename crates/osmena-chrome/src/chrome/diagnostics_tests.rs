//! The Diagnostics panel, driven by keys alone with the rig of `drag_tests`:
//! no test here sends a pointer event unless its name says so. Every scene
//! runs under `within_limit`, since the panel reads and rewrites the frame's
//! input.

use std::path::PathBuf;

use egui::{Event, Key};

use super::drag_tests::{Rig, within_limit};
use super::*;
use crate::diagnostics::{PAGE, Row, Section, longest_finding, rows, sample_view};

const WINDOW: WindowId = WindowId(1);

/// Every text the last frame painted: its bounding box, the text its rows
/// show with the white space taken out, and whether egui cut it short.
fn painted(rig: &Rig) -> Vec<(Rect, String, bool)> {
    rig.shapes
        .iter()
        .filter_map(|clipped| match &clipped.shape {
            egui::Shape::Text(text) => {
                let shown: String = text
                    .galley
                    .rows
                    .iter()
                    .map(|placed| placed.row.text())
                    .collect();
                Some((
                    clipped.shape.visual_bounding_rect(),
                    shown.split_whitespace().collect(),
                    text.galley.elided,
                ))
            }
            _ => None,
        })
        .collect()
}

/// `text` with its white space taken out, as [`painted`] shows it.
fn squeezed(text: &str) -> String {
    text.split_whitespace().collect()
}

/// Frames until the panel's entrance is over: a fresh panel's first frames
/// are faded to nothing, and egui paints nothing that is not visible.
fn settled(rig: &mut Rig) {
    for _ in 0..30 {
        rig.frame(Vec::new());
    }
}

/// A rig of two tabs with the panel open on the sample view.
fn open() -> Rig {
    let mut rig = Rig::new(2);
    rig.diagnostics = Some(sample_view());
    rig.run(Command::ShowDiagnostics(WINDOW));
    assert!(rig.state.diagnostics_open(), "the command opens the panel");
    rig
}

/// Where the panel was drawn in the last frame, if it was.
fn drawn(rig: &Rig) -> Option<Rect> {
    rig.ctx
        .memory(|m| m.area_rect(Id::new(("diagnostics", WINDOW))))
}

/// The row the panel's focus is on.
fn focus(rig: &Rig) -> usize {
    rig.state
        .diagnostics
        .as_ref()
        .expect("the panel is open")
        .focus
}

/// The rows the panel shows now.
fn shown(rig: &Rig) -> Vec<Row> {
    let panel = rig.state.diagnostics.as_ref().expect("the panel is open");
    rows(rig.diagnostics.as_ref(), "default", WINDOW, &panel.open)
}

/// The commands answered since the panel's own.
fn answers(rig: &Rig) -> Vec<Command> {
    rig.answered
        .iter()
        .filter(|c| !matches!(c, Command::ShowDiagnostics(_)))
        .cloned()
        .collect()
}

/// The index of the first row that `matches` names.
fn position(rig: &Rig, matches: impl Fn(&Row) -> bool) -> usize {
    shown(rig)
        .iter()
        .position(matches)
        .expect("a row of that kind")
}

/// Moves the focus to row `index` with the arrow keys from the top.
fn move_to(rig: &mut Rig, index: usize) {
    rig.key(Key::Home);
    for _ in 0..index {
        rig.key(Key::ArrowDown);
    }
}

#[test]
fn the_command_opens_the_panel_and_the_command_closes_it() {
    within_limit(|| {
        let mut rig = open();
        let width = drawn(&rig).expect("the panel is drawn").width();
        assert!(
            width >= 280.0,
            "the panel is at least 280 points wide: {width}"
        );
        rig.run(Command::ShowDiagnostics(WINDOW));
        assert!(!rig.state.diagnostics_open());
        rig.frame(Vec::new());
        assert!(answers(&rig).is_empty());
    });
}

#[test]
fn escape_closes_the_panel_and_runs_nothing() {
    within_limit(|| {
        let mut rig = open();
        assert!(rig.key(Key::Escape).is_empty());
        assert!(!rig.state.diagnostics_open());
    });
}

#[test]
fn every_row_is_reached_with_the_arrow_keys() {
    within_limit(|| {
        let mut rig = open();
        let count = shown(&rig).len();
        for step in 1..count {
            rig.key(Key::ArrowDown);
            assert_eq!(focus(&rig), step);
        }
        rig.key(Key::ArrowDown);
        assert_eq!(focus(&rig), count - 1);
        rig.key(Key::Home);
        assert_eq!(focus(&rig), 0);
        rig.key(Key::End);
        assert_eq!(focus(&rig), count - 1);
        rig.key(Key::PageUp);
        assert_eq!(focus(&rig), count - 1 - PAGE);
        rig.key(Key::PageDown);
        assert_eq!(focus(&rig), count - 1);
        assert!(answers(&rig).is_empty());
    });
}

#[test]
fn enter_runs_each_action_in_turn() {
    within_limit(|| {
        let mut rig = open();
        for index in 0..4 {
            move_to(&mut rig, index);
            rig.key(Key::Enter);
        }
        assert_eq!(
            answers(&rig),
            vec![
                Command::SaveDiagnosticReport(WINDOW),
                Command::CopyDiagnosticReport(WINDOW),
                Command::RevealDiagnostics(None),
                Command::ResetInput(WINDOW),
            ]
        );
        assert!(rig.state.diagnostics_open());
    });
}

#[test]
fn the_letters_run_the_actions() {
    within_limit(|| {
        let mut rig = open();
        rig.key(Key::End);
        let mut answered = Vec::new();
        for letter in [Key::S, Key::C, Key::O, Key::R] {
            answered.extend(rig.key(letter));
        }
        assert_eq!(
            answered,
            vec![
                Command::SaveDiagnosticReport(WINDOW),
                Command::CopyDiagnosticReport(WINDOW),
                Command::RevealDiagnostics(None),
                Command::ResetInput(WINDOW),
            ]
        );
    });
}

#[test]
fn enter_folds_a_section_and_unfolds_it() {
    within_limit(|| {
        let mut rig = open();
        let before = shown(&rig).len();
        let findings = position(&rig, |row| {
            matches!(
                row,
                Row::Heading {
                    section: Section::Findings,
                    ..
                }
            )
        });
        move_to(&mut rig, findings);
        rig.key(Key::Enter);
        assert_eq!(
            shown(&rig).len(),
            before - 3,
            "the sample's three findings fold away"
        );
        assert!(matches!(
            shown(&rig)[findings],
            Row::Heading {
                section: Section::Findings,
                open: false,
                ..
            }
        ));
        rig.key(Key::Enter);
        assert_eq!(shown(&rig).len(), before);
    });
}

#[test]
fn enter_on_an_incident_shows_its_report() {
    within_limit(|| {
        let mut rig = open();
        let incident = position(&rig, |row| matches!(row, Row::Incident { .. }));
        move_to(&mut rig, incident);
        rig.key(Key::Enter);
        assert_eq!(
            answers(&rig),
            vec![Command::RevealDiagnostics(Some(PathBuf::from(
                "/d/20261202-153207-input-wedge.md"
            )))]
        );
    });
}

#[test]
fn the_open_panel_takes_every_key_and_the_pointer_from_the_page() {
    within_limit(|| {
        let mut rig = Rig::new(2);
        assert!(!rig.state.takes_every_key());
        assert!(!rig.state.popup_open());
        rig.diagnostics = Some(sample_view());
        rig.run(Command::ShowDiagnostics(WINDOW));
        assert!(rig.state.takes_every_key());
        assert!(rig.state.popup_open());
        rig.key(Key::Escape);
        assert!(!rig.state.takes_every_key());
        assert!(!rig.state.popup_open());
    });
}

#[test]
fn a_field_under_the_panel_gets_none_of_its_keys() {
    within_limit(|| {
        let mut rig = Rig::new(2);
        rig.state.focus_address = true;
        rig.frame(Vec::new());
        rig.frame(Vec::new());
        rig.frame(vec![Event::Text("abc".into())]);
        let typed = rig.state.address_text.clone();
        rig.diagnostics = Some(sample_view());
        rig.run(Command::ShowDiagnostics(WINDOW));
        rig.frame(vec![Event::Text("s".into())]);
        rig.key(Key::S);
        assert_eq!(rig.state.address_text, typed);
        let saves = answers(&rig)
            .into_iter()
            .filter(|c| *c == Command::SaveDiagnosticReport(WINDOW))
            .count();
        assert_eq!(saves, 1);
    });
}

#[test]
fn escape_closes_the_panel_and_not_the_question_under_it() {
    within_limit(|| {
        let mut rig = Rig::new(2);
        rig.run(Command::ToggleBookmark(TabId(1)));
        assert!(rig.state.has_prompt());
        rig.diagnostics = Some(sample_view());
        rig.run(Command::ShowDiagnostics(WINDOW));
        rig.key(Key::Escape);
        assert!(!rig.state.diagnostics_open());
        assert!(rig.state.has_prompt());
        rig.key(Key::Escape);
        assert!(!rig.state.has_prompt());
    });
}

#[test]
fn a_press_outside_leaves_the_panel_open() {
    within_limit(|| {
        let mut rig = open();
        let rect = drawn(&rig).expect("the panel is drawn");
        let outside = Pos2::new(rect.left() - 20.0, rect.bottom() - 10.0);
        rig.press(outside);
        rig.release(outside);
        assert!(rig.state.diagnostics_open());
        assert!(answers(&rig).is_empty());
    });
}

#[test]
fn in_full_screen_the_panel_is_drawn_and_answers_its_keys() {
    within_limit(|| {
        let mut rig = Rig::new(2);
        rig.browser.windows[0].fullscreen = true;
        rig.frame(Vec::new());
        rig.diagnostics = Some(sample_view());
        rig.run(Command::ShowDiagnostics(WINDOW));
        assert!(drawn(&rig).is_some(), "the panel is drawn in full screen");
        assert_eq!(rig.key(Key::S), vec![Command::SaveDiagnosticReport(WINDOW)]);
        rig.key(Key::Escape);
        assert!(!rig.state.diagnostics_open());
    });
}

#[test]
fn in_full_screen_a_question_is_drawn_and_answers_escape() {
    within_limit(|| {
        let mut rig = Rig::new(2);
        rig.browser.windows[0].fullscreen = true;
        rig.frame(Vec::new());
        rig.run(Command::ToggleBookmark(TabId(1)));
        assert!(
            rig.ctx
                .memory(|m| m.area_rect(Id::new("chrome-prompt")))
                .is_some()
        );
        rig.key(Key::Escape);
        assert!(!rig.state.has_prompt());
    });
}

#[test]
fn in_full_screen_the_launch_panel_is_drawn_and_answers_escape() {
    within_limit(|| {
        let mut rig = Rig::new(2);
        rig.browser.windows[0].fullscreen = true;
        rig.frame(Vec::new());
        rig.state.open_launcher();
        rig.frame(Vec::new());
        rig.frame(Vec::new());
        assert!(
            rig.ctx
                .memory(|m| m.area_rect(Id::new(("launcher", WINDOW))))
                .is_some()
        );
        rig.key(Key::Escape);
        assert!(!rig.state.has_launcher());
    });
}

#[test]
fn with_no_view_yet_the_panel_still_opens_and_closes() {
    within_limit(|| {
        let mut rig = Rig::new(2);
        rig.run(Command::ShowDiagnostics(WINDOW));
        assert!(drawn(&rig).is_some());
        assert_eq!(shown(&rig).len(), 5);
        rig.key(Key::Escape);
        assert!(!rig.state.diagnostics_open());
    });
}

#[test]
fn a_focused_finding_is_read_whole_in_the_detail_block() {
    within_limit(|| {
        let mut rig = open();
        let finding = longest_finding();
        let line = position(
            &rig,
            |row| matches!(row, Row::Line { label, .. } if *label == finding.title),
        );
        move_to(&mut rig, line);
        rig.frame(Vec::new());
        let panel = drawn(&rig).expect("the panel is drawn");
        let parts = [
            squeezed(&finding.title),
            squeezed(&finding.detail),
            squeezed(finding.owner),
        ];
        let block = painted(&rig)
            .into_iter()
            .find(|(_, text, cut)| !cut && parts.iter().all(|part| text.contains(part.as_str())));
        let (rect, _, _) = block.expect("the detail block holds the whole finding, uncut");
        assert!(
            panel.contains(rect.min) && panel.contains(rect.max),
            "the detail block is inside the panel: {rect:?} in {panel:?}"
        );
    });
}

#[test]
fn a_line_too_long_for_its_column_is_cut_with_an_ellipsis() {
    within_limit(|| {
        let mut rig = open();
        settled(&mut rig);
        let cut = painted(&rig)
            .into_iter()
            .filter(|(_, text, cut)| *cut && text.ends_with('\u{2026}'))
            .count();
        assert!(
            cut >= 2,
            "the long finding's label and value end in an ellipsis: {cut}"
        );
    });
}

#[test]
fn the_hint_says_what_enter_does() {
    within_limit(|| {
        let mut rig = open();
        settled(&mut rig);
        let hint = squeezed("Enter runs, folds or shows.");
        assert!(
            painted(&rig)
                .iter()
                .any(|(_, text, _)| text.contains(&hint)),
            "the hint row names what Enter does"
        );
    });
}

#[test]
fn the_longest_owner_an_engine_finding_names_is_read_whole_too() {
    within_limit(|| {
        let mut rig = Rig::new(2);
        let mut view = sample_view();
        let finding = longest_finding();
        let owner = "the engine crate's Engine::diagnose and TabHost::diagnose (the traits: crates/osmena-engine/src/lib.rs)";
        view.findings[0].owner = owner;
        rig.diagnostics = Some(view);
        rig.run(Command::ShowDiagnostics(WINDOW));
        settled(&mut rig);
        let line = position(
            &rig,
            |row| matches!(row, Row::Line { label, .. } if *label == finding.title),
        );
        move_to(&mut rig, line);
        rig.frame(Vec::new());
        let parts = [
            squeezed(&finding.title),
            squeezed(&finding.detail),
            squeezed(owner),
        ];
        assert!(
            painted(&rig)
                .iter()
                .any(|(_, text, cut)| !cut && parts.iter().all(|part| text.contains(part.as_str()))),
            "the detail block holds the title, the detail and the longest owner, uncut"
        );
    });
}
