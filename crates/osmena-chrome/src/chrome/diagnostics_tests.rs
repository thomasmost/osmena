//! The Diagnostics panel, driven by keys alone with the rig of `drag_tests`:
//! no test here sends a pointer event unless its name says so. Every scene
//! runs under `within_limit`, since the panel reads and rewrites the frame's
//! input.

use std::path::PathBuf;

use egui::{Event, Key, Modifiers};
use osmena_core::diagnostics::{Finding, Severity};
use osmena_core::{EngineEvent, apply, dispatch};

use super::drag_tests::{Rig, within_limit};
use super::*;
use crate::diagnostics::{
    CORE_OWNERS, ENGINE_OWNER, HINT, HINT_GAP, PAGE, REFERENCE_DETAIL, REFERENCE_TITLE, Row,
    SECTION_GAP, Section, detail_id, hairline_id, hint_id, list_id, longest_finding, measure,
    owner_job, panel_width, row_id, rows, sample_view,
};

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
        // The field has the keyboard and the typing is in it, before the
        // panel opens.
        rig.state.focus_address = true;
        rig.frame(Vec::new());
        rig.frame(vec![Event::Text("abc".into())]);
        let typed = rig.state.address_text.clone();
        assert!(
            typed.contains("abc"),
            "the typing is in the field before the panel opens: {typed:?}"
        );
        // The panel opens, and the text, a paste and an IME commit arrive on
        // the frame it opens: the field still has the keyboard then. Its own
        // events are taken out of the frame's input before it reads them.
        rig.diagnostics = Some(sample_view());
        rig.state.open_diagnostics();
        rig.frame(vec![
            Event::Text("s".into()),
            Event::Paste("p".into()),
            Event::Ime(egui::ImeEvent::Commit("i".into())),
        ]);
        let left = rig.ctx.input(|input| input.events.clone());
        assert!(
            left.iter()
                .all(|e| !matches!(e, Event::Text(_) | Event::Paste(_) | Event::Ime(_))),
            "no text event is left in the frame for the field: {left:?}"
        );
        assert_eq!(rig.state.address_text, typed, "the field is unchanged");
        assert!(rig.state.diagnostics_open());
    });
}

#[test]
fn enter_on_the_frame_the_panel_opens_is_the_panels_alone() {
    within_limit(|| {
        let mut rig = Rig::new(2);
        rig.state.focus_address = true;
        rig.frame(Vec::new());
        rig.frame(vec![Event::Text("abc".into())]);
        rig.diagnostics = Some(sample_view());
        rig.state.open_diagnostics();
        // The field has the keyboard on this frame, and an Enter arrives:
        // the field's own Enter would navigate, so the panel's Enter (its
        // first row, Save) must be the only answer.
        let answered = rig.frame(vec![Event::Key {
            key: Key::Enter,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        }]);
        assert_eq!(answered, vec![Command::SaveDiagnosticReport(WINDOW)]);
    });
}

/// Where the focused row was drawn in the last frame, read by its id.
fn focused_rect(rig: &Rig) -> Rect {
    rig.ctx
        .read_response(row_id(WINDOW, focus(rig)))
        .expect("the focused row is drawn")
        .rect
}

/// Where the list's visible rect was drawn in the last frame, read by its id.
fn list_rect(rig: &Rig) -> Rect {
    rig.ctx
        .read_response(list_id(WINDOW))
        .expect("the list is drawn")
        .rect
}

/// Whether the focused row lies within the list's visible rect.
fn focus_in_view(rig: &Rig) -> bool {
    let (row, list) = (focused_rect(rig), list_rect(rig));
    row.top() >= list.top() - 0.5 && row.bottom() <= list.bottom() + 0.5
}

#[test]
fn the_keys_keep_the_focused_row_in_the_list() {
    within_limit(|| {
        let mut rig = open();
        settled(&mut rig);
        let count = shown(&rig).len();
        let list = list_rect(&rig);
        assert!(
            list.height() < count as f32 * 24.0,
            "the sample has more rows than the list shows: {count} rows in {list:?}"
        );
        // The list scrolls to the row over a few frames, so each key is
        // followed by frames until the scroll is at rest.
        rig.key(Key::End);
        settled(&mut rig);
        assert_eq!(focus(&rig), count - 1);
        assert!(focus_in_view(&rig), "End brings the last row into the list");
        rig.key(Key::Home);
        settled(&mut rig);
        assert_eq!(focus(&rig), 0);
        assert!(
            focus_in_view(&rig),
            "Home brings the first row into the list"
        );
        // Down past the fold one row at a time, the focused row in view after
        // each, and clear of the fade at the list's foot while rows remain
        // below it.
        let fade = rig.ctx.global_style().spacing.scroll.fade.size;
        for step in 1..count {
            rig.key(Key::ArrowDown);
            settled(&mut rig);
            assert_eq!(focus(&rig), step);
            assert!(focus_in_view(&rig), "row {step} is in the list after Down");
            if step + 1 < count {
                let (row, list) = (focused_rect(&rig), list_rect(&rig));
                assert!(
                    row.bottom() <= list.bottom() - fade + 0.5,
                    "row {step} clears the fade of {fade} at the foot: {row:?} in {list:?}"
                );
            }
        }
        // Up from the last row, the focused row clear of the fade at the top
        // while rows remain above it.
        for step in (0..count - 1).rev() {
            rig.key(Key::ArrowUp);
            settled(&mut rig);
            assert_eq!(focus(&rig), step);
            assert!(focus_in_view(&rig), "row {step} is in the list after Up");
            if step > 0 {
                let (row, list) = (focused_rect(&rig), list_rect(&rig));
                assert!(
                    row.top() >= list.top() + fade - 0.5,
                    "row {step} clears the fade of {fade} at the head: {row:?} in {list:?}"
                );
            }
        }
    });
}

/// Where the element `id` was drawn in the last frame.
fn drawn_at(rig: &Rig, id: Id, what: &str) -> Rect {
    rig.ctx
        .read_response(id)
        .unwrap_or_else(|| panic!("{what} is drawn"))
        .rect
}

