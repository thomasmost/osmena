//! What the chrome asks egui to repaint for, frame by frame, in the rig
//! of `drag_tests.rs`.

use osmena_core::LoadState;

use super::drag_tests::Rig;

/// The repaint requests of the last frame that came from the chrome's
/// own code (animations ask from inside egui and are not counted).
fn asked_by_the_chrome(rig: &mut Rig) -> Vec<String> {
    // Causes are reported one pass late: draw once more, then read.
    rig.frame(vec![]);
    rig.frame(vec![]);
    rig.ctx
        .repaint_causes()
        .iter()
        .filter(|cause| cause.file.ends_with("chrome.rs"))
        .map(|cause| format!("{}:{}", cause.file, cause.line))
        .collect()
}

#[test]
fn a_background_tab_that_loads_asks_for_no_repaint() {
    let mut rig = Rig::new(3);
    rig.browser.windows[0].tabs[1].load = LoadState::Loading;
    assert_eq!(asked_by_the_chrome(&mut rig), Vec::<String>::new());
}

#[test]
fn the_active_tab_that_loads_keeps_its_spinner_turning() {
    let mut rig = Rig::new(3);
    rig.browser.windows[0].tabs[0].load = LoadState::Loading;
    assert!(!asked_by_the_chrome(&mut rig).is_empty());
}
