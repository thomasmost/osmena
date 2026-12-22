//! The contract between a browser engine and the osmena shell.
//!
//! An engine crate (Paladin's Servo glue, Nautilus's CEF glue) implements
//! [`Engine`], [`TabHost`], and [`Surface`]; `osmena-shell` drives them
//! and never sees the engine's own types. Everything that crosses the
//! boundary is expressed in `osmena-core`'s terms: core ids,
//! [`EngineEvent`]s, and [`EngineInput`]. This crate holds only the
//! traits, the two shared error and wake types, and the page-paint
//! handoff; with the `glutin` feature it also provides a [`Surface`]
//! implementation for engines that do not bring a GL context of their own.
//!
//! [`EngineEvent`]: osmena_core::EngineEvent
//! [`EngineInput`]: osmena_core::EngineInput

use std::fmt;
use std::sync::Arc;

use osmena_core::diagnostics::Fact;
use osmena_core::extension::{ExtensionReply, SidePanel};
use osmena_core::{
    Browser, EngineEvent, EngineInput, ExtensionSource, Folder, FolderId, LoadState, PageCommand,
    PendingTab, TabId, WindowId,
};
use raw_window_handle::{DisplayHandle, WindowHandle};
use url::Url;

pub use dpi::PhysicalSize;
// An engine that paints with `PagePaint::Blit` is handed this crate's GL
// context type, and must build against the same `glow`.
pub use glow;
pub use keyboard_types;
pub use raw_window_handle;

#[cfg(feature = "glutin")]
mod glutin;
#[cfg(feature = "glutin")]
pub use crate::glutin::GlutinSurface;

pub use osmena_core::BlockedSites;
pub use osmena_core::DownloadPolicy;

/// Wakes the application's event loop from any thread. An engine calls
/// this when it has work for the main thread; the shell then calls
/// [`Engine::spin`].
pub trait Waker: Send + Sync + 'static {
    fn wake(&self);
}

/// An error from the engine, in words meant for the user.
#[derive(Debug)]
pub struct EngineError(pub String);

impl fmt::Display for EngineError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for EngineError {}

/// The GL context and surface of one native window. The shell's egui
/// paints the chrome through it; an engine that renders with GL (Servo)
/// provides its own so the tabs share the context, and one that paints
/// into memory (CEF) uses [`GlutinSurface`].
pub trait Surface {
    fn make_current(&self) -> Result<(), EngineError>;
    /// Call on every window resize, in physical pixels, never zero.
    fn resize(&self, size: PhysicalSize<u32>);
    /// The glow handle egui renders through.
    fn gl(&self) -> Arc<glow::Context>;
    /// Make current, unless it already is, and bind the window's framebuffer
    /// before egui paints.
    fn begin_frame(&self);
    /// Swap buffers.
    fn present(&self);
}

/// A target rectangle for a blit, in GL window coordinates (origin at
/// the bottom left, physical pixels).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BlitRect {
    pub x: i32,
    pub y_from_bottom: i32,
    pub width: i32,
    pub height: i32,
}

/// Copies a tab's offscreen framebuffer into the window.
pub type BlitFn = Box<dyn Fn(&glow::Context, BlitRect) + Send + Sync>;

/// A rectangle on the screen, in physical pixels from the primary
/// monitor's top-left: where a toolbar button is, for the popup an engine
/// opens below it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ScreenRect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

/// A rectangle of pixels in a frame, from its top left.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PixelRect {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

/// A tab's latest pixels, BGRA8 with straight alpha, row-major from the
/// top left, tightly packed.
#[derive(Clone, Copy, Debug)]
pub struct FrameRef<'a> {
    pub width: u32,
    pub height: u32,
    pub bgra: &'a [u8],
    /// True if the pixels changed since the last time they were handed
    /// out, so the shell can skip the upload otherwise.
    pub fresh: bool,
    /// The parts that changed since the last time the frame was handed
    /// out, when the engine knows them, so the shell uploads only those;
    /// empty means all of it. Read only when `fresh`.
    pub dirty: &'a [PixelRect],
}

/// How a tab's content reaches the window, handed to the shell by
/// [`TabHost::paint_page`] once per frame.
pub enum PagePaint<'a> {
    /// The engine painted the tab into GL itself; the shell calls the
    /// function from egui's paint pass to blit it under the toolbar.
    Blit(BlitFn),
    /// The engine paints into memory; the shell uploads the frame to a
    /// texture and draws it under the toolbar.
    Frame(FrameRef<'a>),
}