#[test]
fn the_list_is_set_off_from_the_detail_by_a_hairline_and_gaps() {
    within_limit(|| {
        let mut rig = open();
        settled(&mut rig);
        let list = list_rect(&rig);
        let line = drawn_at(&rig, hairline_id(WINDOW), "the hairline");
        let detail = drawn_at(&rig, detail_id(WINDOW), "the detail block");
        let hint = drawn_at(&rig, hint_id(WINDOW), "the hint row");
        assert!(
            (line.top() - list.bottom() - SECTION_GAP).abs() < 0.5,
            "{SECTION_GAP} points between the list and the hairline: {list:?} {line:?}"
        );
        assert!(
            (line.height() - 1.0).abs() < 0.5,
            "the hairline is one point high: {line:?}"
        );
        assert!(
            (detail.top() - line.bottom() - SECTION_GAP).abs() < 0.5,
            "{SECTION_GAP} points between the hairline and the detail block: {line:?} {detail:?}"
        );
        assert!(
            (hint.top() - detail.bottom() - HINT_GAP).abs() < 0.5,
            "{HINT_GAP} points between the detail block and the hint row: {detail:?} {hint:?}"
        );
        let dark = rig.ctx.global_style().visuals.dark_mode;
        let palette = Palette::new(rig.browser.settings.chrome_color, dark);
        let painted_line = rig.shapes.iter().any(|clipped| {
            matches!(
                &clipped.shape,
                egui::Shape::LineSegment { points, stroke }
                    if stroke.color == palette.hairline
                        && (points[0].y - line.center().y).abs() < 0.5
            )
        });
        assert!(
            painted_line,
            "the hairline is painted in the hairline colour"
        );
    });
}

#[test]
fn an_action_or_a_heading_says_what_enter_does_in_the_detail_block() {
    within_limit(|| {
        let mut rig = open();
        settled(&mut rig);
        let block = drawn_at(&rig, detail_id(WINDOW), "the detail block");
        // The first row is the Save action.
        let said = |rig: &Rig, words: &str| -> bool {
            let words = squeezed(words);
            painted(rig).iter().any(|(rect, text, _)| {
                *text == words && block.contains(rect.min) && block.contains(rect.max)
            })
        };
        assert!(
            said(&rig, "Enter saves a report"),
            "the focused action says what Enter does, in the detail block"
        );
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
        settled(&mut rig);
        assert!(
            said(&rig, "Enter folds this section"),
            "an open heading says it folds"
        );
    });
}

#[test]
fn tab_with_the_panel_open_leaves_no_widget_focused() {
    within_limit(|| {
        let mut rig = open();
        settled(&mut rig);
        rig.key(Key::Tab);
        assert_eq!(
            rig.ctx.memory(|m| m.focused()),
            None,
            "Tab with the panel open focuses no widget under it"
        );
    });
}

#[test]
fn a_press_beside_the_panel_reaches_nothing_under_it() {
    within_limit(|| {
        let mut rig = open();
        settled(&mut rig);
        let panel = drawn(&rig).expect("the panel is drawn");
        let text = rig.state.address_text.clone();
        let reload = rig
            .ctx
            .read_response(Id::new(("nav", Icon::Reload, WINDOW)))
            .expect("the reload button is drawn")
            .rect;
        let beside = reload.center();
        assert!(
            beside.x < panel.left(),
            "the reload button is beside the panel: {beside:?} against {panel:?}"
        );
        rig.press(beside);
        rig.release(beside);
        assert!(
            answers(&rig).is_empty(),
            "no command comes back: {:?}",
            answers(&rig)
        );
        assert!(rig.state.diagnostics_open(), "the panel stays open");
        assert_eq!(rig.state.address_text, text);
    });
}

#[test]
fn a_launch_panel_opened_under_the_panel_is_drawn_beneath_it_and_escape_closes_only_the_panel() {
    within_limit(|| {
        let mut rig = open();
        settled(&mut rig);
        // A tab opened while the panel is up: the Launch Panel is an area of
        // the foreground order, so it is above the panel unless the panel
        // is moved up over it.
        rig.state.open_launcher();
        settled(&mut rig);
        let launcher = rig
            .ctx
            .memory(|m| m.area_rect(Id::new(("launcher", WINDOW))))
            .expect("the Launch Panel is drawn");
        assert_eq!(
            rig.ctx.layer_id_at(launcher.center()),
            Some(egui::LayerId::new(
                egui::Order::Foreground,
                Id::new(("diagnostics", WINDOW))
            )),
            "the panel is above the Launch Panel opened after it"
        );
        rig.key(Key::Escape);
        assert!(!rig.state.diagnostics_open());
        assert!(rig.state.has_launcher(), "Escape leaves the Launch Panel");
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
            |row| matches!(row, Row::Finding { title, .. } if *title == finding.title),
        );
        move_to(&mut rig, line);
        rig.frame(Vec::new());
        let panel = drawn(&rig).expect("the panel is drawn");
        let block = drawn_at(&rig, detail_id(WINDOW), "the detail block");
        assert!(
            panel.contains(block.min) && panel.contains(block.max),
            "the detail block is inside the panel: {block:?} in {panel:?}"
        );
        // The title and the detail are one uncut text, and the owner is a
        // text of its own, uncut, under them, all inside the block.
        assert!(
            read_whole(
                &rig,
                block,
                &[squeezed(&finding.title), squeezed(&finding.detail)]
            ),
            "the title and the detail read whole in the block"
        );
        assert!(
            read_whole(&rig, block, &[squeezed(finding.owner)]),
            "the owner reads whole in the block"
        );
    });
}

/// Whether one text the last frame painted, uncut, holds every one of `parts`
/// and lies inside `block`.
fn read_whole(rig: &Rig, block: Rect, parts: &[String]) -> bool {
    painted(rig).iter().any(|(rect, text, cut)| {
        !cut && block.contains(rect.min)
            && block.contains(rect.max)
            && parts.iter().all(|part| text.contains(part.as_str()))
    })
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
            |row| matches!(row, Row::Finding { title, .. } if *title == finding.title),
        );
        move_to(&mut rig, line);
        rig.frame(Vec::new());
        let block = drawn_at(&rig, detail_id(WINDOW), "the detail block");
        assert!(
            read_whole(
                &rig,
                block,
                &[squeezed(&finding.title), squeezed(&finding.detail)]
            ),
            "the title and the detail read whole in the block"
        );
        assert!(
            read_whole(&rig, block, &[squeezed(owner)]),
            "the longest owner reads whole in the block, on its own lines"
        );
    });
}

