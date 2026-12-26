//! The sheets: pictures of the chrome and of its glyphs, for judging
//! them by eye. Nothing here asserts anything; the tests are ignored
//! and write PNGs when asked:
//!
//! ```text
//! cargo test -p osmena-chrome sheet -- --ignored
//! ```
//!
//! They land in `target/sheets` (or `OSMENA_SHEET_DIR`), each at one
//! pixel per point and again magnified, since a glyph of a dozen
//! pixels is judged a pixel at a time.

use std::collections::HashMap;
use std::path::PathBuf;

use egui::{Color32, Pos2, Vec2};
use osmena_core::diagnostics::{DiagnosticsView, Finding, Severity};
use osmena_core::{
    Avatar, Brand, Browser, ChromeColor, EngineInfo, ExtensionSupport, FindState, Folder,
    FolderIcon, FolderId, Keymap, PageTools, Platform, Profile, ProfileForm, Prompt, Settings, Tab,
    TabId, Window, WindowId,
};
use url::Url;

use crate::chrome::{self, ChromeContext, ChromeState};
use crate::diagnostics::{DiagnosticsPanel, Row, Section};
use crate::icons::{self, Icon};
use crate::raster::{self, Picture};

static BRAND: Brand = Brand {
    name: "Osmena",
    binary: "osmena",
    data_dir: "Osmena",
    homepage: "https://home.example/",
    chrome_color: ChromeColor::Shell,
    icon_png: &[],
    version: "0.1.0",
    build: None,
    channel: None,
    updates: None,
    google_client_id: None,
};

fn no_item(_: &Url) -> Option<String> {
    None
}

static ENGINE: EngineInfo = EngineInfo {
    name: "TestEngine",
    version: "0.0",
    data_dir: "engine",
    supports_stop: true,
    find: true,
    downloads: true,
    wheel_line_px: 40.0,
    extensions: Some(ExtensionSupport {
        store_name: "Store",
        store_url: "https://store.example/",
        store_item_id: no_item,
        side_panels: false,
    }),
    page_tools: PageTools::ALL,
    profiles_in_process: false,
    unhandled_keys: false,
    pinch_zoom: false,
};

/// Where the sheets are written.
fn sheet_dir() -> PathBuf {
    match std::env::var_os("OSMENA_SHEET_DIR") {
        Some(dir) => PathBuf::from(dir),
        None => PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/sheets"),
    }
}

/// Write `picture` as `<name>.png` and, magnified, as `<name>@<n>x.png`.
fn save(picture: &Picture, name: &str, magnify: usize) {
    let dir = sheet_dir();
    picture.save_png(&dir.join(format!("{name}.png")));
    if magnify > 1 {
        picture
            .magnified(magnify)
            .save_png(&dir.join(format!("{name}@{magnify}x.png")));
    }
}

/// A browser with one window of three tabs, the second one active.
fn browser(color: ChromeColor, avatar: Avatar) -> Browser {
    let profile = Profile {
        name: "default".to_string(),
        dir: PathBuf::from("profile"),
        engine_dir: PathBuf::from("profile/engine"),
        guest: false,
    };
    let mut settings = Settings::for_brand(&BRAND);
    settings.chrome_color = color;
    settings.profile.avatar = avatar;
    let mut browser = Browser::new(profile, settings);
    let page = |n: u64, address: &str, title: &str| {
        let mut tab = Tab::new(TabId(n), Url::parse(address).expect("a test address"));
        tab.title = title.to_string();
        tab
    };
    let mut window = Window::with_tab(
        WindowId(1),
        page(1, "https://a.example/", "A page with a long enough title"),
    );
    window.tabs.push(page(
        2,
        "https://docs.example/guide/start",
        "Getting started",
    ));
    window.tabs.push(page(3, "https://c.example/", "Third"));
    window.active = TabId(2);
    browser.windows.push(window);
    browser
}