/// One window's strip as an engine that runs extensions needs it: the
/// tabs in strip order, the folders, and the side panel the window shows
/// now. Read-only; the engine changes the model only through
/// [`EngineEvent`]s. Handed out by [`Engine::strip_changed`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WindowStrip<'a> {
    pub window: WindowId,
    /// This is the browser window with the keyboard focus. False for
    /// every window while none has it.
    pub focused: bool,
    /// The tabs, in strip order.
    pub tabs: &'a [StripTab<'a>],
    /// The window's folders, in the order they were made.
    pub folders: &'a [Folder],
    /// The panel the window shows: the active tab's, else the window's.
    pub shown_panel: Option<&'a SidePanel>,
}

/// One tab of a [`WindowStrip`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StripTab<'a> {
    pub id: TabId,
    pub url: &'a Url,
    /// The page's title as reported; empty until it has one.
    pub title: &'a str,
    pub active: bool,
    /// The folder the tab is in, when the window has that folder.
    pub folder: Option<FolderId>,
    pub load: LoadState,
    /// A restored tab the engine has not been asked for yet: it has an
    /// address and a title but no engine tab until it is first shown.
    pub deferred: bool,
}

/// Every window's strip, owned: what [`Engine::strip_changed`] hands out
/// borrowed. The shell builds one after each turn of the event loop and
/// sends it only when it differs from the last one sent; an engine may
/// keep one to compare the next against.
#[derive(Clone, Debug, PartialEq)]
pub struct StripSnapshot {
    /// The windows, in the model's order.
    pub windows: Vec<WindowSnapshot>,
}

/// One window of a [`StripSnapshot`]; [`WindowStrip`] is the same, lent.
#[derive(Clone, Debug, PartialEq)]
pub struct WindowSnapshot {
    pub window: WindowId,
    pub focused: bool,
    pub tabs: Vec<TabSnapshot>,
    pub folders: Vec<Folder>,
    pub shown_panel: Option<SidePanel>,
}

/// One tab of a [`WindowSnapshot`]; [`StripTab`] is the same, lent.
#[derive(Clone, Debug, PartialEq)]
pub struct TabSnapshot {
    pub id: TabId,
    pub url: Url,
    pub title: String,
    pub active: bool,
    pub folder: Option<FolderId>,
    pub load: LoadState,
    pub deferred: bool,
}

impl StripSnapshot {
    /// The strips of `browser`'s windows as they are now. `focused` is
    /// the browser window with the keyboard focus, if one has it.
    pub fn of(browser: &Browser, focused: Option<WindowId>) -> StripSnapshot {
        let windows = browser
            .windows
            .iter()
            .map(|window| WindowSnapshot {
                window: window.id,
                focused: focused == Some(window.id),
                tabs: window
                    .tabs
                    .iter()
                    .map(|tab| TabSnapshot {
                        id: tab.id,
                        url: tab.url.clone(),
                        title: tab.title.clone(),
                        active: tab.id == window.active,
                        // As the strip draws it: a folder the window does
                        // not hold is no folder.
                        folder: tab.folder.filter(|id| window.folder(*id).is_some()),
                        load: tab.load,
                        deferred: tab.deferred,
                    })
                    .collect(),
                folders: window.folders.clone(),
                shown_panel: window.shown_panel().cloned(),
            })
            .collect();
        StripSnapshot { windows }
    }