#[test]
fn a_finding_the_rules_build_without_a_quoted_title_is_read_whole() {
    within_limit(|| {
        let mut rig = Rig::new(2);
        let mut view = sample_view();
        // The rules' longest text that quotes no window's title: a capture
        // held on a tab the window does not show, with its owner. Its title
        // and its detail need two lines each at the panel's width.
        let title = "Window 1 of profile \"default\": the pointer capture belongs to tab 12, which is not what the window shows";
        let detail = "Held for 1 min 12 s with Left, Right. The window shows tab 1. This is ordinary while the button is truly down across a tab switch, and a wedge otherwise.";
        let owner = "crates/osmena-chrome/src/routing.rs";
        view.findings.insert(
            0,
            Finding {
                severity: Severity::Warning,
                title: title.into(),
                detail: detail.into(),
                owner,
            },
        );
        rig.diagnostics = Some(view);
        rig.run(Command::ShowDiagnostics(WINDOW));
        settled(&mut rig);
        let line = position(
            &rig,
            |row| matches!(row, Row::Finding { title: t, .. } if t == title),
        );
        move_to(&mut rig, line);
        settled(&mut rig);
        let block = drawn_at(&rig, detail_id(WINDOW), "the detail block");
        assert!(
            read_whole(&rig, block, &[squeezed(title), squeezed(detail)]),
            "the title and the detail read whole in the block"
        );
        assert!(
            read_whole(&rig, block, &[squeezed(owner)]),
            "the owner reads whole in the block"
        );
    });
}

#[test]
fn a_finding_too_long_for_the_detail_block_keeps_its_owner_whole() {
    within_limit(|| {
        let mut rig = Rig::new(2);
        let mut view = sample_view();
        // A window's title of a few hundred characters, quoted in the title
        // and the detail as a system window's finding quotes it.
        let page = "Notes from the planning round, with every draft attached for review by the whole team and its guests";
        let title = format!("Window 1 of profile \"default\": {page}, then more of it");
        let detail =
            "The quoted title is above in full, and nothing of it is cut from the title itself. "
                .repeat(12);
        let owner = "crates/osmena-chrome/src/diagnostics.rs";
        view.findings.insert(
            0,
            Finding {
                severity: Severity::Warning,
                title: title.clone(),
                detail: detail.clone(),
                owner,
            },
        );
        rig.diagnostics = Some(view);
        rig.run(Command::ShowDiagnostics(WINDOW));
        settled(&mut rig);
        let line = position(
            &rig,
            |row| matches!(row, Row::Finding { title: t, .. } if *t == title),
        );
        move_to(&mut rig, line);
        settled(&mut rig);
        let block = drawn_at(&rig, detail_id(WINDOW), "the detail block");
        let panel = drawn(&rig).expect("the panel is drawn");
        // The owner is painted whole, inside the block and the panel.
        let owner_text = squeezed(owner);
        let (owner_rect, _, owner_cut) = painted(&rig)
            .into_iter()
            .find(|(_, text, _)| text.contains(&owner_text))
            .expect("the owner is painted");
        assert!(!owner_cut, "the owner is not cut");
        assert!(
            block.contains(owner_rect.min) && block.contains(owner_rect.max),
            "the owner is inside the detail block: {owner_rect:?} in {block:?}"
        );
        assert!(
            panel.contains(owner_rect.min) && panel.contains(owner_rect.max),
            "the owner is inside the panel: {owner_rect:?} in {panel:?}"
        );
        // The detail is what is cut: painted with an ellipsis, inside the block.
        let detail_start = squeezed("The quoted title is above in full");
        assert!(
            painted(&rig).iter().any(|(rect, text, cut)| {
                *cut && text.ends_with('\u{2026}')
                    && text.contains(&detail_start)
                    && block.contains(rect.min)
            }),
            "the detail is cut with an ellipsis inside the block"
        );
    });
}

/// The rows of the galley that holds `text`, white space aside, as the last
/// frame painted it: each row's text, in order.
fn galley_rows(rig: &Rig, text: &str) -> Option<Vec<String>> {
    rig.shapes.iter().find_map(|clipped| match &clipped.shape {
        egui::Shape::Text(shape) => {
            let rows: Vec<String> = shape
                .galley
                .rows
                .iter()
                .map(|placed| placed.row.text().to_string())
                .collect();
            let joined: String = rows.concat().split_whitespace().collect();
            (joined == squeezed(text)).then_some(rows)
        }
        _ => None,
    })
}

/// Whether no word of a wrapped text is split between two of its rows: each
/// row but the last ends at a space, or the row after it begins at one.
fn no_word_split(rows: &[String]) -> bool {
    rows.windows(2).all(|pair| {
        pair[0].ends_with(char::is_whitespace) || pair[1].starts_with(char::is_whitespace)
    })
}

#[test]
fn the_engine_owner_wraps_at_spaces_and_no_row_ends_inside_a_word() {
    within_limit(|| {
        let owner = "the engine crate's Engine::diagnose and TabHost::diagnose (the traits: crates/osmena-engine/src/lib.rs)";
        let mut rig = Rig::with_size(2, egui::Vec2::new(400.0, 760.0));
        let mut view = sample_view();
        view.findings[0].owner = owner;
        rig.diagnostics = Some(view);
        rig.run(Command::ShowDiagnostics(WINDOW));
        settled(&mut rig);
        let finding = longest_finding();
        let line = position(
            &rig,
            |row| matches!(row, Row::Finding { title, .. } if *title == finding.title),
        );
        move_to(&mut rig, line);
        settled(&mut rig);
        let rows = galley_rows(&rig, owner).expect("the owner is painted whole");
        assert!(rows.len() >= 2, "the owner wraps at this width: {rows:?}");
        assert!(no_word_split(&rows), "no row ends inside a word: {rows:?}");
    });
}

