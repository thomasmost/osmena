//! The bookmark popover and the bookmarks bar's chips, driven the way a
//! pointer and a keyboard drive them, with the rig of `drag_tests`: the
//! star clicked and every way out of the popover taken in turn (Done,
//! Remove, Enter, Escape, a press outside, the star again, a pick from
//! the group list), then a chip dragged along the bar, and the drags
//! that end with no release.

use std::sync::mpsc;
use std::time::Duration;

use egui::{Event, LayerId, Modifiers};

use super::drag_tests::Rig;
use super::*;

/// Longer than egui's own patience with a lock (a debug build of it
/// panics after ten seconds), so its words are the ones a failure shows.
const LIMIT: Duration = Duration::from_secs(20);

/// Runs `scene` on a thread of its own and fails if it has not ended
/// within [`LIMIT`]. A frame that takes egui's lock twice never ends: a
/// release build waits for ever, so a scene that could do that is run
/// here, where the test fails instead of hanging the run.
fn within_limit(scene: impl FnOnce() + Send + 'static) {
    let (done, ended) = mpsc::channel();
    let thread = std::thread::spawn(move || {
        scene();
        let _ = done.send(());
    });
    match ended.recv_timeout(LIMIT) {
        // Ended, or panicked (the sender dropped): either way the
        // thread is over, and its panic is the test's.
        Ok(()) | Err(mpsc::RecvTimeoutError::Disconnected) => {
            if let Err(panic) = thread.join() {
                std::panic::resume_unwind(panic);
            }
        }
        Err(mpsc::RecvTimeoutError::Timeout) => {
            panic!("the chrome did not finish a frame in {LIMIT:?}: a lock taken twice?")
        }
    }
}

fn page(n: u64) -> Url {
    Url::parse(&format!("https://site{n}.example/")).expect("a test address")
}

/// A rig whose first tab's page was just bookmarked by a click on the
/// star, the popover open under it.
fn starred() -> Rig {
    starred_among(&[])
}

/// The same, with `groups` there already (a page in each).
fn starred_among(groups: &[&str]) -> Rig {
    let mut rig = Rig::new(2);
    for (i, group) in groups.iter().enumerate() {
        rig.browser.bookmarks.add(
            group,
            vec![Bookmark {
                title: format!("Kept {i}"),
                url: Url::parse(&format!("https://kept{i}.example/")).expect("a test address"),
            }],
        );
    }
    rig.frame(Vec::new());
    let star = rig.state.star_rect.expect("the star is drawn").center();
    click(&mut rig, star);
    assert!(rig.state.has_prompt(), "the star opens the popover");
    assert!(rig.browser.bookmarks.contains(&page(1)), "and bookmarks");
    rig
}

fn click(rig: &mut Rig, at: Pos2) {
    rig.press(at);
    rig.release(at);
}

fn key(rig: &mut Rig, key: Key) {
    for pressed in [true, false] {
        rig.frame(vec![Event::Key {
            key,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers: Modifiers::NONE,
        }]);
    }
}

/// Where the popover was drawn in the last frame.
fn popover(rig: &Rig) -> Rect {
    rig.ctx
        .memory(|m| m.area_rect(Id::new("chrome-prompt")))
        .expect("the popover is drawn")
}

/// The popover's Done button is at its lower right, Remove at its lower
/// left; a press there that is not on the button fails the test's own
/// assertion about what was answered.
fn done_button(rig: &Rig) -> Pos2 {
    let rect = popover(rig);
    Pos2::new(rect.right() - 30.0, rect.bottom() - 20.0)
}

fn remove_button(rig: &Rig) -> Pos2 {
    let rect = popover(rig);
    Pos2::new(rect.left() + 30.0, rect.bottom() - 20.0)
}

/// What the popover has answered so far.
fn answers(rig: &Rig) -> Vec<Command> {
    rig.answered
        .iter()
        .filter(|c| matches!(c, Command::EditBookmark { .. } | Command::RemoveBookmark(_)))
        .cloned()
        .collect()
}

fn kept(title: &str, group: &str) -> Vec<Command> {
    vec![Command::EditBookmark {
        url: page(1),
        title: title.to_string(),
        group: group.to_string(),
    }]
}

fn layers(rig: &Rig) -> Vec<LayerId> {
    rig.ctx.memory(|m| m.layer_ids().collect())
}

/// Opens the popover's group list and says where it dropped down. The
/// list's button is found by pressing down the popover's right half
/// until a popup opens: a press on the name field above it only gives
/// that field the keyboard.
fn open_group_list(rig: &mut Rig) -> Rect {
    let rect = popover(rig);
    let before = layers(rig);
    let mut y = rect.top() + 12.0;
    while !egui::Popup::is_any_open(&rig.ctx) {
        assert!(
            y < rect.bottom() - 36.0,
            "no press down the popover opened the group list"
        );
        click(rig, Pos2::new(rect.right() - 40.0, y));
        y += 6.0;
    }
    let list = layers(rig)
        .into_iter()
        .find(|layer| !before.contains(layer))
        .expect("the group list is a layer of its own");
    rig.ctx
        .memory(|m| m.area_rect(list.id))
        .expect("the group list is drawn")
}