/// The whole chrome of `browser`'s window, `size` points, after
/// `prepare` has put the chrome's state as the picture wants it (a
/// panel open, a bar showing).
fn chrome_picture(
    browser: &Browser,
    size: Vec2,
    pixels_per_point: f32,
    dark: bool,
    prepare: impl FnOnce(&mut ChromeState),
) -> Picture {
    chrome_picture_with(browser, size, pixels_per_point, dark, None, prepare)
}

/// The same, with what the shell would hand the Diagnostics panel.
fn chrome_picture_with(
    browser: &Browser,
    size: Vec2,
    pixels_per_point: f32,
    dark: bool,
    diagnostics: Option<&osmena_core::diagnostics::DiagnosticsView>,
    prepare: impl FnOnce(&mut ChromeState),
) -> Picture {
    let keymap = Keymap::defaults(Platform::Windows);
    let site_icons = HashMap::new();
    let mut state = ChromeState::default();
    prepare(&mut state);
    let ground = if dark {
        Color32::from_gray(30)
    } else {
        Color32::WHITE
    };
    raster::render(pixels_per_point, size, dark, ground, |ui| {
        let context = ChromeContext {
            color: browser.settings.chrome_color,
            brand: &BRAND,
            profile_dir: &browser.profile.name,
            profile_name: "Thomas",
            avatar: browser.settings.profile.avatar,
            engine: &ENGINE,
            engine_error: None,
            notice: None,
            frameless: true,
            maximized: false,
            pinned: &[],
            history: &browser.history,
            update: &browser.update,
            bookmarks: &browser.bookmarks,
            show_bookmarks_bar: false,
            site_icons: &site_icons,
            page_zoom: browser.settings.page_zoom,
            tab_sleep: osmena_core::TabSleep::default(),
            downloads: &browser.downloads,
            restore_offer: false,
            default_browser_offer: false,
            launch: &browser.launch,
            launch_settings: &browser.settings.launch,
            search: &browser.settings.search,
            diagnostics,
        };
        let _ = chrome::draw(ui, &browser.windows[0], &context, &mut state, &keymap);
    })
}

#[test]
#[ignore = "writes pictures of the Memory saved chip to target/sheets"]
fn sheet_of_the_memory_chip() {
    let mut browser = browser(ChromeColor::Shell, Avatar::Whale);
    // The tab on show (the second of three) slept and was woken.
    browser.windows[0].tabs[1].slept = true;
    // And a tab still asleep beside it, drawn faint.
    browser.windows[0].tabs[2].deferred = true;
    browser.windows[0].tabs[2].slept = true;
    for dark in [false, true] {
        let theme = if dark { "dark" } else { "light" };
        let picture = chrome_picture(&browser, Vec2::new(760.0, 120.0), 1.0, dark, |_| {});
        save(&picture, &format!("memory-chip-{theme}"), 4);
    }
}

#[test]
#[ignore = "writes pictures of the error page to target/sheets"]
fn sheet_of_the_error_page() {
    use osmena_core::{LoadFailure, LoadFailureKind};
    let long = format!(
        "https://{}.example/{}",
        "a-long-name".repeat(5),
        "path/".repeat(30)
    );
    for (tag, address, kind, detail, width) in [
        (
            "name",
            "https://gjallar.on/",
            LoadFailureKind::NameNotFound,
            "ERR_NAME_NOT_RESOLVED",
            900.0,
        ),
        (
            "long",
            long.as_str(),
            LoadFailureKind::NameNotFound,
            "ERR_NAME_NOT_RESOLVED",
            320.0,
        ),
        (
            "insecure",
            "https://a.example/",
            LoadFailureKind::Insecure,
            "ERR_CERT_DATE_INVALID",
            900.0,
        ),
        (
            "other",
            "https://a.example/",
            LoadFailureKind::Other,
            "ERR_EMPTY_RESPONSE",
            900.0,
        ),
    ] {
        let failure = LoadFailure {
            url: Url::parse(address).expect("a test address"),
            kind,
            detail: detail.to_string(),
        };
        for dark in [false, true] {
            let theme = if dark { "dark" } else { "light" };
            let size = Vec2::new(width, 420.0);
            let picture = raster::render(2.0, size, dark, Color32::WHITE, |ui| {
                let rect = egui::Rect::from_min_size(Pos2::ZERO, size);
                let _ = chrome::draw_load_failure(ui, rect, TabId(1), &failure);
            });
            save(&picture, &format!("error-page-{tag}-{theme}"), 1);
        }
    }
}