/// The reference finding the panel is sized for, with the engine's owner: the
/// longest title, detail and owner the core builds.
fn reference() -> Finding {
    Finding {
        severity: Severity::Warning,
        title: REFERENCE_TITLE.into(),
        detail: REFERENCE_DETAIL.into(),
        owner: ENGINE_OWNER,
    }
}

/// A window of `size` with the sample view and the reference finding first,
/// its focus on that finding, and the panel settled.
fn reference_focused(size: egui::Vec2) -> Rig {
    let mut rig = Rig::with_size(2, size);
    let mut view = sample_view();
    view.findings.insert(0, reference());
    rig.diagnostics = Some(view);
    rig.run(Command::ShowDiagnostics(WINDOW));
    settled(&mut rig);
    let line = position(
        &rig,
        |row| matches!(row, Row::Finding { title, .. } if title == REFERENCE_TITLE),
    );
    move_to(&mut rig, line);
    settled(&mut rig);
    rig
}

/// How many of the `count` rows lie whole inside the list's visible rect in
/// the last frame.
fn rows_in_list(rig: &Rig, count: usize) -> usize {
    let list = list_rect(rig);
    (0..count)
        .filter(|index| {
            rig.ctx
                .read_response(row_id(WINDOW, *index))
                .is_some_and(|response| {
                    response.rect.top() >= list.top() - 0.5
                        && response.rect.bottom() <= list.bottom() + 0.5
                })
        })
        .count()
}

#[test]
fn the_reference_finding_reads_whole_in_the_block_at_700_and_400_wide() {
    within_limit(|| {
        for width in [700.0_f32, 400.0] {
            let rig = reference_focused(egui::Vec2::new(width, 760.0));
            let block = drawn_at(&rig, detail_id(WINDOW), "the detail block");
            assert!(
                read_whole(
                    &rig,
                    block,
                    &[squeezed(REFERENCE_TITLE), squeezed(REFERENCE_DETAIL)]
                ),
                "at {width} wide the title and the detail read whole in the block"
            );
            assert!(
                read_whole(&rig, block, &[squeezed(ENGINE_OWNER)]),
                "at {width} wide the owner reads whole in the block"
            );
            let rows = galley_rows(&rig, ENGINE_OWNER).expect("the owner is painted");
            assert!(no_word_split(&rows), "at {width} wide: {rows:?}");
        }
    });
}

#[test]
fn at_the_smallest_window_the_owner_is_whole_and_the_head_is_cut_with_an_ellipsis() {
    within_limit(|| {
        let size = egui::Vec2::new(400.0, 300.0);
        let rig = reference_focused(size);
        let block = drawn_at(&rig, detail_id(WINDOW), "the detail block");
        let panel = drawn(&rig).expect("the panel is drawn");
        let window = Rect::from_min_size(Pos2::ZERO, size);
        assert!(
            window.contains(panel.min)
                && window.contains(panel.max)
                && panel.contains(block.min)
                && panel.contains(block.max),
            "the block is inside the panel and the panel inside the window: {block:?} {panel:?}"
        );
        let owner = squeezed(ENGINE_OWNER);
        let owner_whole = painted(&rig).into_iter().any(|(rect, text, cut)| {
            text == owner && !cut && block.contains(rect.min) && block.contains(rect.max)
        });
        assert!(owner_whole, "the owner is whole inside the block");
        let rows = galley_rows(&rig, ENGINE_OWNER).expect("the owner is painted");
        assert!(no_word_split(&rows), "the owner splits no word: {rows:?}");
        assert!(
            painted(&rig).iter().any(|(rect, text, cut)| {
                *cut && text.ends_with('\u{2026}')
                    && block.contains(rect.min)
                    && block.contains(rect.max)
            }),
            "the head is cut with an ellipsis inside the block"
        );
        let shown_rows = shown(&rig).len();
        let visible = rows_in_list(&rig, shown_rows);
        assert!(visible >= 2, "the list shows at least two rows: {visible}");
    });
}

#[test]
fn every_owner_the_core_builds_fits_the_rows_the_block_is_sized_for() {
    within_limit(|| {
        // The narrowest panel: a window of the smallest size the shell allows.
        let rig = Rig::with_size(2, egui::Vec2::new(400.0, 300.0));
        let width = panel_width(400.0);
        let inner = width - 2.0 * 18.0;
        let palette = Palette::new(rig.browser.settings.chrome_color, false);
        let measured = measure(&rig.ctx, &palette, inner);
        for owner in CORE_OWNERS {
            let rows = rig.ctx.fonts_mut(|f| {
                f.layout_job(owner_job(owner, &palette, inner, usize::MAX))
                    .rows
                    .len()
            });
            assert!(
                rows <= measured.owner_rows,
                "{owner} takes {rows} rows, more than the {} the block is sized for",
                measured.owner_rows
            );
        }
    });
}

#[test]
fn an_owner_longer_than_any_the_core_builds_is_cut_with_an_ellipsis() {
    within_limit(|| {
        // Longer than the block's lines at the narrowest width: no owner the
        // core builds is, so this is the cut that a fixed owner never needs.
        let owner: &'static str = Box::leak(
            "a long list of the files that own this window's state, one after another; "
                .repeat(12)
                .into_boxed_str(),
        );
        let mut rig = Rig::with_size(2, egui::Vec2::new(400.0, 760.0));
        let mut view = sample_view();
        view.findings[0].owner = owner;
        rig.diagnostics = Some(view);
        rig.run(Command::ShowDiagnostics(WINDOW));
        settled(&mut rig);
        let finding = longest_finding();
        let line = position(
            &rig,
            |row| matches!(row, Row::Finding { title, .. } if *title == finding.title),
        );
        move_to(&mut rig, line);
        settled(&mut rig);
        let block = drawn_at(&rig, detail_id(WINDOW), "the detail block");
        assert!(
            painted(&rig).iter().any(|(rect, text, cut)| {
                *cut && text.ends_with('\u{2026}')
                    && text.contains(&squeezed("a long list"))
                    && block.contains(rect.min)
                    && block.contains(rect.max)
            }),
            "the owner is cut with an ellipsis inside the block"
        );
    });
}