    /// Lend the snapshot as the slices [`Engine::strip_changed`] takes.
    pub fn lend<R>(&self, f: impl FnOnce(&[WindowStrip<'_>]) -> R) -> R {
        let tabs: Vec<Vec<StripTab<'_>>> = self
            .windows
            .iter()
            .map(|window| {
                window
                    .tabs
                    .iter()
                    .map(|tab| StripTab {
                        id: tab.id,
                        url: &tab.url,
                        title: &tab.title,
                        active: tab.active,
                        folder: tab.folder,
                        load: tab.load,
                        deferred: tab.deferred,
                    })
                    .collect()
            })
            .collect();
        let windows: Vec<WindowStrip<'_>> = self
            .windows
            .iter()
            .zip(&tabs)
            .map(|(window, tabs)| WindowStrip {
                window: window.window,
                focused: window.focused,
                tabs,
                folders: &window.folders,
                shown_panel: window.shown_panel.as_ref(),
            })
            .collect();
        f(&windows)
    }
}

/// The engine side of one browser window: its tabs and, for an engine
/// with side panels, the panels' views. Positions in [`EngineInput`] are
/// physical pixels from the top left of the page area, or of the view's
/// own rectangle for a panel's view.
///
/// A side panel's view is addressed by a [`TabId`] the model allocates,
/// in no strip. It is made by [`TabHost::create_view`] and from then
/// until [`TabHost::close_view`] answers [`TabHost::has_tab`],
/// [`TabHost::resize_content`], [`TabHost::paint_page`],
/// [`TabHost::input`], [`TabHost::set_focused`], [`TabHost::show`] and
/// [`TabHost::hide`] under that id exactly as a tab does, with a size of
/// its own. Only engines whose `ExtensionSupport::side_panels` is true
/// ever see one.
pub trait TabHost {
    /// Create a visible tab loading `url`.
    fn create_tab(&mut self, tab: TabId, url: Url);
    /// Take over a tab that page content opened (an
    /// `EngineEvent::NewTabRequested`). Returns false if the engine no
    /// longer holds it.
    fn adopt_tab(&mut self, pending: PendingTab, tab: TabId) -> bool;
    /// Close the tab. A download started from it goes on: an engine whose
    /// downloads end with the page's browser keeps that browser, out of
    /// sight, until they have ended.
    fn close_tab(&mut self, tab: TabId);
    fn has_tab(&self, tab: TabId) -> bool;
    fn navigate(&self, tab: TabId, url: Url);
    fn back(&self, tab: TabId);
    fn forward(&self, tab: TabId);
    fn reload(&self, tab: TabId);
    /// Stop the load in progress. Engines whose `EngineInfo::supports_stop`
    /// is false may do nothing.
    fn stop(&self, tab: TabId);
    /// The tab is the window's visible tab: paint it.
    fn show(&self, tab: TabId);
    /// The tab is behind another: stop painting it.
    fn hide(&self, tab: TabId);
    /// `tab` is its window's active tab and the window can no longer be
    /// seen (`covered`: fully covered by other windows, or minimised), or
    /// can be seen again. Covered, the tab should stop painting as a hidden
    /// one does, but it is still the tab its window shows: an engine that
    /// lets go of a hidden tab's pixels keeps this one's, so the window
    /// comes back with its page. A tab that is covered and then put behind
    /// another receives an ordinary `hide`. `set_covered(tab, false)` can
    /// come for a tab switched to while the window was covered, which never
    /// received `set_covered(tab, true)`: it is shown as `show` shows it.
    /// Default: `hide` when covered, `show` when not.
    fn set_covered(&self, tab: TabId, covered: bool) {
        if covered {
            self.hide(tab);
        } else {
            self.show(tab);
        }
    }
    fn set_focused(&self, tab: TabId, focused: bool);
    /// The page area changed size (physical pixels). Called every frame
    /// before [`TabHost::paint_page`]; the host ignores an unchanged size.
    fn resize_content(&self, tab: TabId, size: PhysicalSize<u32>);
    /// Where the page area sits on screen, in logical pixels, for engines
    /// that place menus and widgets themselves. Default: ignored.
    fn set_content_origin(&self, _x: i32, _y: i32) {}
    fn set_hidpi(&self, scale: f32);
    fn input(&self, tab: TabId, input: EngineInput);
    /// Hand the shell the tab's content for this frame, if there is any
    /// yet. Called with the window's GL context current, from inside the
    /// shell's UI pass, after [`TabHost::resize_content`].
    fn paint_page(&self, tab: TabId, sink: &mut dyn FnMut(PagePaint<'_>));
    /// Open the popup of `extension`'s toolbar action, for `tab`, below
    /// `anchor` (the button, in physical screen pixels). An engine without
    /// extensions ignores it. Default: nothing.
    fn open_extension_action(&self, _tab: TabId, _extension: &str, _anchor: ScreenRect) {}
    /// Close the extension popup open over this window, if any: the user
    /// clicked back into the window, or moved or resized it. Default:
    /// nothing.
    fn close_extension_popups(&self) {}
    /// Let go of every hold the engine keeps on `view`'s pointer and
    /// keys: buttons it believes down, a drag, files hovering, a menu
    /// point, a pause of other views. The user asked for it ("Reset
    /// input") because input is stuck, so it must not assume its own
    /// state is coherent. Default: nothing.
    fn reset_input(&self, _view: TabId) {}
    /// Answer `EngineEvent::TabUnresponsive`: go on waiting for
    /// `view`'s page (the engine reports again if it still does not
    /// answer), or end its process when `stop` (the engine then
    /// reports `TabCrashed`). An engine that reports no unresponsive
    /// pages never receives it. Default: nothing.
    fn end_unresponsive(&self, _view: TabId, _stop: bool) {}
    /// Do `command` to `tab`'s page, where the user opened its context
    /// menu (the engine reported `EngineEvent::ContextMenuRequested` and
    /// remembers the point). An engine advertises what it can do in
    /// `EngineInfo::page_tools`; the editing commands are expected of
    /// every engine. Default: nothing.
    fn page_command(&self, _tab: TabId, _command: PageCommand) {}
    /// The context menu of `tab`'s page closed, after any command it
    /// produced: let go of what was held for it. Default: nothing.
    fn context_menu_closed(&self, _tab: TabId) {}
    /// Answer the request for the microphone or the camera that the
    /// engine reported as `EngineEvent::MediaAccessRequested` with this
    /// `request` id: let `tab`'s page have all it asked for, or refuse.
    /// An id the engine no longer holds (the tab navigated away) is
    /// ignored. An engine that reports no such requests never receives
    /// it. Default: nothing.
    fn answer_media_access(&self, _tab: TabId, _request: u64, _allow: bool) {}
    /// Say whether `tab`, a live tab the user is not looking at, may be
    /// put to sleep: closed, to be loaded again when shown. The engine
    /// answers with `EngineEvent::SleepAnswer`, at once or later (it may
    /// have to ask the page): `May`, or `Refused` when something would be
    /// lost that the model cannot see, such as open developer tools, sound
    /// playing, edited form fields or a download under way. Each ask is
    /// answered at most once: exactly once, unless the tab is closed
    /// meanwhile or the same tab is asked again before the answer, when
    /// only the later ask is answered; an engine never answers twice for
    /// one ask. On `May` the shell closes the tab through `close_tab`,
    /// which must report no `TabClosed`. An engine that does not implement
    /// this never has a tab put to sleep. Default: nothing.
    fn ask_sleep(&self, _tab: TabId) {}
    /// Search `tab`'s page for `text`: afresh from the top, or on to the
    /// next match (`find_next`) `forward` or back, wrapping. The engine
    /// highlights the matches, scrolls the active one into view, and
    /// reports `EngineEvent::FindResult`s. Only engines whose
    /// `EngineInfo::find` is true receive it. Default: nothing.
    fn find(&self, _tab: TabId, _text: &str, _forward: bool, _match_case: bool, _find_next: bool) {}
    /// End the search in `tab`: drop the highlights, and the selection of
    /// the active match too when `clear_selection`. Default: nothing.
    fn stop_finding(&self, _tab: TabId, _clear_selection: bool) {}
    /// Zoom `tab`'s page to `percent` (100 is the page's own size). The
    /// model keeps the level per site and asks again after every
    /// navigation to another site. Default: nothing.
    fn set_zoom(&self, _tab: TabId, _percent: u16) {}
    /// Download `url` from `tab`'s page (a retry of a failed download).
    /// Default: nothing.
    fn start_download(&self, _tab: TabId, _url: Url) {}
    /// Replace the tab's current history entry with `about:blank`, so
    /// Back from there goes to the page before it: the page it shows
    /// has just been blocked, and the chrome paints the block page over
    /// the blank one. The default navigates instead, which adds an
    /// entry; an engine that can replace should. With the default, Back
    /// from the pushed blank returns to the blocked entry, so Back from
    /// a tab blocked in place stays on the block page.
    fn replace_with_blank(&self, tab: TabId) {
        self.navigate(tab, osmena_core::about_blank());
    }
    /// Run `extension`'s keyboard command `name` (its
    /// `commands.onCommand` listeners), for `tab`, the window's active
    /// tab. The chord was not in the keymap; the model checked that the
    /// extension is enabled and declares the command. Default: nothing.
    fn extension_command(&mut self, _tab: TabId, _extension: &str, _name: &str) {}
    /// Create the view of a side panel under `view`, showing `page` (the
    /// engine's own address for it, as it gave it in
    /// `ExtensionRequest::OpenSidePanel`) of `extension`. The view starts
    /// hidden and without focus; the shell sizes it, places it and calls
    /// [`TabHost::show`] in the first frame that draws it. A view that
    /// ends on its own reports `EngineEvent::TabClosed` or `TabCrashed`
    /// with this id. Default: nothing.
    fn create_view(&mut self, _view: TabId, _extension: &str, _page: &str) {}
    /// Close a view made by [`TabHost::create_view`]: its panel is shown
    /// nowhere any more. [`TabHost::has_tab`] is false for it afterwards.
    /// Default: nothing.
    fn close_view(&mut self, _view: TabId) {}
    /// Where `view`'s rectangle sits on screen, in logical pixels, as
    /// [`TabHost::set_content_origin`] says it for the page area. Sent
    /// after every frame that draws the view and when the window moves.
    /// Default: ignored.
    fn set_view_origin(&mut self, _view: TabId, _x: i32, _y: i32) {}
    /// What the engine holds for `view` that bears on its input and its
    /// painting (focus, a drag, a paused or hidden view, whether its
    /// page answers), for a diagnostic report. Called when a snapshot is
    /// taken, about once a second at most, never per frame. A fact whose
    /// `concern` is set is shown as a finding. Default: nothing.
    fn diagnose(&self, _view: TabId) -> Vec<Fact> {
        Vec::new()
    }
}

/// One profile's engine. The shell builds it through a closure the
/// browser supplies (engines differ in their options), then spins it
/// from the event loop and drains its events into the profile's model.
/// There is one per process, or, for an engine whose
/// `EngineInfo::profiles_in_process` is true, one per open profile in
/// the same process: then [`Engine::spin`] is called on each of them
/// after every event, and an event an engine reports must be of its
/// own profile's tabs.
pub trait Engine: 'static {
    type Surface: Surface;
    type Host: TabHost;

    /// Run the work the engine has queued for the main thread: delivers
    /// the callbacks that become [`EngineEvent`]s and paints. Called after
    /// every window event and every [`Waker::wake`].
    fn spin(&self);
    /// Take every event produced since the last call.
    fn drain_events(&self) -> Vec<EngineEvent>;
    /// Forget a tab that page content asked for but that no window adopted.
    fn discard_pending(&self, pending: PendingTab);
    /// A GL context and surface on a native window, for the chrome.
    fn open_surface(
        &self,
        display: DisplayHandle<'_>,
        window: WindowHandle<'_>,
        size: PhysicalSize<u32>,
    ) -> Result<Self::Surface, EngineError>;
    /// The tab host of a window drawn on `surface`, at the window's scale
    /// factor.
    fn open_host(
        &self,
        surface: &Self::Surface,
        window: WindowHandle<'_>,
        scale: f32,
    ) -> Result<Self::Host, EngineError>;
    /// Install an extension. The engine reports the outcome itself: an
    /// `EngineEvent::ExtensionsChanged` with the new list, or an
    /// `EngineEvent::EngineError` saying why not. An engine whose
    /// `EngineInfo::extensions` is `None` never receives it. Default:
    /// nothing.
    fn install_extension(&self, _source: ExtensionSource) {}
    /// Enable or disable an installed extension. Default: nothing.
    fn set_extension_enabled(&self, _extension: &str, _enabled: bool) {}
    /// Remove an installed extension. Default: nothing.
    fn uninstall_extension(&self, _extension: &str) {}
    /// Where downloads go and whether to ask for each file: sent once
    /// the engine is up and whenever the setting changes. An engine whose
    /// `EngineInfo::downloads` is false never receives it, nor the three
    /// below. The engine reports every download it runs with
    /// `EngineEvent::DownloadUpdated`, under an id of its own, which the
    /// commands below name. Default: nothing.
    fn configure_downloads(&self, _policy: DownloadPolicy) {}
    fn cancel_download(&self, _id: u32) {}
    fn pause_download(&self, _id: u32) {}
    fn resume_download(&self, _id: u32) {}
    /// The profile's blocked sites, at start and after every change. The
    /// engine's before-navigate hook cancels any main-frame navigation
    /// to one of them before a request goes out, and an engine that
    /// cannot tell frames apart may cancel those too. It reports each as
    /// `EngineEvent::NavigationBlocked`; the model's own guard covers
    /// what the user types, so an engine without a hook still blocks
    /// typed addresses. The list must take effect before the next
    /// `TabHost::navigate`: after an unblock the shell sends it just ahead
    /// of the navigations that return tabs to their pages. Default: nothing.
    fn configure_blocked_sites(&self, _sites: BlockedSites) {}
    /// Every window's strip, sent whenever it differs from the last one
    /// sent (a tab opened, closed, moved, activated, renamed or loading;
    /// a folder made or renamed; a panel shown; the focus moved), once the
    /// commands and events of a turn of the event loop are done, and once
    /// after the first windows open. The engine answers extensions' read
    /// calls from it and compares it with the one before to fire their
    /// events; [`StripSnapshot`] is the same data owned, to keep. Only an
    /// engine that runs extensions (`EngineInfo::extensions` is `Some`)
    /// receives it, with or without side panels. Default: nothing.
    fn strip_changed(&self, _windows: &[WindowStrip<'_>]) {}
    /// The model's answer to the `EngineEvent::ExtensionRequest` that
    /// carried `token`: exactly one per request, sent before the
    /// [`Engine::strip_changed`] that shows the request's effect.
    /// Default: nothing.
    fn extension_reply(&self, _token: u64, _reply: ExtensionReply) {}
    /// What the engine says of itself as a whole, for a diagnostic
    /// report: called like [`TabHost::diagnose`]. Default: nothing.
    fn diagnose(&self) -> Vec<Fact> {
        Vec::new()
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use osmena_core::{Profile, Settings, Tab, Window};

    use super::*;

    fn url(s: &str) -> Url {
        Url::parse(s).expect("test URL parses")
    }

    /// A browser with no windows, a throwaway profile, and default settings.
    fn browser() -> Browser {
        let dir = PathBuf::from("/nonexistent/osmena-test-profile");
        let profile = Profile {
            name: "test".to_string(),
            engine_dir: dir.join("engine"),
            dir,
            guest: false,
        };
        Browser::new(profile, Settings::default())
    }

    /// A window whose tabs have the ids in `tabs`, each at
    /// `https://<id>.example/`, the first one active.
    fn window(id: u64, tabs: &[u64]) -> Window {
        let tab = |n: &u64| Tab::new(TabId(*n), url(&format!("https://{n}.example/")));
        let mut window = Window::with_tab(WindowId(id), tab(&tabs[0]));
        window.tabs.extend(tabs[1..].iter().map(tab));
        window
    }

    fn panel(view: u64) -> SidePanel {
        SidePanel {
            extension: "ext".to_string(),
            page: format!("panel-{view}.html"),
            view: TabId(view),
        }
    }

    #[test]
    fn the_snapshot_lists_every_window_and_its_tabs_in_strip_order() {
        let mut b = browser();
        b.windows.push(window(1, &[3, 1, 2]));
        b.windows.push(window(2, &[4]));
        let snapshot = StripSnapshot::of(&b, None);
        let ids: Vec<(WindowId, Vec<TabId>)> = snapshot
            .windows
            .iter()
            .map(|w| (w.window, w.tabs.iter().map(|t| t.id).collect()))
            .collect();
        assert_eq!(
            ids,
            [
                (WindowId(1), vec![TabId(3), TabId(1), TabId(2)]),
                (WindowId(2), vec![TabId(4)]),
            ]
        );
        assert_eq!(
            snapshot.windows[0].tabs[0],
            TabSnapshot {
                id: TabId(3),
                url: url("https://3.example/"),
                title: String::new(),
                active: true,
                folder: None,
                load: LoadState::Idle,
                deferred: false,
            }
        );
    }

    #[test]
    fn only_the_active_tab_and_the_focused_window_are_flagged() {
        let mut b = browser();
        let mut first = window(1, &[1, 2, 3]);
        first.active = TabId(2);
        b.windows.push(first);
        b.windows.push(window(2, &[4]));
        let snapshot = StripSnapshot::of(&b, Some(WindowId(2)));
        let active: Vec<bool> = snapshot.windows[0].tabs.iter().map(|t| t.active).collect();
        assert_eq!(active, [false, true, false]);
        let focused: Vec<bool> = snapshot.windows.iter().map(|w| w.focused).collect();
        assert_eq!(focused, [false, true]);
        // No browser window has the focus (the settings window, another app).
        let nobody = StripSnapshot::of(&b, None);
        assert!(nobody.windows.iter().all(|w| !w.focused));
    }

    #[test]
    fn a_tab_names_its_folder_only_while_the_window_has_that_folder() {
        let mut b = browser();
        let mut w = window(1, &[1, 2, 3]);
        w.folders.push(Folder {
            id: FolderId(7),
            name: "Work".to_string(),
            expanded: true,
            icon: Default::default(),
        });
        w.tabs[1].folder = Some(FolderId(7));
        // A folder id the window does not hold: the strip draws the tab
        // outside any folder, and so does the snapshot.
        w.tabs[2].folder = Some(FolderId(99));
        b.windows.push(w);
        let snapshot = StripSnapshot::of(&b, None);
        let folders: Vec<Option<FolderId>> =
            snapshot.windows[0].tabs.iter().map(|t| t.folder).collect();
        assert_eq!(folders, [None, Some(FolderId(7)), None]);
        assert_eq!(
            snapshot.windows[0].folders,
            [Folder {
                id: FolderId(7),
                name: "Work".to_string(),
                expanded: true,
                icon: Default::default(),
            }]
        );
    }

    #[test]
    fn a_deferred_tab_is_listed_with_its_address_and_title() {
        let mut b = browser();
        let mut w = window(1, &[1, 2]);
        w.tabs[1].deferred = true;
        w.tabs[1].title = "Restored".to_string();
        w.tabs[1].load = LoadState::Complete;
        b.windows.push(w);
        let snapshot = StripSnapshot::of(&b, None);
        assert_eq!(
            snapshot.windows[0].tabs[1],
            TabSnapshot {
                id: TabId(2),
                url: url("https://2.example/"),
                title: "Restored".to_string(),
                active: false,
                folder: None,
                load: LoadState::Complete,
                deferred: true,
            }
        );
    }

    #[test]
    fn the_active_tabs_panel_is_shown_before_the_windows() {
        let mut b = browser();
        let mut w = window(1, &[1, 2]);
        w.panel = Some(panel(50));
        w.tabs[0].panel = Some(panel(51));
        b.windows.push(w);
        // Tab 1 is active and has its own panel.
        assert_eq!(
            StripSnapshot::of(&b, None).windows[0].shown_panel,
            Some(panel(51))
        );
        // Tab 2 has none: the window's shows.
        b.windows[0].active = TabId(2);
        assert_eq!(
            StripSnapshot::of(&b, None).windows[0].shown_panel,
            Some(panel(50))
        );
        b.windows[0].panel = None;
        assert_eq!(StripSnapshot::of(&b, None).windows[0].shown_panel, None);
    }

    #[test]
    fn a_snapshot_equals_the_next_until_the_model_or_the_focus_changes() {
        let mut b = browser();
        b.windows.push(window(1, &[1, 2]));
        let before = StripSnapshot::of(&b, Some(WindowId(1)));
        assert_eq!(before, StripSnapshot::of(&b, Some(WindowId(1))));
        assert_ne!(before, StripSnapshot::of(&b, None));
        b.windows[0].tabs[1].title = "Loaded".to_string();
        assert_ne!(before, StripSnapshot::of(&b, Some(WindowId(1))));
    }

    #[test]
    fn lending_hands_out_the_same_values_borrowed() {
        let mut b = browser();
        let mut w = window(1, &[1, 2]);
        w.panel = Some(panel(50));
        w.tabs[1].title = "Two".to_string();
        b.windows.push(w);
        let snapshot = StripSnapshot::of(&b, Some(WindowId(1)));
        let mut seen = Vec::new();
        snapshot.lend(|windows| {
            for w in windows {
                seen.push((
                    w.window,
                    w.focused,
                    w.tabs
                        .iter()
                        .map(|t| (t.id, t.url.clone(), t.title.to_string(), t.active))
                        .collect::<Vec<_>>(),
                    w.shown_panel.cloned(),
                ));
            }
        });
        assert_eq!(
            seen,
            [(
                WindowId(1),
                true,
                vec![
                    (TabId(1), url("https://1.example/"), String::new(), true),
                    (
                        TabId(2),
                        url("https://2.example/"),
                        "Two".to_string(),
                        false
                    ),
                ],
                Some(panel(50)),
            )]
        );
    }
}