#[test]
#[ignore = "writes pictures of the chrome to target/sheets"]
fn sheet_of_the_chrome() {
    for (color, avatar, tag) in [
        (ChromeColor::Shell, Avatar::Whale, "shell"),
        (ChromeColor::Slate, Avatar::Initial, "slate"),
    ] {
        let browser = browser(color, avatar);
        for dark in [false, true] {
            let theme = if dark { "dark" } else { "light" };
            let picture = chrome_picture(&browser, Vec2::new(760.0, 120.0), 1.0, dark, |_| {});
            save(&picture, &format!("chrome-{tag}-{theme}"), 4);
        }
        let picture = chrome_picture(&browser, Vec2::new(760.0, 120.0), 2.0, false, |_| {});
        save(&picture, &format!("chrome-{tag}-light-2x"), 1);
    }
}

/// Every glyph of the icon font in a row, at its natural size, on a
/// light and a dark ground.
fn icons_picture(pixels_per_point: f32) -> Picture {
    let pitch = 28.0;
    let width = pitch * Icon::ALL.len() as f32;
    raster::render(
        pixels_per_point,
        Vec2::new(width, 2.0 * pitch),
        false,
        Color32::from_rgb(250, 247, 243),
        |ui| {
            let painter = ui.painter();
            painter.rect_filled(
                egui::Rect::from_min_size(Pos2::new(0.0, pitch), Vec2::new(width, pitch)),
                0.0,
                Color32::from_gray(38),
            );
            for (index, icon) in Icon::ALL.into_iter().enumerate() {
                let x = pitch * (index as f32 + 0.5);
                icons::paint(
                    painter,
                    icon,
                    Pos2::new(x, pitch * 0.5),
                    icons::SIZE,
                    Color32::from_gray(40),
                );
                icons::paint(
                    painter,
                    icon,
                    Pos2::new(x, pitch * 1.5),
                    icons::SIZE,
                    Color32::from_gray(230),
                );
            }
        },
    )
}

#[test]
#[ignore = "writes pictures of the icons to target/sheets"]
fn sheet_of_the_icons() {
    save(&icons_picture(1.0), "icons", 8);
    for (scale, tag) in [(1.25, "125"), (1.5, "150"), (2.0, "200")] {
        save(&icons_picture(scale), &format!("icons-{tag}"), 4);
    }
}

#[test]
#[ignore = "writes pictures of the Launch Panel to target/sheets"]
fn sheet_of_the_launch_panel() {
    let browser = browser(ChromeColor::Shell, Avatar::Whale);
    for dark in [false, true] {
        let theme = if dark { "dark" } else { "light" };
        let picture = chrome_picture(&browser, Vec2::new(1100.0, 640.0), 1.0, dark, |state| {
            state.open_launcher()
        });
        save(&picture, &format!("launch-{theme}"), 1);
    }
}

/// The panel opened and past its entrance: the state `chrome::draw` leaves
/// after the panel's first frame.
fn opened(state: &mut ChromeState) {
    state.open_diagnostics();
    if let Some(panel) = state.diagnostics.as_mut() {
        panel.fresh = false;
    }
}

