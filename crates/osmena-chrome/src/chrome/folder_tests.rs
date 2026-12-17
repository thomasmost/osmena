//! A folder's icon and its body in the strip: the palette of the
//! folder's dialog clicked the way a pointer clicks it, with the rig of
//! `drag_tests`, and the rect an expanded folder's body is given.

use super::drag_tests::Rig;
use super::*;

/// Where `icon`'s cell of the palette was drawn in the last frame.
fn cell(rig: &Rig, icon: FolderIcon) -> Pos2 {
    rig.ctx
        .read_response(folder_icon_id(icon))
        .unwrap_or_else(|| panic!("{icon:?} is in the palette"))
        .rect
        .center()
}

fn click(rig: &mut Rig, at: Pos2) {
    rig.press(at);
    rig.release(at);
}

#[test]
fn a_new_folder_takes_the_icon_picked_and_the_folder_icon_unless_one_is() {
    // Enter with nothing picked: the palette's first icon.
    let mut rig = Rig::new(3);
    rig.run(Command::PromptMoveToFolder(vec![TabId(1)]));
    rig.frame(Vec::new());
    rig.key(Key::Enter);
    assert!(!rig.state.has_prompt());
    assert_eq!(rig.browser.windows[0].folders[0].icon, FolderIcon::Folder);

    // A click on another, then Enter: the keyboard is still the name's.
    rig.run(Command::PromptMoveToFolder(vec![TabId(2)]));
    rig.frame(Vec::new());
    let coffee = cell(&rig, FolderIcon::Coffee);
    click(&mut rig, coffee);
    assert!(rig.state.has_prompt(), "a pick does not answer");
    rig.key(Key::Enter);
    assert!(!rig.state.has_prompt());
    let folders = &rig.browser.windows[0].folders;
    assert_eq!(folders.len(), 2);
    assert_eq!(folders[1].icon, FolderIcon::Coffee);
}

#[test]
fn renaming_a_folder_offers_its_icon_and_changes_it_on_a_pick() {
    let mut rig = Rig::new(3);
    rig.folder(1, &[1, 2], true);
    rig.frame(Vec::new());
    // No pick: the name is answered and the icon left alone.
    rig.run(Command::PromptRenameFolder(FolderId(1)));
    rig.frame(Vec::new());
    let answered = rig.key(Key::Enter);
    assert!(
        !answered
            .iter()
            .any(|c| matches!(c, Command::SetFolderIcon { .. })),
        "{answered:?}"
    );
    rig.run(Command::PromptRenameFolder(FolderId(1)));
    rig.frame(Vec::new());
    let heart = cell(&rig, FolderIcon::Heart);
    click(&mut rig, heart);
    rig.key(Key::Enter);
    let folder = &rig.browser.windows[0].folders[0];
    assert_eq!(folder.icon, FolderIcon::Heart);
    assert_eq!(folder.name, "Reading");
}

#[test]
fn an_expanded_folders_body_reaches_over_and_past_its_tabs() {
    let mut rig = Rig::new(4);
    rig.folder(1, &[2, 3], true);
    rig.frame(Vec::new());
    let (chip, last) = (rig.chip_rect(1), rig.tab_rect(3));
    let mut hugs = Hugs::default();
    hugs.chip(FolderId(1), chip);
    hugs.tab(Some(FolderId(1)), rig.tab_rect(2));
    hugs.tab(Some(FolderId(1)), last);
    // A tab in no folder, and one whose chip is not in the row.
    hugs.tab(None, rig.tab_rect(4));
    hugs.tab(Some(FolderId(9)), rig.tab_rect(4));
    assert_eq!(hugs.0.len(), 1);
    let covered = hugs.0[0].1;
    assert_eq!(
        (covered.left(), covered.right()),
        (chip.left(), last.right())
    );
    // A pixel at least, whatever the scale, and whole pixels.
    for ppp in [1.0, 1.25, 1.5, 2.0, 3.0] {
        let margin = hug_margin(ppp);
        assert!(margin * ppp >= 1.0, "{ppp}");
        assert!(
            (margin * ppp - (margin * ppp).round()).abs() < 1e-4,
            "{ppp}"
        );
        let body = hug_rect(covered, margin);
        assert_eq!(body.left(), chip.left());
        assert_eq!(body.right(), last.right() + margin);
        assert_eq!(body.top(), chip.top() - margin);
        assert_eq!(body.bottom(), chip.bottom());
    }
}

#[test]
fn the_palette_starts_on_the_default_and_every_icon_has_its_own_drawing() {
    assert_eq!(FolderIcon::ALL[0], FolderIcon::default());
    assert_eq!(FolderIcon::ALL.len() % FolderIcon::COLUMNS, 0);
    let drawings: std::collections::HashSet<Icon> = FolderIcon::ALL
        .into_iter()
        .map(icons::folder_icon)
        .collect();
    assert_eq!(drawings.len(), FolderIcon::ALL.len());
}
