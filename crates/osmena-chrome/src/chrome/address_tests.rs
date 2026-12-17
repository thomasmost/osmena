//! The address bar of an open tab, typed into the way a keyboard types:
//! the rig of `drag_tests`, the field given the keyboard, and the text
//! arriving a character a frame. It completes ahead of the typist as the
//! Launch Panel's field does.

use egui::{Event, Modifiers};

use super::drag_tests::Rig;
use super::*;

fn url(text: &str) -> Url {
    Url::parse(text).expect("a test address")
}

/// A rig that has been to GitHub's front page five times, to a page
/// deep in it once, and to Gitlab twice; the address bar has the
/// keyboard, its text selected.
fn visited() -> Rig {
    let mut rig = Rig::new(2);
    for n in 0..5 {
        rig.browser
            .history
            .record(&url("https://github.com/"), "GitHub", 100 + n);
    }
    rig.browser.history.record(
        &url("https://github.com/rust-lang/rust"),
        "rust-lang/rust",
        200,
    );
    for n in 0..2 {
        rig.browser
            .history
            .record(&url("https://gitlab.com/"), "GitLab", 300 + n);
    }
    rig.state.focus_address = true;
    rig.frame(Vec::new());
    rig.frame(Vec::new());
    rig
}

fn type_text(rig: &mut Rig, text: &str) {
    for c in text.chars() {
        rig.frame(vec![Event::Text(c.to_string())]);
    }
}

fn key(rig: &mut Rig, key: Key) -> Vec<Command> {
    let mut commands = Vec::new();
    for pressed in [true, false] {
        commands.extend(rig.frame(vec![Event::Key {
            key,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers: Modifiers::NONE,
        }]));
    }
    commands
}

#[test]
fn the_address_bar_completes_to_the_most_visited_page() {
    let mut rig = visited();
    type_text(&mut rig, "gi");
    assert_eq!(rig.state.suggest.typed, "gi");
    assert_eq!(
        rig.state.address_text, "github.com",
        "the front page, visited most, stands in the field"
    );
    // The completed rest is selected: the next character replaces it.
    type_text(&mut rig, "tl");
    assert_eq!(rig.state.suggest.typed, "gitl");
    assert_eq!(rig.state.address_text, "gitlab.com");
}

#[test]
fn enter_opens_the_completed_page_in_the_tab() {
    let mut rig = visited();
    type_text(&mut rig, "gi");
    assert_eq!(
        key(&mut rig, Key::Enter),
        vec![Command::Navigate {
            tab: TabId(1),
            url: url("https://github.com/"),
        }]
    );
}

#[test]
fn a_deletion_leaves_the_typing_and_completes_nothing() {
    let mut rig = visited();
    type_text(&mut rig, "gi");
    key(&mut rig, Key::Backspace);
    assert_eq!(rig.state.address_text, "gi", "the completed rest is gone");
    assert_eq!(rig.state.suggest.completion, None);
    // What is left is a search, as typed.
    assert_eq!(
        key(&mut rig, Key::Enter),
        vec![Command::Search {
            tab: TabId(1),
            query: "gi".to_string(),
        }]
    );
}

#[test]
fn the_arrows_pick_a_match_and_come_back_to_the_completion() {
    let mut rig = visited();
    type_text(&mut rig, "gi");
    key(&mut rig, Key::ArrowDown);
    assert_ne!(
        rig.state.address_text, "github.com",
        "a match under the completed page is picked"
    );
    assert!(rig.state.suggest.picked.is_some());
    key(&mut rig, Key::ArrowUp);
    assert_eq!(rig.state.suggest.picked, None);
    assert_eq!(rig.state.address_text, "github.com");
}

#[test]
fn the_lead_stands_for_what_enter_opens_and_for_the_page_at_rest() {
    let page = url("https://docs.example/guide");
    let github = Completion {
        suggestion: Suggestion {
            url: url("https://github.com/"),
            title: "GitHub".to_string(),
            source: SuggestionSource::History,
        },
        text: "github.com".to_string(),
    };
    // At rest, whatever the field reads: the tab's own page.
    assert_eq!(
        address_lead("gi", Some(&github), false, &page),
        AddressLead::Site(page.clone())
    );
    // Completed, while the field still reads so.
    assert_eq!(
        address_lead("github.com", Some(&github), true, &page),
        AddressLead::Site(url("https://github.com/"))
    );
    // The typist went on past the completion: what the text is.
    assert_eq!(
        address_lead("gitlab.com", Some(&github), true, &page),
        AddressLead::Site(url("https://gitlab.com/"))
    );
    assert_eq!(
        address_lead("rust egui", None, true, &page),
        AddressLead::Search
    );
    assert_eq!(address_lead("", None, true, &page), AddressLead::Search);
}

#[test]
fn a_completed_sites_icon_is_asked_of_the_shell_once() {
    let mut rig = visited();
    // The page at rest asked for its own; that is not this test's.
    rig.state.take_site_icon_misses();
    type_text(&mut rig, "gi");
    assert_eq!(rig.state.address_text, "github.com");
    // The rig hands the chrome no icons, as a shell that has not read
    // this one yet: the host is noted, once for all the frames.
    assert_eq!(rig.state.take_site_icon_misses(), vec!["github.com"]);
}