#[test]
fn the_hint_reads_whole_down_to_the_smallest_window() {
    within_limit(|| {
        for (width, height) in [(600.0_f32, 760.0), (400.0, 760.0), (400.0, 300.0)] {
            let mut rig = Rig::with_size(2, egui::Vec2::new(width, height));
            rig.diagnostics = Some(sample_view());
            rig.run(Command::ShowDiagnostics(WINDOW));
            settled(&mut rig);
            let hint = drawn_at(&rig, hint_id(WINDOW), "the hint row");
            assert!(
                read_whole(&rig, hint, &[squeezed(HINT)]),
                "in {width} by {height} every word of the hint is painted, uncut: {hint:?}"
            );
            // At each of these widths the hint takes more than one row, so
            // where its rows break is on show.
            let rows = galley_rows(&rig, HINT).expect("the hint's galley is painted");
            assert!(
                rows.len() >= 2,
                "in {width} by {height} the hint wraps: {rows:?}"
            );
            assert!(
                no_word_split(&rows),
                "in {width} by {height} no word of the hint is split between rows: {rows:?}"
            );
            let visible = rows_in_list(&rig, shown(&rig).len());
            assert!(
                visible >= 2,
                "in {width} by {height} the list shows two rows: {visible}"
            );
        }
    });
}

#[test]
fn enter_on_save_says_it_tries_when_reports_cannot_be_saved() {
    within_limit(|| {
        let mut rig = Rig::new(2);
        let mut view = sample_view();
        view.cannot_save = Some("the folder could not be made".into());
        rig.diagnostics = Some(view);
        rig.run(Command::ShowDiagnostics(WINDOW));
        settled(&mut rig);
        let block = drawn_at(&rig, detail_id(WINDOW), "the detail block");
        let said = squeezed("Enter tries to save a report; the folder could not be made");
        assert!(
            painted(&rig).iter().any(|(rect, text, _)| {
                *text == said && block.contains(rect.min) && block.contains(rect.max)
            }),
            "the Save row says it tries, in the detail block, when nothing can be saved"
        );
        assert!(
            !painted(&rig)
                .iter()
                .any(|(_, text, _)| *text == squeezed("Enter saves a report")),
            "the plain promise is not said while the folder cannot be made"
        );
    });
}

#[test]
fn at_1100_by_500_the_head_and_the_owner_read_whole_and_the_list_keeps_three_rows() {
    within_limit(|| {
        let rig = reference_focused(egui::Vec2::new(1100.0, 500.0));
        let block = drawn_at(&rig, detail_id(WINDOW), "the detail block");
        assert!(
            read_whole(
                &rig,
                block,
                &[squeezed(REFERENCE_TITLE), squeezed(REFERENCE_DETAIL)]
            ),
            "the title and the detail read whole in the block"
        );
        assert!(
            read_whole(&rig, block, &[squeezed(ENGINE_OWNER)]),
            "the owner reads whole in the block"
        );
        let visible = rows_in_list(&rig, shown(&rig).len());
        assert!(
            visible >= 3,
            "the list shows at least three rows: {visible}"
        );
    });
}

/// A rig whose address bar has the keyboard and whose history knows one
/// site, with "si" typed: the suggestions are showing.
fn suggesting() -> Rig {
    let mut rig = Rig::new(2);
    rig.browser.history.record(
        &Url::parse("https://site9.example/").unwrap(),
        "Site nine",
        100,
    );
    rig.state.focus_address = true;
    rig.frame(Vec::new());
    rig.frame(Vec::new());
    for c in "si".chars() {
        rig.frame(vec![Event::Text(c.to_string())]);
    }
    assert!(rig.state.suggest.open, "the suggestions are showing");
    rig
}

#[test]
fn the_holds_list_everything_that_keeps_the_pointer_from_the_page() {
    within_limit(|| {
        let mut rig = Rig::new(3);
        assert!(rig.state.pointer_holds(false).is_empty());
        assert!(!rig.state.popup_open());
        assert_eq!(
            rig.state.pointer_holds(true),
            vec![PointerHold::ChromePopup]
        );
        assert!(
            !rig.state.popup_open(),
            "egui's own popups are the window's to ask about"
        );
        rig.state.open_launcher();
        assert_eq!(rig.state.pointer_holds(false), vec![PointerHold::Launcher]);
        assert!(rig.state.popup_open());
        rig.state.close_launcher();
        rig.state.open_diagnostics();
        assert_eq!(
            rig.state.pointer_holds(false),
            vec![PointerHold::Diagnostics]
        );
    });
}

/// The folder's last tabs are closed by a key (a command, no pointer)
/// while its list is open: the list is closed in the next frame, and the
/// drop is reported.
#[test]
fn a_folder_list_closes_when_its_folder_leaves_the_window() {
    within_limit(|| {
        let mut rig = Rig::new(4);
        rig.folder(1, &[2, 3], false);
        let chip = rig.chip_rect(1).center();
        rig.press(chip);
        rig.release(chip);
        assert_eq!(
            rig.state.pointer_holds(false),
            vec![PointerHold::FolderList(FolderId(1))]
        );
        assert!(rig.state.take_dropped_holds().is_empty());
        dispatch(&mut rig.browser, &Command::CloseTab(TabId(2)));
        dispatch(&mut rig.browser, &Command::CloseTab(TabId(3)));
        assert!(
            rig.browser.windows[0].folders.is_empty(),
            "the folder went with its tabs"
        );
        rig.frame(Vec::new());
        assert!(rig.state.pointer_holds(false).is_empty());
        assert_eq!(
            rig.state.take_dropped_holds(),
            vec![PointerHold::FolderList(FolderId(1))]
        );
        assert!(rig.state.take_dropped_holds().is_empty(), "reported once");
    });
}

#[test]
fn the_suggestions_close_when_the_window_enters_full_screen() {
    within_limit(|| {
        let mut rig = suggesting();
        rig.browser.windows[0].fullscreen = true;
        rig.frame(Vec::new());
        assert!(!rig.state.suggest.open);
        assert!(rig.state.pointer_holds(false).is_empty());
        assert_eq!(
            rig.state.take_dropped_holds(),
            vec![PointerHold::Suggestions]
        );
    });
}