#[test]
fn done_keeps_the_bookmark_with_what_the_fields_say() {
    let mut rig = starred();
    let done = done_button(&rig);
    click(&mut rig, done);
    assert!(!rig.state.has_prompt(), "Done closes the popover");
    assert_eq!(answers(&rig), kept("Page 1", Bookmarks::BAR));
    assert!(rig.browser.bookmarks.contains(&page(1)));
}

#[test]
fn remove_forgets_the_bookmark() {
    let mut rig = starred();
    let remove = remove_button(&rig);
    click(&mut rig, remove);
    assert!(!rig.state.has_prompt(), "Remove closes the popover");
    assert_eq!(answers(&rig), vec![Command::RemoveBookmark(page(1))]);
    assert!(!rig.browser.bookmarks.contains(&page(1)));
}

#[test]
fn enter_in_the_name_keeps_the_bookmark() {
    let mut rig = starred();
    key(&mut rig, Key::Enter);
    assert!(!rig.state.has_prompt(), "Enter closes the popover");
    assert_eq!(answers(&rig), kept("Page 1", Bookmarks::BAR));
}

#[test]
fn escape_keeps_the_bookmark() {
    let mut rig = starred();
    key(&mut rig, Key::Escape);
    assert!(!rig.state.has_prompt(), "Escape closes the popover");
    assert_eq!(answers(&rig), kept("Page 1", Bookmarks::BAR));
    assert!(rig.browser.bookmarks.contains(&page(1)));
}

/// The owner's report (2026-12-01): the browser hung, for good, on a
/// click beside the open popover. The press was judged with egui's
/// input locked, and the judgement asked egui whether a popup was open,
/// which waits for that same lock.
#[test]
fn a_press_outside_the_popover_closes_it_and_keeps_the_bookmark() {
    within_limit(|| {
        let mut rig = starred();
        let rect = popover(&rig);
        let outside = Pos2::new(rect.left() - 60.0, rect.bottom() + 120.0);
        assert!(!rect.contains(outside));
        click(&mut rig, outside);
        assert!(
            !rig.state.has_prompt(),
            "a press outside closes the popover"
        );
        assert_eq!(answers(&rig), kept("Page 1", Bookmarks::BAR));
        assert!(rig.browser.bookmarks.contains(&page(1)));
    });
}

/// The star is outside the popover too. Its press closes the popover and
/// its click asks for it again, for the page that is bookmarked by then.
#[test]
fn a_click_on_the_star_under_the_open_popover_ends_with_the_popover_open() {
    within_limit(|| {
        let mut rig = starred();
        let star = rig.state.star_rect.expect("the star is drawn").center();
        assert!(!popover(&rig).contains(star));
        click(&mut rig, star);
        assert_eq!(answers(&rig), kept("Page 1", Bookmarks::BAR));
        assert!(rig.state.has_prompt(), "the star asked again");
        assert!(rig.browser.bookmarks.contains(&page(1)));
    });
}

/// The group list drops down past the popover's lower edge, so a press
/// on one of its rows is a press outside the popover. It picks the row
/// and closes nothing but the list.
#[test]
fn a_pick_from_the_group_list_is_not_a_press_outside() {
    within_limit(|| {
        let mut rig = starred_among(&["Work", "Play", "Read"]);
        let list = open_group_list(&mut rig);
        let rect = popover(&rig);
        // The list's last row: "New group…".
        let row = Pos2::new(list.center().x, list.bottom() - 14.0);
        assert!(
            !rect.contains(row),
            "the list's last row hangs below the popover: {list:?}, {rect:?}"
        );
        click(&mut rig, row);
        assert!(rig.state.has_prompt(), "the popover stays for the pick");
        assert_eq!(answers(&rig), Vec::new(), "nothing is answered yet");
        let prompt = rig.state.prompt.as_ref().expect("the popover is open");
        assert!(prompt.new_group, "the row under the press was picked");
        assert!(!egui::Popup::is_any_open(&rig.ctx), "the list closed");

        // With no name for the new group, Done keeps the group it had.
        let done = done_button(&rig);
        click(&mut rig, done);
        assert!(!rig.state.has_prompt());
        assert_eq!(answers(&rig), kept("Page 1", Bookmarks::BAR));
    });
}

fn bar_page(n: usize) -> Url {
    Url::parse(&format!("https://bar{n}.example/")).expect("a test address")
}

