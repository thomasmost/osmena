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
        // A woken tab, as the model leaves it: slept, and live again.
        rig.browser.windows[0].tabs[0].slept = true;
        let at = chip(&mut rig).expect("the chip").center();
        rig.press(at);
        rig.release(at);
        // A lock taken twice inside the popup would hang here.
        rig.frame(vec![]);
        rig.frame(vec![]);
        assert!(chip(&mut rig).is_some());
        assert!(egui::Popup::is_any_open(&rig.ctx), "the popup is open");
    });
}

/// The box of the painted text `text`: where its galley is, and its size.
fn painted_box(rig: &Rig, text: &str) -> Option<egui::Rect> {
    rig.shapes.iter().find_map(|clipped| match &clipped.shape {
        egui::Shape::Text(shape) => {
            let shown: String = shape
                .galley
                .rows
                .iter()
                .map(|placed| placed.row.text())
                .collect();
            (shown == text).then(|| egui::Rect::from_min_size(shape.pos, shape.galley.size()))
        }
        _ => None,
    })
}

#[test]
fn the_popups_settings_button_asks_for_the_settings_window() {
    within_limit(|| {
        let mut rig = Rig::new(1);
        // A woken tab, as the model leaves it: slept, and live again.
        rig.browser.windows[0].tabs[0].slept = true;
        let at = chip(&mut rig).expect("the chip").center();
        rig.press(at);
        rig.release(at);
        // The popup is drawn in the frames after the click; its button is
        // found by the label painted in it.
        let button = (0..3)
            .find_map(|_| {
                rig.frame(vec![]);
                painted_box(&rig, "Tab sleep settings…")
            })
            .expect("the popup's button is painted");
        let target = button.center();
        rig.press(target);
        let commands = rig.frame(vec![egui::Event::PointerButton {
            pos: target,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        }]);
        assert!(
            commands.contains(&Command::OpenSettings),
            "the button asks for the settings window: {commands:?}"
        );
    });
}

#[test]
fn the_popups_line_names_the_time_set_and_not_a_time_when_sleep_is_off() {
    assert_eq!(
        memory_saved_text(TabSleep::Min15),
        "This tab was put to sleep in the background, and has been reloaded. \
         The time set in Settings is 15 minutes."
    );
    assert_eq!(
        memory_saved_text(TabSleep::Min5),
        "This tab was put to sleep in the background, and has been reloaded. \
         The time set in Settings is 5 minutes."
    );
    assert_eq!(
        memory_saved_text(TabSleep::Off),
        "This tab was put to sleep in the background, and has been reloaded."
    );
}