#[test]
#[ignore = "writes pictures of the Diagnostics panel to target/sheets"]
fn sheet_of_the_diagnostics_panel() {
    let browser = browser(ChromeColor::Shell, Avatar::Whale);
    let mut view = crate::diagnostics::sample_view();
    if let Some(snapshot) = view.snapshot.as_mut() {
        snapshot.profiles[0].name = browser.profile.name.clone();
    }
    for dark in [false, true] {
        let theme = if dark { "dark" } else { "light" };
        let picture = chrome_picture_with(
            &browser,
            Vec2::new(1100.0, 760.0),
            1.0,
            dark,
            Some(&view),
            opened,
        );
        save(&picture, &format!("diagnostics-{theme}"), 1);
    }
    // What the panel says when nothing can be saved.
    view.cannot_save = Some("the folder could not be made".to_string());
    let picture = chrome_picture_with(
        &browser,
        Vec2::new(1100.0, 760.0),
        1.0,
        false,
        Some(&view),
        opened,
    );
    save(&picture, "diagnostics-cannot-save", 1);
    // The focused pictures below show the sample as the panel would, with no
    // notice about saving.
    let view = sample_for(&browser, None);
    // The focus on the longest finding: its whole text is in the detail
    // block under the list, and the focused row is the error's selection.
    let finding = crate::diagnostics::longest_finding();
    for dark in [false, true] {
        let theme = if dark { "dark" } else { "light" };
        let focus = row_index(
            &browser,
            &view,
            |row| matches!(row, Row::Finding { title, .. } if *title == finding.title),
        );
        let picture = chrome_picture_with(
            &browser,
            Vec2::new(1100.0, 760.0),
            1.0,
            dark,
            Some(&view),
            opened_at(focus),
        );
        save(&picture, &format!("diagnostics-focus-{theme}"), 1);
    }
    // A finding whose title quotes a page's title of a few hundred characters
    // and whose detail runs to many lines: the owner stays whole under the
    // detail's ellipsis.
    let long = very_long_finding();
    let long_view = sample_for(&browser, Some(long.clone()));
    let focus = row_index(
        &browser,
        &long_view,
        |row| matches!(row, Row::Finding { title, .. } if *title == long.title),
    );
    let picture = chrome_picture_with(
        &browser,
        Vec2::new(1100.0, 760.0),
        1.0,
        false,
        Some(&long_view),
        opened_at(focus),
    );
    save(&picture, "diagnostics-focus-very-long", 1);
    // The focus in the middle of the list, a fact of the window's input, in
    // both modes.
    for dark in [false, true] {
        let theme = if dark { "dark" } else { "light" };
        let focus = row_index(
            &browser,
            &view,
            |row| matches!(row, Row::Line { label, .. } if label.as_str() == "Capture"),
        );
        let picture = chrome_picture_with(
            &browser,
            Vec2::new(1100.0, 760.0),
            1.0,
            dark,
            Some(&view),
            opened_at(focus),
        );
        save(&picture, &format!("diagnostics-focus-middle-{theme}"), 1);
    }
    // The last row of the list, at the list's foot.
    let last = crate::diagnostics::rows(
        Some(&view),
        &browser.profile.name,
        WindowId(1),
        &DiagnosticsPanel::new().open,
    )
    .len()
        - 1;
    let picture = chrome_picture_with(
        &browser,
        Vec2::new(1100.0, 760.0),
        1.0,
        false,
        Some(&view),
        opened_at(last),
    );
    save(&picture, "diagnostics-focus-last-light", 1);
    // A heading in the dark, focused: what Enter does on it.
    let focus = row_index(&browser, &view, |row| {
        matches!(
            row,
            Row::Heading {
                section: Section::PointerTest,
                ..
            }
        )
    });
    let picture = chrome_picture_with(
        &browser,
        Vec2::new(1100.0, 760.0),
        1.0,
        true,
        Some(&view),
        opened_at(focus),
    );
    save(&picture, "diagnostics-focus-heading-dark", 1);
    // The reference finding, focused, in the windows the block and the list
    // are sized for: its owner and head, the list's rows, the hint.
    let reference = Finding {
        severity: Severity::Warning,
        title: crate::diagnostics::REFERENCE_TITLE.into(),
        detail: crate::diagnostics::REFERENCE_DETAIL.into(),
        owner: crate::diagnostics::ENGINE_OWNER,
    };
    let view = sample_for(&browser, Some(reference));
    for (width, height) in [
        (700.0, 760.0),
        (600.0, 760.0),
        (400.0, 760.0),
        (400.0, 300.0),
    ] {
        for dark in [false, true] {
            let theme = if dark { "dark" } else { "light" };
            let focus = row_index(
                &browser,
                &view,
                |row| matches!(row, Row::Finding { title, .. } if title == crate::diagnostics::REFERENCE_TITLE),
            );
            let picture = chrome_picture_with(
                &browser,
                Vec2::new(width, height),
                1.0,
                dark,
                Some(&view),
                opened_at(focus),
            );
            save(
                &picture,
                &format!("diagnostics-reference-{width:.0}x{height:.0}-{theme}"),
                1,
            );
        }
    }
}