/// A rig with the bookmarks bar shown and `chips` pages on it, titled
/// "Bar 0" onwards.
fn bar_of(chips: usize) -> Rig {
    let mut rig = Rig::new(2);
    rig.bookmarks_bar = true;
    for n in 0..chips {
        rig.browser.bookmarks.add(
            Bookmarks::BAR,
            vec![Bookmark {
                title: format!("Bar {n}"),
                url: bar_page(n),
            }],
        );
    }
    for _ in 0..5 {
        rig.frame(Vec::new());
    }
    rig
}

/// Where the chip of bar page `n` was drawn in the last frame.
fn chip(rig: &Rig, n: usize) -> Rect {
    rig.ctx
        .read_response(Id::new((
            "bookmark-chip",
            WindowId(1),
            bar_page(n).as_str(),
        )))
        .unwrap_or_else(|| panic!("the chip of bar page {n} is drawn"))
        .rect
}

fn bar_titles(rig: &Rig) -> Vec<String> {
    rig.browser
        .bookmarks
        .bar()
        .expect("the bar's group")
        .bookmarks
        .iter()
        .map(|b| b.title.clone())
        .collect()
}

fn bar_moves(rig: &Rig) -> Vec<Command> {
    rig.answered
        .iter()
        .filter(|c| matches!(c, Command::MoveBookmark { .. }))
        .cloned()
        .collect()
}

#[test]
fn a_chip_dragged_along_the_bar_lands_where_it_is_let_go() {
    let mut rig = bar_of(3);
    let from = chip(&rig, 0).center();
    let to = Pos2::new(chip(&rig, 2).right() - 3.0, from.y);
    rig.press(from);
    rig.drag(from, to);
    assert_eq!(rig.state.bar_drag, Some(0), "the chip is being dragged");
    rig.release(to);
    assert_eq!(rig.state.bar_drag, None);
    assert_eq!(
        bar_moves(&rig),
        vec![Command::MoveBookmark {
            group: Bookmarks::BAR.to_string(),
            from: 0,
            to: 3,
        }]
    );
    assert_eq!(bar_titles(&rig), ["Bar 1", "Bar 2", "Bar 0"]);
}

/// A chip's drag whose release never comes (the window lost the
/// keyboard under it, which ends egui's hold) is over. It must not wait
/// for the next button to go up anywhere and move the bookmark then.
#[test]
fn a_chip_drag_that_lost_its_hold_moves_nothing_at_the_next_click() {
    let mut rig = bar_of(3);
    let from = chip(&rig, 0).center();
    let part_way = Pos2::new(chip(&rig, 1).center().x, from.y);
    rig.press(from);
    rig.drag(from, part_way);
    assert_eq!(rig.state.bar_drag, Some(0), "the chip is being dragged");
    rig.lose_focus();
    rig.regain_focus();
    // A click on the page, far from the bar.
    click(&mut rig, Pos2::new(700.0, 400.0));
    assert_eq!(
        bar_moves(&rig),
        Vec::new(),
        "a click is not that drag's drop"
    );
    assert_eq!(bar_titles(&rig), ["Bar 0", "Bar 1", "Bar 2"]);
    assert_eq!(rig.state.bar_drag, None, "the drag is over");
}

/// The same when the bar goes away under the drag (its shortcut, held
/// with the button down) and comes back.
#[test]
fn a_chip_drag_does_not_outlive_a_hidden_bar() {
    let mut rig = bar_of(3);
    let from = chip(&rig, 0).center();
    let part_way = Pos2::new(chip(&rig, 1).center().x, from.y);
    rig.press(from);
    rig.drag(from, part_way);
    assert_eq!(rig.state.bar_drag, Some(0), "the chip is being dragged");
    rig.bookmarks_bar = false;
    rig.release(part_way);
    rig.bookmarks_bar = true;
    for _ in 0..5 {
        rig.frame(Vec::new());
    }
    click(&mut rig, Pos2::new(700.0, 400.0));
    assert_eq!(
        bar_moves(&rig),
        Vec::new(),
        "a click is not that drag's drop"
    );
    assert_eq!(bar_titles(&rig), ["Bar 0", "Bar 1", "Bar 2"]);
}

/// Escape ends egui's hold with no button going up: the chip goes back,
/// and the button's release afterwards drops nothing.
#[test]
fn escape_calls_a_chip_drag_off() {
    let mut rig = bar_of(3);
    let from = chip(&rig, 0).center();
    let to = Pos2::new(chip(&rig, 2).right() - 3.0, from.y);
    rig.press(from);
    rig.drag(from, to);
    assert_eq!(rig.state.bar_drag, Some(0), "the chip is being dragged");
    key(&mut rig, Key::Escape);
    assert_eq!(rig.state.bar_drag, None, "Escape ends the drag");
    rig.release(to);
    assert_eq!(bar_moves(&rig), Vec::new(), "and its release is no drop");
    assert_eq!(bar_titles(&rig), ["Bar 0", "Bar 1", "Bar 2"]);
}