#[test]
fn a_folder_list_closes_when_the_window_enters_full_screen() {
    within_limit(|| {
        let mut rig = Rig::new(4);
        rig.folder(1, &[2, 3], false);
        let chip = rig.chip_rect(1).center();
        rig.press(chip);
        rig.release(chip);
        rig.browser.windows[0].fullscreen = true;
        rig.frame(Vec::new());
        assert_eq!(
            rig.state.take_dropped_holds(),
            vec![PointerHold::FolderList(FolderId(1))]
        );
        assert!(!rig.state.popup_open());
    });
}

/// "Reset input" lets go of every hold the chrome keeps the pointer or
/// the keys with, and says what it was; a prompt and the Diagnostics
/// panel, which are answers the user still owes or is reading, stay.
#[test]
fn reset_input_lets_go_of_every_hold_but_a_question() {
    within_limit(|| {
        let mut rig = Rig::new(4);
        rig.folder(1, &[2, 3], false);
        // A drag of a tab, left hanging with no release.
        let from = rig.tab_rect(4).center();
        rig.press(from);
        rig.drag(from, Pos2::new(from.x - 60.0, from.y));
        assert!(rig.state.tab_drag.is_some());
        rig.state.downloads_open = true;
        // The panel first: opening it closes a folder's list
        // (`open_diagnostics`), and it lies over the strip, so the list
        // that is to be found open under it is put there directly.
        rig.state.open_diagnostics();
        // A question still to be answered: a prompt, which stays. Opening
        // it closes a folder's list, so the list is put there after it.
        rig.state.open_prompt(osmena_core::Prompt::MoveToFolder {
            tabs: vec![TabId(4)],
            suggested: "Reading".to_string(),
            folders: Vec::new(),
        });
        rig.state.open_folder = Some(FolderId(1));
        assert_eq!(
            rig.state.pointer_holds(false),
            vec![
                PointerHold::Prompt,
                PointerHold::Diagnostics,
                PointerHold::FolderList(FolderId(1))
            ]
        );

        let ctx = rig.ctx.clone();
        let let_go = rig.state.reset_input(&ctx);
        assert_eq!(let_go, vec![PointerHold::FolderList(FolderId(1))]);
        assert!(rig.state.tab_drag.is_none());
        assert!(!rig.state.downloads_open);
        assert!(rig.state.diagnostics_open(), "the panel stays open");
        assert_eq!(
            rig.state.pointer_holds(false),
            vec![PointerHold::Prompt, PointerHold::Diagnostics],
            "the question and the panel the reset was asked from stay"
        );
        rig.frame(Vec::new());
        assert!(rig.state.has_prompt(), "the prompt is still drawn");
        // The hanging drag drops nothing at the next release.
        rig.release(Pos2::new(from.x - 60.0, from.y));
        assert!(rig.moves().is_empty());
    });
}

#[test]
fn reset_input_closes_the_launch_panel_and_the_suggestions() {
    within_limit(|| {
        let mut rig = suggesting();
        rig.state.open_launcher();
        let ctx = rig.ctx.clone();
        let let_go = rig.state.reset_input(&ctx);
        assert_eq!(
            let_go,
            vec![PointerHold::Launcher, PointerHold::Suggestions]
        );
        assert!(!rig.state.popup_open());
    });
}

/// The window's heal of a release the system took ends every drag with no
/// drop (`end_drags`), and then gives egui the release. Egui's drag is
/// over, so that release drops nothing: no move and no tab drop comes of
/// it, wherever the pointer is.
#[test]
fn a_tab_drag_ended_with_no_drop_drops_nothing_when_the_release_comes() {
    within_limit(|| {
        let mut rig = Rig::new(4);
        let from = rig.tab_rect(4).center();
        let part_way = Pos2::new(from.x - 60.0, from.y);
        rig.press(from);
        rig.drag(from, part_way);
        assert!(rig.state.tab_drag.is_some(), "the tab is being dragged");
        let ctx = rig.ctx.clone();
        assert!(rig.state.end_drags(&ctx), "a drag was on");
        assert!(rig.state.tab_drag.is_none());
        // The release, at the last pointer position, as the window gives it.
        rig.frame(vec![Event::PointerButton {
            pos: part_way,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: Modifiers::NONE,
        }]);
        for _ in 0..30 {
            rig.frame(Vec::new());
        }
        assert!(rig.moves().is_empty(), "no move comes of it");
        assert!(
            rig.state.take_tab_drop().is_none(),
            "no tab drop comes of it"
        );
    });
}

/// The same for a bookmark chip's drag on the bar: ended with no drop, its
/// release moves nothing.
#[test]
fn a_bookmark_chip_drag_ended_with_no_drop_moves_nothing_when_the_release_comes() {
    within_limit(|| {
        let mut rig = Rig::new(2);
        rig.bookmarks_bar = true;
        for n in 0..3 {
            rig.browser.bookmarks.add(
                osmena_core::Bookmarks::BAR,
                vec![osmena_core::Bookmark {
                    title: format!("Bar {n}"),
                    url: url::Url::parse(&format!("https://bar{n}.example/"))
                        .expect("a test address"),
                }],
            );
        }
        for _ in 0..5 {
            rig.frame(Vec::new());
        }
        let chip = |n: usize| {
            let url = format!("https://bar{n}.example/");
            rig.ctx
                .read_response(egui::Id::new(("bookmark-chip", WindowId(1), url.as_str())))
                .unwrap_or_else(|| panic!("the chip of bar page {n} is drawn"))
                .rect
        };
        let from = chip(0).center();
        let part_way = Pos2::new(chip(1).center().x, from.y);
        rig.press(from);
        rig.drag(from, part_way);
        assert_eq!(rig.state.bar_drag, Some(0), "the chip is being dragged");
        assert!(rig.state.dragging_bookmark());
        let ctx = rig.ctx.clone();
        assert!(rig.state.end_drags(&ctx), "a drag was on");
        assert_eq!(rig.state.bar_drag, None);
        assert!(!rig.state.dragging_bookmark());
        rig.frame(vec![Event::PointerButton {
            pos: part_way,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: Modifiers::NONE,
        }]);
        for _ in 0..30 {
            rig.frame(Vec::new());
        }
        assert!(
            !rig.answered
                .iter()
                .any(|c| matches!(c, Command::MoveBookmark { .. })),
            "the chip's release moves nothing"
        );
    });
}