/// The sample view with the browser's profile named, and optionally one more
/// finding at its top.
fn sample_for(browser: &Browser, extra: Option<Finding>) -> DiagnosticsView {
    let mut view = crate::diagnostics::sample_view();
    if let Some(snapshot) = view.snapshot.as_mut() {
        snapshot.profiles[0].name = browser.profile.name.clone();
    }
    if let Some(finding) = extra {
        view.findings.insert(0, finding);
    }
    view
}

/// A finding whose title quotes a page's title of a few hundred characters,
/// and whose detail runs to many lines. The words are invented.
fn very_long_finding() -> Finding {
    let page = "Notes from the planning round, with every draft attached for review by the whole team, the guests and the people who joined late, and the comments left on each of them";
    Finding {
        severity: Severity::Warning,
        title: format!("Window 1 of profile \"default\": its page is titled \"{page}\""),
        detail:
            "The quoted title is above in full, and nothing of it is cut from the title itself. "
                .repeat(12),
        owner: "crates/osmena-chrome/src/diagnostics.rs",
    }
}

/// The index of the first row of the panel over `view` that `matches` names,
/// with the sections open as the panel opens them.
fn row_index(browser: &Browser, view: &DiagnosticsView, matches: impl Fn(&Row) -> bool) -> usize {
    crate::diagnostics::rows(
        Some(view),
        &browser.profile.name,
        WindowId(1),
        &DiagnosticsPanel::new().open,
    )
    .iter()
    .position(matches)
    .expect("a row of that kind")
}

/// The panel opened and past its entrance, its focus on row `index`.
fn opened_at(index: usize) -> impl FnOnce(&mut ChromeState) {
    move |state| {
        opened(state);
        if let Some(panel) = state.diagnostics.as_mut() {
            panel.focus = index;
        }
    }
}

/// Every avatar on its disc at the three sizes the chrome draws it
/// (the toolbar's, the dialog's choice, the dialog's preview), on a
/// pale and a deep swatch.
fn avatars_picture(pixels_per_point: f32) -> Picture {
    let columns = 6;
    let cell = Vec2::new(210.0, 64.0);
    let rows = Avatar::ALL.len().div_ceil(columns);
    raster::render(
        pixels_per_point,
        Vec2::new(cell.x * columns as f32, cell.y * rows as f32),
        false,
        Color32::from_rgb(250, 247, 243),
        |ui| {
            for (index, avatar) in Avatar::ALL.into_iter().enumerate() {
                let corner = Pos2::new(
                    cell.x * (index % columns) as f32,
                    cell.y * (index / columns) as f32,
                );
                let mut x = corner.x + 14.0;
                for color in [ChromeColor::Shell, ChromeColor::Ocean] {
                    for radius in [10.0, 16.0] {
                        x += radius;
                        let center = Pos2::new(x, corner.y + 20.0);
                        chrome::paint_avatar(ui, center, radius, color, avatar, "Thomas");
                        x += radius + 4.0;
                    }
                }
                let center = Pos2::new(x + 28.0, corner.y + 32.0);
                chrome::paint_avatar(ui, center, 28.0, ChromeColor::Shell, avatar, "Thomas");
            }
        },
    )
}

#[test]
#[ignore = "writes pictures of the avatars to target/sheets"]
fn sheet_of_the_avatars() {
    save(&avatars_picture(1.0), "avatars", 1);
    save(&avatars_picture(1.5), "avatars-150", 1);
    save(&avatars_picture(2.0), "avatars-200", 1);
}

