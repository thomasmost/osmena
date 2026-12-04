//! The "Memory saved" chip of a tab that slept and was woken, in the rig
//! of `drag_tests.rs`.

use egui::Id;
use osmena_core::{Command, EngineEvent, LoadState, TabId, TabSleep, WindowId, apply};

use super::drag_tests::{Rig, within_limit};
use super::memory_saved_text;

/// Whether the chip is drawn now. Two frames: egui answers
/// `read_response` from the pass before last until a new pass begins,
/// so one frame after a change would still see the old chrome.
fn chip(rig: &mut Rig) -> Option<egui::Rect> {
    rig.frame(vec![]);
    rig.frame(vec![]);
    rig.ctx
        .read_response(Id::new(("memory-chip", WindowId(1))))
        .map(|response| response.rect)
}

#[test]
fn a_tab_that_never_slept_has_no_chip() {
    let mut rig = Rig::new(2);
    assert_eq!(chip(&mut rig), None);
}

#[test]
fn a_woken_tab_shows_the_chip_until_it_goes_to_another_page() {
    let mut rig = Rig::new(2);
    // Tab 2 asleep behind tab 1, as the model leaves it.
    {
        let t = &mut rig.browser.windows[0].tabs[1];
        t.deferred = true;
        t.slept = true;
    }
    assert_eq!(chip(&mut rig), None, "asleep, and not on show");
    rig.run(Command::ActivateTab(TabId(2)));
    assert!(chip(&mut rig).is_some(), "woken");
    apply(
        &mut rig.browser,
        &EngineEvent::LoadStateChanged {
            tab: TabId(2),
            state: LoadState::Complete,
        },
    );
    assert!(chip(&mut rig).is_some(), "its own load is over");
    apply(
        &mut rig.browser,
        &EngineEvent::UrlChanged {
            tab: TabId(2),
            url: "https://site2.example/next".parse().unwrap(),
        },
    );
    assert_eq!(chip(&mut rig), None, "another page");
}

#[test]
fn the_chip_goes_when_the_woken_tab_is_put_behind_another() {
    let mut rig = Rig::new(2);
    {
        let t = &mut rig.browser.windows[0].tabs[1];
        t.deferred = true;
        t.slept = true;
    }
    rig.run(Command::ActivateTab(TabId(2)));
    assert!(chip(&mut rig).is_some());
    rig.run(Command::ActivateTab(TabId(1)));
    assert_eq!(chip(&mut rig), None);
    rig.run(Command::ActivateTab(TabId(2)));
    assert_eq!(chip(&mut rig), None, "seen once");
}

#[test]
fn a_click_on_the_chip_opens_its_popup_and_the_window_goes_on_drawing() {
    within_limit(|| {
        let mut rig = Rig::new(1);
        rig.browser.windows[0].tabs[0].slept = true;
        let at = chip(&mut rig).expect("the chip").center();
        rig.press(at);
        rig.release(at);
        // A lock taken twice inside the popup would hang here.
        rig.frame(vec![]);
        rig.frame(vec![]);
        assert!(chip(&mut rig).is_some());
    });
}

#[test]
fn the_popups_line_names_the_time_the_tab_waited() {
    assert_eq!(
        memory_saved_text(TabSleep::Min15),
        "This tab was put to sleep after 15 minutes in the background, and has been reloaded."
    );
    assert_eq!(
        memory_saved_text(TabSleep::Off),
        "This tab was put to sleep in the background, and has been reloaded."
    );
}