/// The status area's height for one line of text, with or without its
/// dismiss button: 36 points, the row a label and the glyph button made at
/// commit 77d6656. Measured there with the same rig (a notice "Restarted."
/// and a plain status "Done." both gave an area of 36 points, from y 264 to
/// 300 in a 300-point window, with the text centred at y 282).
const STATUS_ONE_LINE_HEIGHT: f32 = 36.0;

/// Where the status area was drawn this frame, if it was.
fn status_area(rig: &Rig) -> Option<Rect> {
    rig.ctx
        .memory(|m| m.area_rect(Id::new(("status", WindowId(1)))))
}

#[test]
fn a_notice_is_drawn_in_the_status_area_until_dismissed() {
    within_limit(|| {
        let notice = "This profile was restarted after a fault.";
        let mut rig = Rig::new(2);
        rig.frame(vec![]);
        let before = status_area(&rig);
        rig.notice = Some(notice.to_string());
        rig.frame(vec![]);
        rig.frame(vec![]);
        let shown = status_area(&rig).expect("the status area is drawn for a notice");
        assert!(shown.width() > 100.0, "{shown:?}");
        assert_ne!(Some(shown), before, "it was not there before the notice");
        assert!(
            painted(&rig)
                .iter()
                .any(|(_, text, _)| *text == squeezed(notice)),
            "the notice's words are painted"
        );
        // The model's side of the dismissal: the button's click pushes the
        // command `status_line` gave the status, which `dispatch` answers by
        // clearing the notice; then a frame
        // whose notice is what the model holds: the words are gone.
        rig.browser.notice = rig.notice.clone();
        dispatch(&mut rig.browser, &Command::DismissNotice);
        assert_eq!(rig.browser.notice, None);
        rig.notice = rig.browser.notice.clone();
        rig.frame(vec![]);
        assert!(
            !painted(&rig)
                .iter()
                .any(|(_, text, _)| *text == squeezed(notice)),
            "the dismissed notice is no longer painted"
        );
    });
}

/// A report's path as a macOS user has it: about 150 characters, with spaces
/// in its folders and none in its file name.
const LONG_PATH: &str = "/Users/alexandra.river/Library/Application Support/Example Browser/Profiles/Personal Work/diagnostics/20261202-153127-panic.md";

/// The longest of the shell's three notices, with the long path.
fn long_notice() -> String {
    format!(
        "This profile was restarted after a fault. A fault at the same place was reported earlier: {LONG_PATH}"
    )
}

/// An engine error that names the same path, as an engine's words can.
fn long_engine_error() -> String {
    format!("Engine error: the page at {LONG_PATH} stopped while it was loading")
}

/// Asserts that the status area of the settled `rig` holds `text` whole and
/// inside the window of `size`, and that its dismiss button is inside it too
/// and sends `dismiss` when pressed and released on its centre.
fn status_fits_the_window(rig: &mut Rig, size: Vec2, text: &str, dismiss: &Command) {
    settled(rig);
    let window = Rect::from_min_size(Pos2::ZERO, size);
    let status = status_area(rig).expect("the status area is drawn");
    assert!(
        window.contains(status.min) && window.contains(status.max),
        "the status area {status:?} lies inside the window {window:?}"
    );
    let whole = squeezed(text);
    let (rect, cut) = painted(rig)
        .iter()
        .find(|(_, shown, _)| *shown == whole)
        .map(|(rect, _, cut)| (*rect, *cut))
        .expect("the whole text is painted");
    assert!(!cut, "egui did not cut the text short");
    assert!(
        status.contains(rect.min) && status.contains(rect.max),
        "every part of the text is inside the status area: {rect:?} in {status:?}"
    );
    let button = drawn_at(
        rig,
        Id::new(("status-dismiss", WINDOW)),
        "the dismiss button",
    );
    assert!(
        window.contains(button.min) && window.contains(button.max),
        "the dismiss button {button:?} lies inside the window {window:?}"
    );
    rig.press(button.center());
    rig.release(button.center());
    assert!(
        rig.answered.contains(dismiss),
        "a press and release on the dismiss button send {dismiss:?}: {:?}",
        rig.answered
    );
}

#[test]
fn a_long_notice_wraps_inside_the_window_at_the_default_size() {
    within_limit(|| {
        assert!(LONG_PATH.chars().count() >= 120, "the path is long");
        let mut rig = Rig::new(2);
        rig.notice = Some(long_notice());
        status_fits_the_window(
            &mut rig,
            Vec2::new(900.0, 600.0),
            &long_notice(),
            &Command::DismissNotice,
        );
        let rows = galley_rows(&rig, &long_notice()).expect("the notice is painted");
        assert!(
            rows.len() >= 2,
            "the notice wraps onto further lines: {rows:?}"
        );
    });
}

#[test]
fn a_long_notice_wraps_inside_the_window_at_the_smallest_window() {
    within_limit(|| {
        // The shell's smallest window is 400 by 300 points.
        let mut rig = Rig::with_size(2, Vec2::new(400.0, 300.0));
        rig.notice = Some(long_notice());
        status_fits_the_window(
            &mut rig,
            Vec2::new(400.0, 300.0),
            &long_notice(),
            &Command::DismissNotice,
        );
    });
}

#[test]
fn a_long_engine_error_wraps_inside_the_window_at_the_smallest_window() {
    within_limit(|| {
        let mut rig = Rig::with_size(2, Vec2::new(400.0, 300.0));
        rig.engine_error = Some(format!(
            "the page at {LONG_PATH} stopped while it was loading"
        ));
        status_fits_the_window(
            &mut rig,
            Vec2::new(400.0, 300.0),
            &long_engine_error(),
            &Command::DismissEngineError,
        );
    });
}

#[test]
fn a_long_engine_error_of_ordinary_words_wraps_only_at_spaces() {
    within_limit(|| {
        let words = "the page could not be shown because the connection to the server was reset while the document was still arriving from the network, so the browser stopped loading it and kept the address of the page in the tab until the next attempt, which the user may make by hand at any time after reading this message";
        let error = format!("Engine error: {words}");
        for size in [Vec2::new(400.0, 300.0), Vec2::new(900.0, 600.0)] {
            let mut rig = Rig::with_size(2, size);
            rig.engine_error = Some(words.to_string());
            settled(&mut rig);
            let rows = galley_rows(&rig, &error).expect("the error is painted");
            assert!(rows.len() >= 2, "at {size:?} the error wraps: {rows:?}");
            assert!(
                no_word_split(&rows),
                "at {size:?} no row breaks inside a word: {rows:?}"
            );
            status_fits_the_window(&mut rig, size, &error, &Command::DismissEngineError);
        }
    });
}