#[test]
#[ignore = "writes pictures of the profile dialog to target/sheets"]
fn sheet_of_the_profile_dialog() {
    // One picture per tab of avatars: the dialog opens on the tab of
    // the avatar it is given.
    for (avatar, tag) in [
        (Avatar::Whale, "sea"),
        (Avatar::Wink, "emoji"),
        (Avatar::Rocket, "assorted"),
    ] {
        let browser = browser(ChromeColor::Shell, avatar);
        let picture = chrome_picture(&browser, Vec2::new(900.0, 760.0), 1.0, false, |state| {
            state.open_prompt(Prompt::Profile {
                form: ProfileForm {
                    name: "Thomas".to_string(),
                    color: ChromeColor::Shell,
                    avatar,
                    share_bookmarks: false,
                    copy_extensions: false,
                },
                new: false,
                deletable: false,
            });
        });
        save(&picture, &format!("profile-{tag}"), 1);
    }
}

/// A window whose second and third tabs are a folder with `icon`,
/// expanded or not, the third tab its active one.
fn browser_with_folder(expanded: bool, icon: FolderIcon) -> Browser {
    let mut browser = browser(ChromeColor::Shell, Avatar::Whale);
    let window = &mut browser.windows[0];
    window.folders.push(Folder {
        id: FolderId(1),
        name: "Reading".to_string(),
        expanded,
        icon,
    });
    window.tabs[1].folder = Some(FolderId(1));
    window.tabs[2].folder = Some(FolderId(1));
    browser
}

#[test]
#[ignore = "writes pictures of a folder in the strip to target/sheets"]
fn sheet_of_a_folder() {
    for (expanded, tag) in [(true, "expanded"), (false, "collapsed")] {
        let mut browser = browser_with_folder(expanded, FolderIcon::Book);
        for dark in [false, true] {
            let theme = if dark { "dark" } else { "light" };
            let picture = chrome_picture(&browser, Vec2::new(760.0, 120.0), 1.0, dark, |_| {});
            save(&picture, &format!("folder-{tag}-{theme}"), 4);
        }
        let picture = chrome_picture(&browser, Vec2::new(760.0, 120.0), 2.0, false, |_| {});
        save(&picture, &format!("folder-{tag}-light-2x"), 2);
        // And with a tab outside the folder as the active one.
        let first = browser.windows[0].tabs[0].id;
        browser.windows[0].active = first;
        browser.windows[0].selected = vec![first];
        let picture = chrome_picture(&browser, Vec2::new(760.0, 120.0), 1.0, false, |_| {});
        save(&picture, &format!("folder-{tag}-behind"), 4);
    }
}

#[test]
#[ignore = "writes pictures of the folder dialog to target/sheets"]
fn sheet_of_the_folder_dialog() {
    let browser = browser_with_folder(true, FolderIcon::Book);
    for dark in [false, true] {
        let theme = if dark { "dark" } else { "light" };
        let picture = chrome_picture(&browser, Vec2::new(760.0, 420.0), 1.0, dark, |state| {
            state.open_prompt(Prompt::MoveToFolder {
                tabs: vec![TabId(1)],
                suggested: "Folder A".to_string(),
                folders: vec![(FolderId(1), "Reading".to_string())],
            });
        });
        save(&picture, &format!("folder-dialog-new-{theme}"), 2);
    }
    let picture = chrome_picture(&browser, Vec2::new(760.0, 420.0), 1.0, false, |state| {
        state.open_prompt(Prompt::RenameFolder {
            folder: FolderId(1),
            name: "Reading".to_string(),
            icon: FolderIcon::Book,
        });
    });
    save(&picture, "folder-dialog-rename", 2);
}

#[test]
#[ignore = "writes pictures of the find bar to target/sheets"]
fn sheet_of_the_find_bar() {
    let mut browser = browser(ChromeColor::Shell, Avatar::Whale);
    browser.windows[0].find = Some(FindState {
        text: "needle".to_string(),
        match_case: false,
        current: 2,
        total: 7,
    });
    for dark in [false, true] {
        let theme = if dark { "dark" } else { "light" };
        let picture = chrome_picture(&browser, Vec2::new(760.0, 140.0), 1.0, dark, |_| {});
        save(&picture, &format!("find-{theme}"), 4);
    }
}