#[test]
fn a_word_with_no_space_is_broken_inside_the_status_area() {
    within_limit(|| {
        let word = "x".repeat(150);
        let mut rig = Rig::with_size(2, Vec2::new(400.0, 300.0));
        rig.engine_error = Some(word.clone());
        status_fits_the_window(
            &mut rig,
            Vec2::new(400.0, 300.0),
            &format!("Engine error: {word}"),
            &Command::DismissEngineError,
        );
    });
}

/// The box of the painted text `text`: where its galley is, and its size.
fn text_box(rig: &Rig, text: &str) -> Option<Rect> {
    rig.shapes.iter().find_map(|clipped| match &clipped.shape {
        egui::Shape::Text(shape) => {
            let shown: String = shape
                .galley
                .rows
                .iter()
                .map(|placed| placed.row.text())
                .collect();
            (squeezed(&shown) == squeezed(text))
                .then(|| Rect::from_min_size(shape.pos, shape.galley.size()))
        }
        _ => None,
    })
}

#[test]
fn a_short_notice_stays_on_one_line() {
    within_limit(|| {
        let mut rig = Rig::with_size(2, Vec2::new(400.0, 300.0));
        rig.notice = Some("Restarted.".to_string());
        settled(&mut rig);
        let rows = galley_rows(&rig, "Restarted.").expect("the notice is painted");
        assert_eq!(rows.len(), 1, "a short notice is one line: {rows:?}");
        let text = text_box(&rig, "Restarted.").expect("the notice's box is painted");
        let button = drawn_at(
            &rig,
            Id::new(("status-dismiss", WINDOW)),
            "the dismiss button",
        );
        assert!(
            (text.center().y - button.center().y).abs() <= 0.5,
            "the text {text:?} is centred beside the button {button:?}"
        );
        let area = status_area(&rig).expect("the status area is drawn");
        assert_eq!(area.height(), STATUS_ONE_LINE_HEIGHT, "{area:?}");
    });
}

#[test]
fn a_short_engine_error_stays_on_one_line() {
    within_limit(|| {
        let mut rig = Rig::with_size(2, Vec2::new(400.0, 300.0));
        rig.engine_error = Some("Oops.".to_string());
        settled(&mut rig);
        let text = text_box(&rig, "Engine error: Oops.").expect("the error's box is painted");
        let button = drawn_at(
            &rig,
            Id::new(("status-dismiss", WINDOW)),
            "the dismiss button",
        );
        assert!(
            (text.center().y - button.center().y).abs() <= 0.5,
            "the text {text:?} is centred beside the button {button:?}"
        );
        let area = status_area(&rig).expect("the status area is drawn");
        assert_eq!(area.height(), STATUS_ONE_LINE_HEIGHT, "{area:?}");
    });
}

#[test]
fn a_plain_status_with_no_button_keeps_its_one_line_height() {
    within_limit(|| {
        let mut rig = Rig::with_size(2, Vec2::new(400.0, 300.0));
        rig.browser.windows[0].tabs[0].status = "Done.".to_string();
        settled(&mut rig);
        let text = text_box(&rig, "Done.").expect("the status's box is painted");
        let area = status_area(&rig).expect("the status area is drawn");
        assert!(
            (text.center().y - area.center().y).abs() <= 0.5,
            "the text {text:?} is centred in the area {area:?}"
        );
        assert_eq!(area.height(), STATUS_ONE_LINE_HEIGHT, "{area:?}");
    });
}

/// A window of `tabs` tabs whose first, active page has stopped answering,
/// drawn once.
fn unresponsive(tabs: u64) -> Rig {
    let mut rig = Rig::new(tabs);
    rig.browser.windows[0].tabs[0].unresponsive = true;
    rig.frame(vec![]);
    rig
}

/// Presses and releases the primary button at `at`.
fn click_at(rig: &mut Rig, at: Pos2) {
    rig.press(at);
    rig.release(at);
}

#[test]
fn an_unresponsive_active_tab_shows_the_bar_and_another_tabs_does_not() {
    within_limit(|| {
        let rig = unresponsive(2);
        assert!(rig.state.unresponsive_bar.is_some());
        assert!(
            rig.state.pointer_holds(false).is_empty(),
            "the bar holds no pointer"
        );
        let mut other = Rig::new(2);
        other.browser.windows[0].tabs[1].unresponsive = true;
        other.frame(vec![]);
        assert!(
            other.state.unresponsive_bar.is_none(),
            "tab 2 is not the active one"
        );
    });
}

/// Clicks Wait, then Stop, on the bar over an unresponsive page.
#[test]
fn wait_and_stop_answer_for_the_tab_and_the_bar_goes() {
    for stop in [false, true] {
        within_limit(move || {
            let mut rig = unresponsive(2);
            let bar = rig.state.unresponsive_bar.expect("the bar is drawn");
            let button = if stop { bar.stop } else { bar.wait };
            click_at(&mut rig, button.center());
            assert!(
                rig.answered.contains(&Command::EndUnresponsive {
                    tab: TabId(1),
                    stop
                }),
                "{:?}",
                rig.answered
            );
            rig.frame(vec![]);
            assert!(rig.state.unresponsive_bar.is_none());
            assert!(!rig.browser.windows[0].tabs[0].unresponsive);
        });
    }
}

#[test]
fn the_bar_goes_when_the_page_answers_again() {
    within_limit(|| {
        let mut rig = unresponsive(1);
        assert!(rig.state.unresponsive_bar.is_some());
        apply(
            &mut rig.browser,
            &EngineEvent::TabUnresponsive {
                tab: TabId(1),
                unresponsive: false,
            },
        );
        rig.frame(vec![]);
        assert!(rig.state.unresponsive_bar.is_none());
    });
}
