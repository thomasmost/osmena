//! Notifications from the engine and the pure `apply` that folds them into
//! the model.

use url::Url;

use crate::blocked::{BlockedPage, line_seed};
use crate::command::{
    EngineAction, close_tab, drop_panel_view, extension_request, open_window, put_behind,
    sleep_answer,
};
use crate::download::DownloadReport;
use crate::extension::{Extension, ExtensionRequest};
use crate::load_failure::LoadFailure;
use crate::media::MediaRequest;
use crate::model::{Browser, Favicon, LoadState, RgbaImage, Tab, TabId, WindowId, about_blank};

/// Handle to an engine tab that page content created (`window.open`) and
/// that the engine is holding until the model adopts it with
/// [`EngineAction::AdoptTab`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PendingTab(pub u64);

/// The pointer shape a page asked for while the pointer is over it, in
/// CSS `cursor` terms (the engine maps its own cursor types to these; the
/// window maps them to the platform's cursors).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cursor {
    Default,
    Pointer,
    Text,
    Crosshair,
    Wait,
    Progress,
    Help,
    Move,
    Grab,
    Grabbing,
    NotAllowed,
    ColResize,
    RowResize,
    NsResize,
    EwResize,
    NeswResize,
    NwseResize,
    ZoomIn,
    ZoomOut,
    /// `cursor: none`.
    Hidden,
}

/// What the pointer was over when the user asked for a page's context
/// menu, as far as the engine can tell. Everything is optional: an engine
/// fills in what it knows, and the chrome builds the menu from it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PageContext {
    /// The link under the pointer.
    pub link: Option<Url>,
    /// The image, video, or audio under the pointer.
    pub media: Option<Media>,
    /// `Some` when text is selected: the text itself when the engine can
    /// read it, empty otherwise.
    pub selection: Option<String>,
    /// `Some` when the pointer is in an editable field, with what can be
    /// done there.
    pub editable: Option<EditState>,
    /// A misspelled word under the pointer and the dictionary's
    /// suggestions for it.
    pub misspelling: Option<Misspelling>,
}

/// An image, video, or audio element under the pointer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Media {
    pub kind: MediaKind,
    pub src: Url,
    /// Whether the media loops; `None` when the engine cannot toggle it.
    pub looping: Option<bool>,
    /// Whether the media shows its controls; `None` when the engine
    /// cannot toggle them.
    pub controls: Option<bool>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MediaKind {
    Image,
    Video,
    Audio,
}

impl MediaKind {
    /// The word for it in menu entries: "Save image as…".
    pub fn noun(self) -> &'static str {
        match self {
            MediaKind::Image => "image",
            MediaKind::Video => "video",
            MediaKind::Audio => "audio",
        }
    }
}

/// What an editable field under the pointer allows right now.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EditState {
    pub can_undo: bool,
    pub can_redo: bool,
    pub can_cut: bool,
    pub can_copy: bool,
    pub can_paste: bool,
    pub can_delete: bool,
    pub can_select_all: bool,
}

impl EditState {
    /// Everything allowed, for an engine that cannot tell.
    pub const ALL: EditState = EditState {
        can_undo: true,
        can_redo: true,
        can_cut: true,
        can_copy: true,
        can_paste: true,
        can_delete: true,
        can_select_all: true,
    };
}

/// A misspelled word the spell checker flagged where the context menu
/// was opened.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Misspelling {
    pub word: String,
    pub suggestions: Vec<String>,
}

/// The engine's answer to `EngineAction::AskSleep`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SleepVerdict {
    /// Nothing the engine knows of would be lost: the tab may sleep.
    May,
    /// The tab stays awake. The model treats every refusal alike; the
    /// reason is for the run log and the tests.
    Refused(SleepRefusal),
}

/// Why an engine keeps a tab awake.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SleepRefusal {
    /// The developer tools are open on it.
    DevTools,
    /// An extension's debugger is attached to it.
    Debugger,
    /// It is playing sound.
    Audio,
    /// A form field on it differs from what the page gave it.
    FormEdits,
    /// It started a download that is still going.
    Download,
    /// A window it opened is still open.
    Popup,
    /// Something is in flight on it: a drag, a question to the user, a
    /// page that has stopped answering.
    Busy,
    /// What it shows is not a page that can be loaded again as it was:
    /// a document in the engine's own viewer, such as a PDF.
    NotAPage,
    /// The page did not say in time.
    NoAnswer,
}

impl SleepRefusal {
    /// The reason in words, for a run log's line: "tab 3 (…) stays
    /// awake: it is playing sound".
    pub fn reason(self) -> &'static str {
        match self {
            SleepRefusal::DevTools => "its developer tools are open",
            SleepRefusal::Debugger => "an extension is debugging it",
            SleepRefusal::Audio => "it is playing sound",
            SleepRefusal::FormEdits => "a form on it has unsaved edits",
            SleepRefusal::Download => "it is downloading",
            SleepRefusal::Popup => "a window it opened is still open",
            SleepRefusal::Busy => "it is in the middle of something",
            SleepRefusal::NotAPage => "it shows a document, not a web page",
            SleepRefusal::NoAnswer => "the page did not answer",
        }
    }
}

/// Something the engine reported. Produced by an engine crate from its
/// engine's callbacks, keyed by core ids.
#[derive(Clone, Debug, PartialEq)]
pub enum EngineEvent {
    UrlChanged {
        tab: TabId,
        url: Url,
    },
    TitleChanged {
        tab: TabId,
        title: String,
    },
    LoadStateChanged {
        tab: TabId,
        state: LoadState,
    },
    /// The tab's page (its main frame) could not be loaded, and the engine
    /// shows nothing in its place: the chrome paints the error page. Not
    /// for a load that was cancelled. Sent before the load's
    /// `LoadStateChanged` with `Complete`; the next page that does arrive
    /// must be told by `UrlChanged`, also at the same address, which is
    /// what ends the error page.
    LoadFailed {
        tab: TabId,
        failure: LoadFailure,
    },
    HistoryChanged {
        tab: TabId,
        can_go_back: bool,
        can_go_forward: bool,
    },
    StatusChanged {
        tab: TabId,
        text: String,
    },
    FaviconChanged {
        tab: TabId,
        favicon: Favicon,
    },
    /// Page content in `opener` asked for a new tab. The engine already
    /// created it and holds it as `pending`. A `background` tab (a
    /// middle-click or Ctrl-click on a link) opens beside the opener
    /// without taking its place; any other becomes the active tab.
    NewTabRequested {
        opener: TabId,
        pending: PendingTab,
        background: bool,
    },
    /// Page content in `opener` asked for `url` in a new window
    /// (Shift-click on a link).
    NewWindowRequested {
        opener: TabId,
        url: Url,
    },
    /// The user asked for the context menu of `tab`'s page, at
    /// `position` (physical pixels from the top left of the page area,
    /// or `None` for wherever the pointer is), over `context`. Not part
    /// of the model: the window shows the menu.
    ContextMenuRequested {
        tab: TabId,
        position: Option<(f32, f32)>,
        context: PageContext,
    },
    /// The image the user asked to copy (`PageCommand::CopyImage`) is
    /// decoded: put it on the clipboard. Not part of the model.
    ClipboardImage(RgbaImage),
    /// Page content closed the tab (`window.close()`).
    TabClosed(TabId),
    /// `tab`, opened for a link or by a script of `opener`, never showed a
    /// page: what it was opened for is a download. The model closes it and
    /// goes back to `opener`; the download goes on without it
    /// (`TabHost::close_tab`).
    TabWasDownload {
        tab: TabId,
        opener: TabId,
    },
    TabCrashed {
        tab: TabId,
        reason: String,
    },
    /// The page of `tab` has not answered for as long as the engine
    /// waits (15 seconds in the engines that report it), or, with
    /// `unresponsive` false, answers again. The engine keeps waiting
    /// until `TabHost::end_unresponsive` says otherwise.
    TabUnresponsive {
        tab: TabId,
        unresponsive: bool,
    },
    /// The engine's before-navigate hook cancelled `tab`'s navigation to
    /// `url`, a blocked site, before any request went out. The tab is
    /// still on its previous page.
    NavigationBlocked {
        tab: TabId,
        url: Url,
    },
    /// A page in `tab` asked for the microphone or the camera. The
    /// engine holds the page's call open until
    /// `TabHost::answer_media_access` answers `request.id`; a request
    /// whose tab closes first needs no answer.
    MediaAccessRequested {
        tab: TabId,
        request: MediaRequest,
    },
    /// A page in `tab` (its own frame or one inside it) navigated to
    /// `url`, an address for another application (`zoommtg:`,
    /// `mailto:`; `external::is_external`). The engine refused the
    /// navigation, so the tab is still on its page; the model asks the
    /// user, once per scheme for the tab's address, whether to hand the
    /// link to the system.
    ExternalLinkRequested {
        tab: TabId,
        url: Url,
    },
    /// The engine's answer to `EngineAction::AskSleep` for `tab`. Each
    /// ask is answered at most once: exactly once, unless the tab is
    /// closed meanwhile or the same tab is asked again before the answer,
    /// when only the later ask is answered. `apply` ignores an answer for
    /// a tab that is no longer asking.
    SleepAnswer {
        tab: TabId,
        verdict: SleepVerdict,
    },
    /// The page in `tab` started or stopped using the microphone or
    /// the camera: `capture` is what it has open now. An engine reports
    /// every change, the last one with nothing in use; the strip marks
    /// the tab while anything is.
    MediaCaptureChanged {
        tab: TabId,
        capture: crate::media::MediaCapture,
    },
    /// The engine painted a new frame for this tab; the window showing it
    /// should redraw.
    FrameReady(TabId),
    /// The page of this view (a tab's, or a side panel's) was sent the
    /// press of the key `code` and left it alone: no handler of the page
    /// cancelled it and the engine did nothing with it itself. Reported
    /// by an engine whose `EngineInfo::unhandled_keys` is true, for every
    /// such key-down, auto-repeats included. Not part of the model: the
    /// window that sent the press runs the command it held back for the
    /// page, if it held one.
    KeyUnhandled {
        tab: TabId,
        code: keyboard_types::Code,
    },
    /// The page under the pointer changed the pointer shape. Not part of
    /// the model: the window applies it directly.
    CursorChanged {
        tab: TabId,
        cursor: Cursor,
    },
    /// An engine-level error not tied to a tab (for example, losing the
    /// connection to the engine backend).
    EngineError(String),
    /// The installed extensions, or something about one of them, changed:
    /// this is the whole list as it now stands.
    ExtensionsChanged(Vec<Extension>),
    /// Where a search stands in `tab`: the active match's ordinal (from
    /// one) among `total`. Engines report several times per search, the
    /// count growing, then once with `final_update`.
    FindResult {
        tab: TabId,
        current: u32,
        total: u32,
        final_update: bool,
    },
    /// A download the engine knows as `id` started or changed.
    DownloadUpdated {
        id: u32,
        report: DownloadReport,
    },
    /// The extension with id `extension` asks the browser for
    /// `request`. `apply` answers every request with exactly one
    /// `EngineAction::ExtensionReply` carrying `token`, after whatever
    /// else the request takes.
    ExtensionRequest {
        token: u64,
        extension: String,
        request: ExtensionRequest,
    },
}

/// The window whose side panel `event` takes away: the window that has the
/// panel whose view a `TabClosed` or `TabCrashed` names. `apply` drops that
/// panel from the model, so a shell that must redraw the window (the panel
/// is no longer drawn, and the view no longer has input) asks before it
/// applies the event.
pub fn window_losing_panel(browser: &Browser, event: &EngineEvent) -> Option<WindowId> {
    match event {
        EngineEvent::TabClosed(view) | EngineEvent::TabCrashed { tab: view, .. } => {
            browser.window_of_panel_view(*view)
        }
        _ => None,
    }
}

/// Fold an engine event into the model. Returns follow-up actions; only
/// `NewTabRequested`, `NewWindowRequested`, `TabClosed`, `TabWasDownload`, and the events
/// that change the history (a page finishing its load, a title) produce
/// any.
pub fn apply(browser: &mut Browser, event: &EngineEvent) -> Vec<EngineAction> {
    match event {
        EngineEvent::UrlChanged { tab, url } => {
            let Some(t) = browser.tab(*tab) else {
                return Vec::new();
            };
            // The blank page behind a block page: the address bar keeps
            // the address the user was going to.
            if t.blocked.is_some() && url.as_str() == "about:blank" {
                return Vec::new();
            }
            // A redirect, or a history step, landing on a blocked site
            // without the engine's hook catching it: blocked here, and
            // the entry replaced so Back does not land on it again.
            if let Some(site) = browser.blocked.blocks(url).map(str::to_owned) {
                let page = BlockedPage::new(site, line_seed());
                with_tab(browser, *tab, |t| {
                    t.asking_sleep = false;
                    t.leave_for(url);
                    t.url = url.clone();
                    t.block(page);
                });
                return vec![EngineAction::ReplaceWithBlank(*tab)];
            }
            // A page on another site takes that site's zoom level; any
            // block page the tab showed is over.
            let level = browser.zoom.level_for(url, browser.settings.page_zoom);
            let mut actions = Vec::new();
            with_tab(browser, *tab, |t| {
                if t.url != *url {
                    t.external.clear();
                }
                t.leave_for(url);
                t.url = url.clone();
                // A navigation ends an ask in flight, and a woken tab's
                // mark once its waking load is over.
                t.asking_sleep = false;
                if t.slept && t.woke {
                    t.slept = false;
                    t.woke = false;
                }
                t.blocked = None;
                t.failed = None;
                if t.zoom != level {
                    t.zoom = level;
                    actions.push(EngineAction::SetZoom {
                        tab: t.id,
                        percent: level,
                    });
                }
            });
            actions
        }
        EngineEvent::LoadFailed { tab, failure } => {
            with_tab(browser, *tab, |t| {
                // The block page stands, whatever became of the blank
                // page behind it.
                if t.blocked.is_some() {
                    return;
                }
                if t.url != failure.url {
                    t.external.clear();
                }
                t.asking_sleep = false;
                t.fail(failure.clone());
            });
            Vec::new()
        }
        EngineEvent::TitleChanged { tab, title } => {
            if browser
                .tab(*tab)
                .is_some_and(|t| t.blocked.is_some() || t.failed.is_some())
            {
                return Vec::new();
            }
            with_tab(browser, *tab, |t| t.title = title.clone());
            let url = browser.tab(*tab).map(|t| t.url.clone());
            let changed = url.is_some_and(|url| browser.history.retitle(&url, title));
            if changed {
                vec![EngineAction::SaveHistory]
            } else {
                Vec::new()
            }
        }
        EngineEvent::LoadStateChanged { tab, state } => {
            with_tab(browser, *tab, |t| {
                t.load = *state;
                // The first load after a wake has completed: a change of
                // address from here on is the user's, not the wake's.
                if *state == LoadState::Complete && t.slept && !t.deferred {
                    t.woke = true;
                }
            });
            // A visit is a page that finished loading, under its address
            // and title at that moment; the title may still arrive. A
            // deferred tab warming out of sight is nobody's visit, and
            // neither is an address that did not load. A page that loads
            // again where the tab was last counted (a reload, a frame's
            // load, a wake) is the visit it was, and only stays recent.
            let changed = match browser.tab(*tab) {
                Some(t)
                    if *state == LoadState::Complete
                        && !t.deferred
                        && t.blocked.is_none()
                        && t.failed.is_none() =>
                {
                    let (url, title) = (t.url.clone(), t.title.clone());
                    let now = crate::history::unix_now();
                    if t.visited.as_ref() == Some(&url) {
                        browser.history.revisit(&url, &title, now)
                    } else {
                        let recorded = browser.history.record(&url, &title, now);
                        if recorded {
                            with_tab(browser, *tab, |t| t.visited = Some(url));
                        }
                        recorded
                    }
                }
                _ => false,
            };
            if changed {
                vec![EngineAction::SaveHistory]
            } else {
                Vec::new()
            }
        }
        EngineEvent::HistoryChanged {
            tab,
            can_go_back,
            can_go_forward,
        } => {
            with_tab(browser, *tab, |t| {
                t.can_go_back = *can_go_back;
                t.can_go_forward = *can_go_forward;
            });
            Vec::new()
        }
        EngineEvent::StatusChanged { tab, text } => {
            with_tab(browser, *tab, |t| t.status = text.clone());
            Vec::new()
        }
        EngineEvent::FaviconChanged { tab, favicon } => {
            if browser
                .tab(*tab)
                .is_some_and(|t| t.blocked.is_some() || t.failed.is_some())
            {
                return Vec::new();
            }
            with_tab(browser, *tab, |t| t.favicon = Some(favicon.clone()));
            Vec::new()
        }
        EngineEvent::DownloadUpdated { id, report } => {
            let (_, changed) =
                browser
                    .downloads
                    .update(*id, report.clone(), crate::history::unix_now());
            if changed {
                vec![EngineAction::SaveDownloads]
            } else {
                Vec::new()
            }
        }
        EngineEvent::FindResult {
            tab,
            current,
            total,
            final_update,
        } => {
            // Only the active tab's search is shown; interim counts only
            // grow, so a smaller one is a stale report.
            if let Some(window) = browser.window_of_tab(*tab)
                && let Some(w) = browser.window_mut(window)
                && w.active == *tab
                && let Some(state) = w.find.as_mut()
                && (*final_update || *total >= state.total)
            {
                state.total = *total;
                state.current = *current;
            }
            Vec::new()
        }
        EngineEvent::NewTabRequested {
            opener,
            pending,
            background,
        } => {
            // A side panel's page opens tabs too (a link in it): its tab
            // goes to the end of the panel's window.
            let Some(window) = browser
                .window_of_tab(*opener)
                .or_else(|| browser.window_of_panel_view(*opener))
            else {
                return Vec::new();
            };
            let tab = browser.allocate_tab_id();
            let w = browser
                .window_mut(window)
                .expect("window_of_tab returned an existing window");
            let previous = w.active;
            w.insert_tab_after(*opener, Tab::new(tab, crate::model::about_blank()));
            if *background {
                return vec![EngineAction::AdoptTab {
                    window,
                    tab,
                    pending: *pending,
                    background: true,
                }];
            }
            put_behind(w, previous);
            w.active = tab;
            w.select_only(tab);
            vec![
                EngineAction::Hide(previous),
                EngineAction::AdoptTab {
                    window,
                    tab,
                    pending: *pending,
                    background: false,
                },
            ]
        }
        EngineEvent::NewWindowRequested { opener, url } => {
            if browser.tab(*opener).is_none() && browser.window_of_panel_view(*opener).is_none() {
                return Vec::new();
            }
            open_window(browser, url.clone())
        }
        EngineEvent::ContextMenuRequested { .. } | EngineEvent::ClipboardImage(_) => Vec::new(),
        // A side panel's view that closed itself (`window.close()`) or
        // crashed: the panel leaves the model, and the engine, whose view
        // is gone already, is asked nothing.
        EngineEvent::TabClosed(view) | EngineEvent::TabCrashed { tab: view, .. }
            if drop_panel_view(browser, *view) =>
        {
            Vec::new()
        }
        // A warming page that closed itself: its engine tab is gone and
        // the model's tab stays, deferred, with what it got.
        EngineEvent::TabClosed(tab) if crate::command::end_warm(browser, *tab) => Vec::new(),
        // A tab with no engine tab cannot have been closed by the
        // engine: this is the echo of the close that put it to sleep
        // (or let its warm go), and the strip keeps the tab.
        EngineEvent::TabClosed(tab)
            if browser.tab(*tab).is_some_and(|t| t.deferred && !t.warming) =>
        {
            Vec::new()
        }
        EngineEvent::TabClosed(tab) => close_tab(browser, *tab),
        EngineEvent::TabWasDownload { tab, opener } => {
            let Some(window) = browser.window_of_tab(*tab) else {
                return Vec::new();
            };
            // The only tab left (its opener closed meanwhile) stays, blank:
            // closing it would quit, which nobody asked for.
            if browser.windows.len() == 1 && browser.windows[0].tabs.len() == 1 {
                return Vec::new();
            }
            let shown = browser.window(window).is_some_and(|w| w.active == *tab);
            let mut actions = Vec::new();
            if shown && browser.window_of_tab(*opener) == Some(window) {
                actions = crate::command::activate_tab(browser, *opener);
            }
            actions.extend(close_tab(browser, *tab));
            actions
        }
        // A warm that crashed is over; the tab loads afresh when shown.
        EngineEvent::TabCrashed { tab, .. } if crate::command::end_warm(browser, *tab) => {
            vec![EngineAction::CloseTab(*tab)]
        }
        EngineEvent::TabCrashed { tab, reason } => {
            with_tab(browser, *tab, |t| {
                t.crashed = Some(reason.clone());
                t.load = LoadState::Idle;
                t.unresponsive = false;
                // The page is gone, and its hold on any device with it.
                t.capture = crate::media::MediaCapture::default();
            });
            Vec::new()
        }
        EngineEvent::TabUnresponsive { tab, unresponsive } => {
            with_tab(browser, *tab, |t| t.unresponsive = *unresponsive);
            Vec::new()
        }
        EngineEvent::MediaCaptureChanged { tab, capture } => {
            with_tab(browser, *tab, |t| t.capture = *capture);
            Vec::new()
        }
        // A page wants the microphone or the camera: allowed at once
        // where the user already allowed that origin in this run,
        // refused for a page nobody is looking at (a restored tab being
        // warmed), and otherwise asked in the tab's window.
        EngineEvent::MediaAccessRequested { tab, request } => {
            let Some(t) = browser.tab(*tab) else {
                return Vec::new();
            };
            let answer = |allow| {
                vec![EngineAction::AnswerMediaAccess {
                    tab: *tab,
                    request: request.id,
                    allow,
                }]
            };
            if t.warming || !(request.microphone || request.camera) {
                return answer(false);
            }
            if browser.media_grants.covers(request) {
                return answer(true);
            }
            match browser.window_of_tab(*tab) {
                Some(window) => vec![EngineAction::AskMediaAccess {
                    window,
                    tab: *tab,
                    request: request.clone(),
                }],
                None => answer(false),
            }
        }
        EngineEvent::ExternalLinkRequested { tab, url } => external_link(browser, *tab, url),
        EngineEvent::SleepAnswer { tab, verdict } => sleep_answer(browser, *tab, *verdict),
        // The engine refused a navigation to a blocked site before any
        // request: the tab shows the block page for the address it was
        // going to, over a blank page pushed behind it so Back returns to
        // the page it was on.
        EngineEvent::NavigationBlocked { tab, url } => {
            if browser.tab(*tab).is_none() {
                return Vec::new();
            }
            let Some(site) = browser.blocked.blocks(url).map(str::to_owned) else {
                // The engine's list is behind the model's (the site was
                // just unblocked): the page is wanted after all.
                return vec![EngineAction::Navigate {
                    tab: *tab,
                    url: url.clone(),
                }];
            };
            with_tab(browser, *tab, |t| {
                t.leave_for(url);
                t.url = url.clone();
                t.block(BlockedPage::new(site, line_seed()));
                t.load = LoadState::Loading;
                t.crashed = None;
                t.unresponsive = false;
            });
            vec![EngineAction::Navigate {
                tab: *tab,
                url: about_blank(),
            }]
        }
        EngineEvent::FrameReady(_) => Vec::new(),
        EngineEvent::KeyUnhandled { .. } => Vec::new(),
        EngineEvent::CursorChanged { .. } => Vec::new(),
        EngineEvent::EngineError(message) => {
            browser.engine_error = Some(message.clone());
            Vec::new()
        }
        EngineEvent::ExtensionsChanged(extensions) => {
            browser.extensions = extensions.clone();
            Vec::new()
        }
        EngineEvent::ExtensionRequest {
            token,
            extension,
            request,
        } => extension_request(browser, *token, extension, request),
    }
}

/// A page asked to open a link for another application: opened at once
/// where the user allowed its scheme for the tab's address, dropped where
/// they refused it or are being asked, and otherwise asked about in the
/// tab's window. A tab nobody is looking at (a restored tab being warmed)
/// opens nothing and asks nothing, and neither does an address a browser
/// shows itself, whatever the engine said.
fn external_link(browser: &mut Browser, tab: TabId, url: &Url) -> Vec<EngineAction> {
    use crate::external::{ExternalAnswer, is_external};
    let Some(t) = browser.tab(tab) else {
        return Vec::new();
    };
    if t.warming || !is_external(url) {
        return Vec::new();
    }
    match t.external.get(url.scheme()) {
        Some(ExternalAnswer::Allowed) => return vec![EngineAction::OpenExternal(url.clone())],
        Some(ExternalAnswer::Refused | ExternalAnswer::Asking) => return Vec::new(),
        None => {}
    }
    let Some(window) = browser.window_of_tab(tab) else {
        return Vec::new();
    };
    with_tab(browser, tab, |t| {
        t.external.set(url.scheme(), ExternalAnswer::Asking);
    });
    vec![EngineAction::AskExternalLink {
        window,
        tab,
        url: url.clone(),
    }]
}

fn with_tab(browser: &mut Browser, tab: TabId, f: impl FnOnce(&mut Tab)) {
    if let Some(t) = browser.tab_mut(tab) {
        f(t);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    use crate::command::{Command, dispatch, open_window};
    use crate::extension::ExtensionReply;
    use crate::load_failure::LoadFailureKind;
    use crate::model::WindowId;
    use crate::model::test_support::{browser, url};

    fn one_window() -> (Browser, WindowId, TabId) {
        let mut b = browser();
        let actions = open_window(&mut b, url("https://a.example/"));
        let EngineAction::OpenWindow { window, tab, .. } = actions[0].clone() else {
            panic!("open_window returns OpenWindow");
        };
        (b, window, tab)
    }

    fn failure(of: &str) -> LoadFailure {
        LoadFailure {
            url: url(of),
            kind: LoadFailureKind::NameNotFound,
            detail: "ERR_NAME_NOT_RESOLVED".to_string(),
        }
    }

    fn load_state(tab: TabId, state: LoadState) -> EngineEvent {
        EngineEvent::LoadStateChanged { tab, state }
    }

    #[test]
    fn a_failed_load_keeps_its_address_and_is_no_visit() {
        let (mut b, _, tab) = one_window();
        with_tab(&mut b, tab, |t| t.title = "The page before".into());
        let failure = failure("https://gjallar.on/");
        apply(
            &mut b,
            &EngineEvent::LoadFailed {
                tab,
                failure: failure.clone(),
            },
        );
        // What the engine calls its own empty page names nothing.
        apply(
            &mut b,
            &EngineEvent::TitleChanged {
                tab,
                title: "engine's own".into(),
            },
        );
        assert!(apply(&mut b, &load_state(tab, LoadState::Complete)).is_empty());
        let t = b.tab(tab).unwrap();
        assert_eq!(t.url, failure.url);
        assert_eq!(t.title, "gjallar.on");
        assert_eq!(t.failed, Some(failure));
        assert!(b.history.entries().is_empty());
    }

    /// The error page stays through retries that fail (an engine that
    /// tries again by itself reports only its loading) and goes when a
    /// page arrives, at the same address too.
    #[test]
    fn an_error_page_lasts_until_a_page_arrives() {
        let (mut b, _, tab) = one_window();
        let failure = failure("https://gjallar.on/");
        apply(
            &mut b,
            &EngineEvent::LoadFailed {
                tab,
                failure: failure.clone(),
            },
        );
        assert_eq!(
            dispatch(&mut b, &Command::Reload(tab)),
            vec![EngineAction::Reload(tab)]
        );
        apply(&mut b, &load_state(tab, LoadState::Loading));
        apply(&mut b, &load_state(tab, LoadState::Complete));
        assert!(b.tab(tab).unwrap().failed.is_some());
        assert!(b.history.entries().is_empty());

        apply(&mut b, &load_state(tab, LoadState::Loading));
        apply(
            &mut b,
            &EngineEvent::UrlChanged {
                tab,
                url: failure.url.clone(),
            },
        );
        assert!(b.tab(tab).unwrap().failed.is_none());
        assert_eq!(
            apply(&mut b, &load_state(tab, LoadState::Complete)),
            vec![EngineAction::SaveHistory]
        );
        assert_eq!(b.history.entries()[0].url, failure.url);
    }

    #[test]
    fn a_warm_that_fails_keeps_the_sessions_title_and_wakes_afresh() {
        let (mut b, _, tab) = one_window();
        with_tab(&mut b, tab, |t| {
            t.title = "From the session".into();
            t.deferred = true;
            t.warming = true;
        });
        apply(
            &mut b,
            &EngineEvent::LoadFailed {
                tab,
                failure: failure("https://a.example/"),
            },
        );
        assert_eq!(b.tab(tab).unwrap().title, "From the session");
        assert!(crate::command::end_warm(&mut b, tab));
        assert!(b.tab(tab).unwrap().failed.is_none());
    }

    #[test]
    fn a_block_page_stands_over_a_failed_load() {
        let (mut b, _, tab) = one_window();
        with_tab(&mut b, tab, |t| t.block(BlockedPage::new("a.example", 0)));
        apply(
            &mut b,
            &EngineEvent::LoadFailed {
                tab,
                failure: failure("https://b.example/"),
            },
        );
        let t = b.tab(tab).unwrap();
        assert!(t.failed.is_none());
        assert_eq!(t.url, url("https://a.example/"));
    }

    #[test]
    fn the_engines_word_sets_and_clears_an_unresponsive_tab() {
        let (mut b, _, tab) = one_window();
        let hung = EngineEvent::TabUnresponsive {
            tab,
            unresponsive: true,
        };
        assert!(apply(&mut b, &hung).is_empty());
        assert!(b.tab(tab).unwrap().unresponsive);
        let answers = EngineEvent::TabUnresponsive {
            tab,
            unresponsive: false,
        };
        assert!(apply(&mut b, &answers).is_empty());
        assert!(!b.tab(tab).unwrap().unresponsive);
        // A view that is no tab (a side panel's, a tab that closed): nothing.
        let stray = EngineEvent::TabUnresponsive {
            tab: TabId(99),
            unresponsive: true,
        };
        assert!(apply(&mut b, &stray).is_empty());
    }

    #[test]
    fn a_crash_ends_the_wait_for_an_unresponsive_tab() {
        let (mut b, _, tab) = one_window();
        b.tab_mut(tab).unwrap().unresponsive = true;
        apply(
            &mut b,
            &EngineEvent::TabCrashed {
                tab,
                reason: "killed".to_string(),
            },
        );
        let t = b.tab(tab).unwrap();
        assert!(!t.unresponsive);
        assert_eq!(t.crashed.as_deref(), Some("killed"));
    }

    #[test]
    fn a_tab_is_marked_while_its_page_uses_a_device_and_a_crash_lets_go() {
        use crate::media::MediaCapture;
        let (mut b, _, tab) = one_window();
        let microphone = MediaCapture {
            microphone: true,
            camera: false,
        };
        let using = |capture| EngineEvent::MediaCaptureChanged { tab, capture };
        assert!(apply(&mut b, &using(microphone)).is_empty());
        assert_eq!(b.tab(tab).unwrap().capture, microphone);
        assert!(apply(&mut b, &using(MediaCapture::default())).is_empty());
        assert!(!b.tab(tab).unwrap().capture.any());
        // A crash ends the capture without the engine saying so.
        apply(&mut b, &using(microphone));
        apply(
            &mut b,
            &EngineEvent::TabCrashed {
                tab,
                reason: "gone".to_string(),
            },
        );
        assert!(!b.tab(tab).unwrap().capture.any());
        // A tab that is gone is nobody's to mark.
        assert!(
            apply(
                &mut b,
                &EngineEvent::MediaCaptureChanged {
                    tab: TabId(999),
                    capture: microphone
                }
            )
            .is_empty()
        );
    }

    #[test]
    fn url_changed_updates_tab_url() {
        let (mut b, _, tab) = one_window();
        let actions = apply(
            &mut b,
            &EngineEvent::UrlChanged {
                tab,
                url: url("https://b.example/"),
            },
        );
        assert!(actions.is_empty());
        assert_eq!(b.tab(tab).unwrap().url.as_str(), "https://b.example/");
    }

    #[test]
    fn title_changed_updates_title() {
        let (mut b, _, tab) = one_window();
        apply(
            &mut b,
            &EngineEvent::TitleChanged {
                tab,
                title: "Hello".to_string(),
            },
        );
        assert_eq!(b.tab(tab).unwrap().title, "Hello");
    }

    #[test]
    fn load_state_changed_updates_load() {
        let (mut b, _, tab) = one_window();
        apply(
            &mut b,
            &EngineEvent::LoadStateChanged {
                tab,
                state: LoadState::Complete,
            },
        );
        assert_eq!(b.tab(tab).unwrap().load, LoadState::Complete);
    }

    /// A page that finished loading is a visit in the history, under the
    /// title known then; the title that arrives later replaces it. Each
    /// change asks the shell to save; a load that is still going, or of a
    /// page the history does not keep, does not.
    #[test]
    fn a_completed_load_and_its_title_go_into_the_history() {
        let (mut b, _, tab) = one_window();
        apply(
            &mut b,
            &EngineEvent::UrlChanged {
                tab,
                url: url("https://visited.example/page"),
            },
        );
        assert!(
            apply(
                &mut b,
                &EngineEvent::LoadStateChanged {
                    tab,
                    state: LoadState::Loading,
                },
            )
            .is_empty()
        );
        assert!(b.history.is_empty());
        assert_eq!(
            apply(
                &mut b,
                &EngineEvent::LoadStateChanged {
                    tab,
                    state: LoadState::Complete,
                },
            ),
            vec![EngineAction::SaveHistory]
        );
        assert_eq!(
            apply(
                &mut b,
                &EngineEvent::TitleChanged {
                    tab,
                    title: "Visited".to_string(),
                },
            ),
            vec![EngineAction::SaveHistory]
        );
        let entry = &b.history.entries()[0];
        assert_eq!(entry.url.as_str(), "https://visited.example/page");
        assert_eq!(entry.title, "Visited");
        assert_eq!(entry.visits, 1);
        // The same title again changes nothing.
        assert!(
            apply(
                &mut b,
                &EngineEvent::TitleChanged {
                    tab,
                    title: "Visited".to_string(),
                },
            )
            .is_empty()
        );
        // A blank page is not a visit.
        apply(
            &mut b,
            &EngineEvent::UrlChanged {
                tab,
                url: url("about:blank"),
            },
        );
        assert!(
            apply(
                &mut b,
                &EngineEvent::LoadStateChanged {
                    tab,
                    state: LoadState::Complete,
                },
            )
            .is_empty()
        );
        assert_eq!(b.history.entries().len(), 1);
    }

    /// A visit is an arrival: a page that finishes loading again at the
    /// address the tab was last counted at (a reload, a frame's load, the
    /// load that wakes a slept tab) is the same visit. Coming back to it
    /// from another page is a new one.
    #[test]
    fn a_page_loaded_again_where_it_stands_is_no_new_visit() {
        let (mut b, _, tab) = one_window();
        let complete = EngineEvent::LoadStateChanged {
            tab,
            state: LoadState::Complete,
        };
        let go = |b: &mut Browser, to: &str| {
            apply(b, &EngineEvent::UrlChanged { tab, url: url(to) });
        };
        let visits = |b: &Browser, of: &str| {
            b.history
                .entries()
                .iter()
                .find(|e| e.url.as_str() == of)
                .map_or(0, |e| e.visits)
        };
        go(&mut b, "https://a.example/");
        assert_eq!(apply(&mut b, &complete), vec![EngineAction::SaveHistory]);
        // A reload: nothing to count.
        apply(&mut b, &complete);
        assert_eq!(visits(&b, "https://a.example/"), 1);
        // A wake: the tab comes back at its address.
        with_tab(&mut b, tab, |t| {
            t.deferred = true;
            t.slept = true;
        });
        with_tab(&mut b, tab, |t| t.deferred = false);
        apply(&mut b, &complete);
        assert_eq!(visits(&b, "https://a.example/"), 1);
        // Another page, and back: two arrivals more.
        go(&mut b, "https://b.example/");
        assert_eq!(apply(&mut b, &complete), vec![EngineAction::SaveHistory]);
        go(&mut b, "https://a.example/");
        assert_eq!(apply(&mut b, &complete), vec![EngineAction::SaveHistory]);
        assert_eq!(visits(&b, "https://a.example/"), 2);
        assert_eq!(visits(&b, "https://b.example/"), 1);
        // Away to what is no visit itself, and back: an arrival each time.
        go(&mut b, "about:blank");
        apply(&mut b, &complete);
        go(&mut b, "https://a.example/");
        apply(&mut b, &complete);
        assert_eq!(visits(&b, "https://a.example/"), 3);
        let failed = EngineEvent::LoadFailed {
            tab,
            failure: failure("https://down.example/"),
        };
        apply(&mut b, &failed);
        go(&mut b, "https://a.example/");
        apply(&mut b, &complete);
        assert_eq!(visits(&b, "https://a.example/"), 4);
        b.blocked.add("blocked.example");
        let refused = EngineEvent::NavigationBlocked {
            tab,
            url: url("https://blocked.example/"),
        };
        apply(&mut b, &refused);
        go(&mut b, "https://a.example/");
        apply(&mut b, &complete);
        assert_eq!(visits(&b, "https://a.example/"), 5);
    }

    /// A session may keep a tab whose page never loaded: marked as a visit
    /// already counted, it still enters the history when it does load.
    #[test]
    fn a_restored_page_the_history_does_not_hold_is_recorded() {
        let (mut b, _, tab) = one_window();
        with_tab(&mut b, tab, |t| {
            t.url = url("https://new.example/");
            t.visited = Some(t.url.clone());
        });
        let complete = load_state(tab, LoadState::Complete);
        assert_eq!(apply(&mut b, &complete), vec![EngineAction::SaveHistory]);
        assert_eq!(b.history.entries().len(), 1);
        assert_eq!(b.history.entries()[0].visits, 1);
    }

    #[test]
    fn history_changed_updates_navigation_flags() {
        let (mut b, _, tab) = one_window();
        apply(
            &mut b,
            &EngineEvent::HistoryChanged {
                tab,
                can_go_back: true,
                can_go_forward: false,
            },
        );
        let t = b.tab(tab).unwrap();
        assert!(t.can_go_back);
        assert!(!t.can_go_forward);
    }

    #[test]
    fn status_changed_updates_status() {
        let (mut b, _, tab) = one_window();
        apply(
            &mut b,
            &EngineEvent::StatusChanged {
                tab,
                text: "https://link.example/".to_string(),
            },
        );
        assert_eq!(b.tab(tab).unwrap().status, "https://link.example/");
    }

    #[test]
    fn favicon_changed_stores_favicon() {
        let (mut b, _, tab) = one_window();
        let favicon = Favicon {
            width: 1,
            height: 1,
            rgba: Arc::from(vec![255, 0, 0, 255]),
        };
        apply(
            &mut b,
            &EngineEvent::FaviconChanged {
                tab,
                favicon: favicon.clone(),
            },
        );
        assert_eq!(b.tab(tab).unwrap().favicon, Some(favicon));
    }

    #[test]
    fn new_tab_requested_adds_active_tab_and_adopts_pending() {
        let (mut b, window, opener) = one_window();
        let actions = apply(
            &mut b,
            &EngineEvent::NewTabRequested {
                opener,
                pending: PendingTab(7),
                background: false,
            },
        );
        let w = b.window(window).unwrap();
        assert_eq!(w.tabs.len(), 2);
        let tab = w.tabs[1].id;
        assert_eq!(w.active, tab);
        assert_eq!(
            actions,
            vec![
                EngineAction::Hide(opener),
                EngineAction::AdoptTab {
                    window,
                    tab,
                    pending: PendingTab(7),
                    background: false,
                },
            ]
        );
    }

    #[test]
    fn new_tab_requested_for_unknown_opener_does_nothing() {
        let (mut b, _, _) = one_window();
        let actions = apply(
            &mut b,
            &EngineEvent::NewTabRequested {
                opener: TabId(99),
                pending: PendingTab(1),
                background: false,
            },
        );
        assert!(actions.is_empty());
    }

    #[test]
    fn a_background_tab_request_adds_a_tab_beside_the_opener_without_activating_it() {
        let (mut b, window, opener) = one_window();
        dispatch(
            &mut b,
            &Command::NewTab {
                window,
                url: Some(url("https://z.example/")),
            },
        );
        dispatch(&mut b, &Command::ActivateTab(opener));
        let actions = apply(
            &mut b,
            &EngineEvent::NewTabRequested {
                opener,
                pending: PendingTab(7),
                background: true,
            },
        );
        let w = b.window(window).unwrap();
        assert_eq!(w.active, opener, "the opener stays active");
        assert_eq!(w.tabs.len(), 3);
        let new = w.tabs[1].id;
        assert_ne!(new, opener);
        assert_eq!(
            actions,
            vec![EngineAction::AdoptTab {
                window,
                tab: new,
                pending: PendingTab(7),
                background: true,
            }]
        );
        assert!(!w.is_selected(new));
    }

    #[test]
    fn a_foreground_tab_request_sits_beside_the_opener_and_takes_over() {
        let (mut b, window, opener) = one_window();
        dispatch(
            &mut b,
            &Command::NewTab {
                window,
                url: Some(url("https://z.example/")),
            },
        );
        dispatch(&mut b, &Command::ActivateTab(opener));
        let actions = apply(
            &mut b,
            &EngineEvent::NewTabRequested {
                opener,
                pending: PendingTab(8),
                background: false,
            },
        );
        let w = b.window(window).unwrap();
        let new = w.tabs[1].id;
        assert_eq!(w.active, new);
        assert_eq!(
            actions,
            vec![
                EngineAction::Hide(opener),
                EngineAction::AdoptTab {
                    window,
                    tab: new,
                    pending: PendingTab(8),
                    background: false,
                }
            ]
        );
    }

    #[test]
    fn a_new_window_request_opens_a_window_at_the_url() {
        let (mut b, _window, opener) = one_window();
        let actions = apply(
            &mut b,
            &EngineEvent::NewWindowRequested {
                opener,
                url: url("https://w.example/"),
            },
        );
        assert_eq!(b.windows.len(), 2);
        assert!(matches!(
            actions.as_slice(),
            [EngineAction::OpenWindow { url, .. }] if url.as_str() == "https://w.example/"
        ));
        let gone = apply(
            &mut b,
            &EngineEvent::NewWindowRequested {
                opener: TabId(999),
                url: url("https://w.example/"),
            },
        );
        assert!(gone.is_empty());
    }

    #[test]
    fn context_menu_and_clipboard_events_leave_the_model_alone() {
        let (mut b, _window, tab) = one_window();
        let before = format!("{:?}", b.windows);
        assert!(
            apply(
                &mut b,
                &EngineEvent::ContextMenuRequested {
                    tab,
                    position: Some((1.0, 2.0)),
                    context: PageContext::default(),
                },
            )
            .is_empty()
        );
        assert!(
            apply(
                &mut b,
                &EngineEvent::ClipboardImage(RgbaImage {
                    width: 1,
                    height: 1,
                    rgba: Arc::from([0, 0, 0, 0]),
                }),
            )
            .is_empty()
        );
        assert_eq!(format!("{:?}", b.windows), before);
    }

    /// A window with `opener`, a tab `opener` opened for a download, and a
    /// tab to its right.
    fn a_download_opened_a_tab(background: bool) -> (Browser, WindowId, TabId, TabId) {
        let (mut b, window, opener) = one_window();
        dispatch(
            &mut b,
            &Command::NewTab {
                window,
                url: Some(url("https://right.example/")),
            },
        );
        dispatch(&mut b, &Command::ActivateTab(opener));
        apply(
            &mut b,
            &EngineEvent::NewTabRequested {
                opener,
                pending: PendingTab(7),
                background,
            },
        );
        let tab = b.window(window).unwrap().tabs[1].id;
        (b, window, opener, tab)
    }

    #[test]
    fn a_tab_that_was_a_download_closes_and_its_opener_is_shown_again() {
        let (mut b, window, opener, tab) = a_download_opened_a_tab(false);
        assert_eq!(b.window(window).unwrap().active, tab);
        let actions = apply(&mut b, &EngineEvent::TabWasDownload { tab, opener });
        let w = b.window(window).unwrap();
        assert_eq!(w.active, opener, "the opener, not the tab to the right");
        assert_eq!(w.tabs.len(), 2);
        assert!(w.tab(tab).is_none());
        assert_eq!(
            actions,
            vec![
                EngineAction::Hide(tab),
                EngineAction::Show(opener),
                EngineAction::CloseTab(tab),
            ]
        );
        assert!(
            apply(&mut b, &EngineEvent::TabWasDownload { tab, opener }).is_empty(),
            "a tab that is gone"
        );
    }

    #[test]
    fn a_background_tab_that_was_a_download_leaves_the_active_tab_alone() {
        let (mut b, window, opener, tab) = a_download_opened_a_tab(true);
        let right = b.window(window).unwrap().tabs[2].id;
        dispatch(&mut b, &Command::ActivateTab(right));
        let actions = apply(&mut b, &EngineEvent::TabWasDownload { tab, opener });
        assert_eq!(b.window(window).unwrap().active, right);
        assert_eq!(actions, vec![EngineAction::CloseTab(tab)]);
    }

    #[test]
    fn the_only_tab_left_stays_though_it_was_a_download() {
        // Its opener was closed meanwhile: closing this one would quit.
        let (mut b, window, opener, tab) = a_download_opened_a_tab(false);
        let right = b.window(window).unwrap().tabs[2].id;
        dispatch(&mut b, &Command::CloseTab(opener));
        dispatch(&mut b, &Command::CloseTab(right));
        let actions = apply(&mut b, &EngineEvent::TabWasDownload { tab, opener });
        assert!(actions.is_empty());
        assert_eq!(b.window(window).unwrap().active, tab);
    }

    #[test]
    fn tab_closed_behaves_like_close_tab_command() {
        let (mut b, window, t1) = one_window();
        dispatch(
            &mut b,
            &Command::NewTab {
                window,
                url: Some(url("https://tab.example/")),
            },
        );
        let t2 = b.window(window).unwrap().active;
        let actions = apply(&mut b, &EngineEvent::TabClosed(t2));
        assert_eq!(
            actions,
            vec![EngineAction::CloseTab(t2), EngineAction::Show(t1)]
        );
        assert_eq!(b.window(window).unwrap().tabs.len(), 1);
    }

    #[test]
    fn a_warming_tab_is_no_visit_and_outlives_its_engine_tab() {
        let (mut b, _, _) = one_window();
        let tab = b.allocate_tab_id();
        let mut t = Tab::new(tab, url("https://warm.example/"));
        t.deferred = true;
        b.windows[0].tabs.push(t);
        assert!(!dispatch(&mut b, &Command::WarmTab(tab)).is_empty());
        apply(
            &mut b,
            &EngineEvent::TitleChanged {
                tab,
                title: "Warm".to_string(),
            },
        );
        assert!(
            apply(
                &mut b,
                &EngineEvent::LoadStateChanged {
                    tab,
                    state: LoadState::Complete,
                },
            )
            .is_empty()
        );
        assert!(b.history.entries().is_empty(), "a warm is not a visit");
        assert_eq!(b.tab(tab).unwrap().title, "Warm");
        // The page closed itself: the tab stays, deferred, warm over.
        assert!(apply(&mut b, &EngineEvent::TabClosed(tab)).is_empty());
        let t = b.tab(tab).unwrap();
        assert!(t.deferred && !t.warming && t.load == LoadState::Idle);
        // Crashed while warming: the engine's tab goes, and nothing is
        // marked crashed.
        dispatch(&mut b, &Command::WarmTab(tab));
        assert_eq!(
            apply(
                &mut b,
                &EngineEvent::TabCrashed {
                    tab,
                    reason: "gone".to_string(),
                },
            ),
            vec![EngineAction::CloseTab(tab)]
        );
        let t = b.tab(tab).unwrap();
        assert!(t.crashed.is_none() && t.deferred && !t.warming);
    }

    #[test]
    fn tab_crashed_keeps_tab_and_records_reason() {
        let (mut b, _, tab) = one_window();
        apply(
            &mut b,
            &EngineEvent::LoadStateChanged {
                tab,
                state: LoadState::Loading,
            },
        );
        apply(
            &mut b,
            &EngineEvent::TabCrashed {
                tab,
                reason: "script panicked".to_string(),
            },
        );
        let t = b.tab(tab).unwrap();
        assert_eq!(t.crashed.as_deref(), Some("script panicked"));
        assert_eq!(t.load, LoadState::Idle);
        assert_eq!(t.url.as_str(), "https://a.example/");
    }

    #[test]
    fn frame_ready_changes_nothing() {
        let (mut b, _, tab) = one_window();
        let before = b.windows.clone();
        assert!(apply(&mut b, &EngineEvent::FrameReady(tab)).is_empty());
        assert_eq!(b.windows, before);
    }

    #[test]
    fn engine_error_is_recorded() {
        let (mut b, _, _) = one_window();
        apply(
            &mut b,
            &EngineEvent::EngineError("lost backend".to_string()),
        );
        assert_eq!(b.engine_error.as_deref(), Some("lost backend"));
    }

    #[test]
    fn extensions_changed_replaces_the_list() {
        let (mut b, _, _) = one_window();
        let ext = Extension {
            id: "abc".to_string(),
            name: "Abc".to_string(),
            version: "1.0".to_string(),
            description: String::new(),
            enabled: true,
            icon: None,
            action_title: None,
            side_panel: false,
            commands: Vec::new(),
        };
        assert!(apply(&mut b, &EngineEvent::ExtensionsChanged(vec![ext.clone()])).is_empty());
        assert_eq!(b.extensions, vec![ext]);
        apply(&mut b, &EngineEvent::ExtensionsChanged(Vec::new()));
        assert!(b.extensions.is_empty());
    }

    #[test]
    fn tab_closed_echo_after_close_tab_command_is_a_no_op() {
        let (mut b, window, t1) = one_window();
        dispatch(
            &mut b,
            &Command::NewTab {
                window,
                url: Some(url("https://tab.example/")),
            },
        );
        let t2 = b.window(window).unwrap().active;
        let closed = dispatch(&mut b, &Command::CloseTab(t2));
        assert_eq!(
            closed,
            vec![EngineAction::CloseTab(t2), EngineAction::Show(t1)]
        );
        let before = b.windows.clone();
        assert!(apply(&mut b, &EngineEvent::TabClosed(t2)).is_empty());
        assert_eq!(b.windows, before);
    }

    #[test]
    fn tab_closed_echo_after_closing_last_tab_is_a_no_op() {
        let (mut b, window, t1) = one_window();
        let closed = dispatch(&mut b, &Command::CloseTab(t1));
        assert_eq!(
            closed,
            vec![
                EngineAction::CloseTab(t1),
                EngineAction::CloseWindow(window),
                EngineAction::Quit,
            ]
        );
        let before = b.windows.clone();
        assert!(apply(&mut b, &EngineEvent::TabClosed(t1)).is_empty());
        assert_eq!(b.windows, before);
        assert!(b.windows.is_empty());
    }

    #[test]
    fn tab_closed_for_unknown_tab_is_a_no_op() {
        let (mut b, _, _) = one_window();
        let before = b.windows.clone();
        assert!(apply(&mut b, &EngineEvent::TabClosed(TabId(99))).is_empty());
        assert_eq!(b.windows, before);
    }

    #[test]
    fn events_for_unknown_tabs_are_ignored() {
        let (mut b, _, _) = one_window();
        let before = b.windows.clone();
        apply(
            &mut b,
            &EngineEvent::TitleChanged {
                tab: TabId(99),
                title: "x".to_string(),
            },
        );
        assert_eq!(b.windows, before);
    }

    /// The engine refused a navigation to a blocked site before any
    /// request: the tab shows the block page for the address it was going
    /// to, over a blank page pushed behind it.
    #[test]
    fn a_navigation_the_engine_blocked_puts_the_tab_on_the_block_page() {
        let (mut b, _, tab) = one_window();
        b.blocked.add("b.example");
        let actions = apply(
            &mut b,
            &EngineEvent::NavigationBlocked {
                tab,
                url: url("https://b.example/p"),
            },
        );
        assert_eq!(
            actions,
            vec![EngineAction::Navigate {
                tab,
                url: url("about:blank"),
            }]
        );
        let t = b.tab(tab).unwrap();
        assert_eq!(t.url.as_str(), "https://b.example/p");
        assert_eq!(t.blocked.as_ref().unwrap().site, "b.example");
        assert_eq!(t.load, LoadState::Loading);
    }

    fn media_request(id: u64, origin: &str) -> MediaRequest {
        MediaRequest {
            id,
            origin: origin.to_string(),
            microphone: true,
            camera: false,
        }
    }

    fn zoom_link() -> Url {
        url("zoommtg://zoom.us/join?confno=1&pwd=x")
    }

    fn link_asked(b: &mut Browser, tab: TabId, link: &Url) -> Vec<EngineAction> {
        apply(
            b,
            &EngineEvent::ExternalLinkRequested {
                tab,
                url: link.clone(),
            },
        )
    }

    #[test]
    fn a_link_for_another_application_is_asked_about_once_while_the_question_is_up() {
        let (mut b, window, tab) = one_window();
        let link = zoom_link();
        assert_eq!(
            link_asked(&mut b, tab, &link),
            vec![EngineAction::AskExternalLink {
                window,
                tab,
                url: link.clone(),
            }]
        );
        // The page asks again (an iframe and a script, say) before the
        // answer: no second question.
        assert_eq!(link_asked(&mut b, tab, &link), Vec::new());
    }

    #[test]
    fn an_allowed_scheme_opens_without_asking_until_the_address_changes() {
        let (mut b, _, tab) = one_window();
        let link = zoom_link();
        link_asked(&mut b, tab, &link);
        assert_eq!(
            dispatch(
                &mut b,
                &Command::AnswerExternalLink {
                    tab,
                    url: link.clone(),
                    allow: true,
                },
            ),
            vec![EngineAction::OpenExternal(link.clone())]
        );
        assert_eq!(
            link_asked(&mut b, tab, &link),
            vec![EngineAction::OpenExternal(link.clone())]
        );
        // Another scheme is its own question.
        assert!(matches!(
            link_asked(&mut b, tab, &url("mailto:a@example.com")).as_slice(),
            [EngineAction::AskExternalLink { .. }]
        ));
        // The same address reported again keeps the answer; another one
        // drops it.
        apply(
            &mut b,
            &EngineEvent::UrlChanged {
                tab,
                url: url("https://a.example/"),
            },
        );
        assert_eq!(
            link_asked(&mut b, tab, &link),
            vec![EngineAction::OpenExternal(link.clone())]
        );
        apply(
            &mut b,
            &EngineEvent::UrlChanged {
                tab,
                url: url("https://b.example/"),
            },
        );
        assert!(matches!(
            link_asked(&mut b, tab, &link).as_slice(),
            [EngineAction::AskExternalLink { .. }]
        ));
    }

    #[test]
    fn a_refused_scheme_is_dropped_without_asking() {
        let (mut b, _, tab) = one_window();
        let link = zoom_link();
        link_asked(&mut b, tab, &link);
        assert_eq!(
            dispatch(
                &mut b,
                &Command::AnswerExternalLink {
                    tab,
                    url: link.clone(),
                    allow: false,
                },
            ),
            Vec::new()
        );
        assert_eq!(link_asked(&mut b, tab, &link), Vec::new());
    }

    #[test]
    fn an_answer_after_the_tab_moved_on_opens_what_was_asked_and_keeps_nothing() {
        let (mut b, _, tab) = one_window();
        let link = zoom_link();
        link_asked(&mut b, tab, &link);
        apply(
            &mut b,
            &EngineEvent::UrlChanged {
                tab,
                url: url("https://b.example/"),
            },
        );
        assert_eq!(
            dispatch(
                &mut b,
                &Command::AnswerExternalLink {
                    tab,
                    url: link.clone(),
                    allow: true,
                },
            ),
            vec![EngineAction::OpenExternal(link.clone())]
        );
        assert_eq!(b.tab(tab).unwrap().external, Default::default());
    }

    #[test]
    fn a_web_address_a_warming_tab_or_a_gone_tab_asks_nothing() {
        let (mut b, _, tab) = one_window();
        assert_eq!(
            link_asked(&mut b, tab, &url("https://zoom.us/j/1")),
            Vec::new()
        );
        assert_eq!(
            link_asked(&mut b, tab, &url("javascript:alert(1)")),
            Vec::new()
        );
        assert_eq!(link_asked(&mut b, TabId(999), &zoom_link()), Vec::new());
        b.tab_mut(tab).unwrap().warming = true;
        assert_eq!(link_asked(&mut b, tab, &zoom_link()), Vec::new());
        assert_eq!(b.tab(tab).unwrap().external, Default::default());
        // An answer for a tab that is gone opens nothing.
        assert_eq!(
            dispatch(
                &mut b,
                &Command::AnswerExternalLink {
                    tab: TabId(999),
                    url: zoom_link(),
                    allow: true,
                },
            ),
            Vec::new()
        );
    }

    #[test]
    fn a_page_asking_for_the_microphone_is_asked_about_in_its_window() {
        let (mut b, window, tab) = one_window();
        let request = media_request(7, "https://a.example");
        let actions = apply(
            &mut b,
            &EngineEvent::MediaAccessRequested {
                tab,
                request: request.clone(),
            },
        );
        assert_eq!(
            actions,
            vec![EngineAction::AskMediaAccess {
                window,
                tab,
                request,
            }]
        );
    }

    #[test]
    fn an_allowed_origin_is_answered_without_asking_and_a_refusal_asks_again() {
        let (mut b, _, tab) = one_window();
        let first = media_request(1, "https://a.example");
        // Blocked: nothing is kept, so the next request asks again.
        assert_eq!(
            dispatch(
                &mut b,
                &Command::AnswerMediaAccess {
                    tab,
                    request: first.clone(),
                    allow: false,
                },
            ),
            vec![EngineAction::AnswerMediaAccess {
                tab,
                request: 1,
                allow: false,
            }]
        );
        let second = media_request(2, "https://a.example");
        assert!(matches!(
            apply(
                &mut b,
                &EngineEvent::MediaAccessRequested {
                    tab,
                    request: second.clone(),
                },
            )
            .as_slice(),
            [EngineAction::AskMediaAccess { .. }]
        ));
        // Allowed: the engine is told, and the origin is not asked again.
        assert_eq!(
            dispatch(
                &mut b,
                &Command::AnswerMediaAccess {
                    tab,
                    request: second,
                    allow: true,
                },
            ),
            vec![EngineAction::AnswerMediaAccess {
                tab,
                request: 2,
                allow: true,
            }]
        );
        assert_eq!(
            apply(
                &mut b,
                &EngineEvent::MediaAccessRequested {
                    tab,
                    request: media_request(3, "https://a.example"),
                },
            ),
            vec![EngineAction::AnswerMediaAccess {
                tab,
                request: 3,
                allow: true,
            }]
        );
        // Another origin, and the camera for the same one, still ask.
        assert!(matches!(
            apply(
                &mut b,
                &EngineEvent::MediaAccessRequested {
                    tab,
                    request: media_request(4, "https://b.example"),
                },
            )
            .as_slice(),
            [EngineAction::AskMediaAccess { .. }]
        ));
        let camera = MediaRequest {
            camera: true,
            ..media_request(5, "https://a.example")
        };
        assert!(matches!(
            apply(
                &mut b,
                &EngineEvent::MediaAccessRequested {
                    tab,
                    request: camera
                }
            )
            .as_slice(),
            [EngineAction::AskMediaAccess { .. }]
        ));
    }

    #[test]
    fn a_media_request_nobody_can_answer_is_refused_or_dropped() {
        let (mut b, _, tab) = one_window();
        // A restored tab loading out of sight asks nobody.
        with_tab(&mut b, tab, |t| t.warming = true);
        assert_eq!(
            apply(
                &mut b,
                &EngineEvent::MediaAccessRequested {
                    tab,
                    request: media_request(1, "https://a.example"),
                },
            ),
            vec![EngineAction::AnswerMediaAccess {
                tab,
                request: 1,
                allow: false,
            }]
        );
        // A tab that is gone: the engine dropped the request with it.
        let gone = TabId(9_999);
        assert!(
            apply(
                &mut b,
                &EngineEvent::MediaAccessRequested {
                    tab: gone,
                    request: media_request(2, "https://a.example"),
                },
            )
            .is_empty()
        );
        assert!(
            dispatch(
                &mut b,
                &Command::AnswerMediaAccess {
                    tab: gone,
                    request: media_request(2, "https://a.example"),
                    allow: true,
                },
            )
            .is_empty()
        );
        assert!(
            !b.media_grants
                .covers(&media_request(2, "https://a.example"))
        );
    }

    #[test]
    fn a_navigation_blocked_for_an_unknown_tab_does_nothing() {
        let (mut b, _, _) = one_window();
        b.blocked.add("b.example");
        let other = TabId(9_999);
        let actions = apply(
            &mut b,
            &EngineEvent::NavigationBlocked {
                tab: other,
                url: url("https://b.example/p"),
            },
        );
        assert!(actions.is_empty());
    }

    /// The engine's list can be behind the model's: a site unblocked
    /// meanwhile is loaded after all.
    #[test]
    fn a_navigation_blocked_for_a_site_no_longer_blocked_is_loaded_after_all() {
        let (mut b, _, tab) = one_window();
        let actions = apply(
            &mut b,
            &EngineEvent::NavigationBlocked {
                tab,
                url: url("https://b.example/"),
            },
        );
        assert_eq!(
            actions,
            vec![EngineAction::Navigate {
                tab,
                url: url("https://b.example/"),
            }]
        );
        assert!(b.tab(tab).unwrap().blocked.is_none());
    }

    /// Blocks `b.example` and navigates the tab there: the block page is
    /// up, the blank page behind it is loading.
    fn on_block_page(b: &mut Browser, tab: TabId) {
        b.blocked.add("b.example");
        dispatch(
            b,
            &Command::Navigate {
                tab,
                url: url("https://b.example/"),
            },
        );
        assert!(b.tab(tab).unwrap().blocked.is_some());
    }

    #[test]
    fn the_blank_page_behind_a_block_page_leaves_the_tab_alone() {
        let (mut b, _, tab) = one_window();
        b.tab_mut(tab).unwrap().title = "Before".to_string();
        on_block_page(&mut b, tab);

        let actions = apply(
            &mut b,
            &EngineEvent::UrlChanged {
                tab,
                url: url("about:blank"),
            },
        );
        assert!(actions.is_empty());
        let t = b.tab(tab).unwrap();
        assert_eq!(t.url.as_str(), "https://b.example/");
        assert!(t.blocked.is_some());

        let actions = apply(
            &mut b,
            &EngineEvent::TitleChanged {
                tab,
                title: "about:blank".to_string(),
            },
        );
        assert!(actions.is_empty());
        assert!(b.tab(tab).unwrap().title.is_empty());

        let favicon = Favicon {
            width: 1,
            height: 1,
            rgba: Arc::from(vec![0, 0, 0, 255]),
        };
        let actions = apply(&mut b, &EngineEvent::FaviconChanged { tab, favicon });
        assert!(actions.is_empty());
        assert!(b.tab(tab).unwrap().favicon.is_none());

        let actions = apply(
            &mut b,
            &EngineEvent::LoadStateChanged {
                tab,
                state: LoadState::Complete,
            },
        );
        assert!(actions.is_empty());
        assert!(
            b.history
                .entries()
                .iter()
                .all(|e| e.url.host_str() != Some("b.example"))
        );
    }

    #[test]
    fn going_back_from_a_block_page_clears_it() {
        let (mut b, _, tab) = one_window();
        on_block_page(&mut b, tab);
        let actions = apply(
            &mut b,
            &EngineEvent::UrlChanged {
                tab,
                url: url("https://a.example/"),
            },
        );
        assert!(actions.is_empty());
        let t = b.tab(tab).unwrap();
        assert_eq!(t.url.as_str(), "https://a.example/");
        assert!(t.blocked.is_none());
    }

    /// A redirect onto a blocked site that the engine's hook let through
    /// is blocked by the model, and its entry replaced.
    #[test]
    fn a_url_change_onto_a_blocked_site_is_blocked_again() {
        let (mut b, _, tab) = one_window();
        b.blocked.add("b.example");
        let actions = apply(
            &mut b,
            &EngineEvent::UrlChanged {
                tab,
                url: url("https://m.b.example/r"),
            },
        );
        assert_eq!(actions, vec![EngineAction::ReplaceWithBlank(tab)]);
        let t = b.tab(tab).unwrap();
        assert_eq!(t.blocked.as_ref().unwrap().site, "b.example");
        assert_eq!(t.url.as_str(), "https://m.b.example/r");
    }

    /// Open the extension "ext"'s `page` in the panel of `tab`, or of
    /// `window`, and return its view.
    fn open_panel(b: &mut Browser, window: WindowId, tab: Option<TabId>, page: &str) -> TabId {
        let actions = apply(
            b,
            &EngineEvent::ExtensionRequest {
                token: 0,
                extension: "ext".to_string(),
                request: ExtensionRequest::OpenSidePanel {
                    window,
                    tab,
                    page: page.to_string(),
                },
            },
        );
        let EngineAction::CreateView { view, .. } = actions[0] else {
            panic!("OpenSidePanel returns CreateView: {actions:?}");
        };
        view
    }

    #[test]
    fn a_panel_view_that_closed_or_crashed_leaves_the_model_and_asks_the_engine_nothing() {
        let (mut b, window, tab) = one_window();
        let for_window = open_panel(&mut b, window, None, "window.html");
        let for_tab = open_panel(&mut b, window, Some(tab), "tab.html");
        // The panel's page called `window.close()`.
        assert!(apply(&mut b, &EngineEvent::TabClosed(for_tab)).is_empty());
        assert!(b.tab(tab).unwrap().panel.is_none());
        assert_eq!(
            b.window(window).unwrap().shown_panel().map(|p| p.view),
            Some(for_window)
        );
        // The panel's page crashed: no crash panel, no tab touched.
        assert!(
            apply(
                &mut b,
                &EngineEvent::TabCrashed {
                    tab: for_window,
                    reason: "gone".to_string(),
                },
            )
            .is_empty()
        );
        let w = b.window(window).unwrap();
        assert_eq!(w.shown_panel(), None);
        assert_eq!(w.tabs.len(), 1);
        assert!(w.tabs[0].crashed.is_none());
        // The engine's echo of a view the model closed is nothing.
        let view = open_panel(&mut b, window, None, "again.html");
        assert_eq!(
            dispatch(&mut b, &Command::CloseSidePanel { window }),
            vec![EngineAction::CloseView { window, view }]
        );
        let before = b.windows.clone();
        assert!(apply(&mut b, &EngineEvent::TabClosed(view)).is_empty());
        assert_eq!(b.windows, before);
    }

    #[test]
    fn the_window_whose_panel_closed_or_crashed_is_found_before_apply_drops_it() {
        let (mut b, window, tab) = one_window();
        let for_window = open_panel(&mut b, window, None, "window.html");
        let for_tab = open_panel(&mut b, window, Some(tab), "tab.html");
        let closed = EngineEvent::TabClosed(for_tab);
        let crashed = EngineEvent::TabCrashed {
            tab: for_window,
            reason: "gone".to_string(),
        };
        // Asked while the model still has the panels.
        assert_eq!(window_losing_panel(&b, &closed), Some(window));
        assert_eq!(window_losing_panel(&b, &crashed), Some(window));
        // A tab, a view no panel has, and other events name no panel.
        assert_eq!(window_losing_panel(&b, &EngineEvent::TabClosed(tab)), None);
        assert_eq!(
            window_losing_panel(&b, &EngineEvent::TabClosed(TabId(999))),
            None
        );
        assert_eq!(
            window_losing_panel(&b, &EngineEvent::FrameReady(for_window)),
            None
        );
        // Once applied, the panel is gone and so is the answer.
        assert!(apply(&mut b, &closed).is_empty());
        assert_eq!(window_losing_panel(&b, &closed), None);
    }

    #[test]
    fn a_panel_view_is_no_tab_to_events_commands_requests_or_the_session() {
        let (mut b, window, tab) = one_window();
        let session = crate::session::Session::capture(&b, &|_| None);
        let view = open_panel(&mut b, window, None, "panel.html");
        let before = b.windows.clone();
        // What the panel's page reports changes no tab and is no visit.
        for event in [
            EngineEvent::UrlChanged {
                tab: view,
                url: url("https://panel.example/"),
            },
            EngineEvent::TitleChanged {
                tab: view,
                title: "Panel".to_string(),
            },
            EngineEvent::LoadStateChanged {
                tab: view,
                state: LoadState::Complete,
            },
            EngineEvent::HistoryChanged {
                tab: view,
                can_go_back: true,
                can_go_forward: false,
            },
            EngineEvent::FrameReady(view),
        ] {
            assert!(apply(&mut b, &event).is_empty(), "{event:?}");
        }
        assert_eq!(b.windows, before);
        assert!(b.history.is_empty());
        // Commands that name a tab do nothing with it.
        for command in [
            Command::CloseTab(view),
            Command::ActivateTab(view),
            Command::Reload(view),
            Command::CloseTabs(vec![view]),
            Command::MoveTabs {
                tabs: vec![view],
                index: 0,
            },
        ] {
            assert!(dispatch(&mut b, &command).is_empty(), "{command:?}");
        }
        assert_eq!(b.windows, before);
        assert!(b.closed_tabs.is_empty());
        // An extension naming it as a tab is told there is none.
        assert_eq!(
            apply(
                &mut b,
                &EngineEvent::ExtensionRequest {
                    token: 1,
                    extension: "ext".to_string(),
                    request: ExtensionRequest::ActivateTab(view),
                },
            ),
            vec![EngineAction::ExtensionReply {
                token: 1,
                reply: ExtensionReply::Refused(format!("No tab with id: {}.", view.0)),
            }]
        );
        // The session file knows tabs and folders, not panels.
        assert_eq!(crate::session::Session::capture(&b, &|_| None), session);
        assert_eq!(b.window(window).unwrap().active, tab);
    }

    #[test]
    fn a_tab_a_panel_opens_goes_to_the_end_of_the_panels_window() {
        let (mut b, window, t1) = one_window();
        dispatch(
            &mut b,
            &Command::NewTab {
                window,
                url: Some(url("https://tab.example/")),
            },
        );
        let t2 = b.window(window).unwrap().active;
        dispatch(&mut b, &Command::ActivateTab(t1));
        let view = open_panel(&mut b, window, None, "panel.html");
        let actions = apply(
            &mut b,
            &EngineEvent::NewTabRequested {
                opener: view,
                pending: PendingTab(4),
                background: false,
            },
        );
        let w = b.window(window).unwrap();
        let new = w.active;
        assert_eq!(
            w.tabs.iter().map(|t| t.id).collect::<Vec<_>>(),
            vec![t1, t2, new]
        );
        assert_eq!(
            actions,
            vec![
                EngineAction::Hide(t1),
                EngineAction::AdoptTab {
                    window,
                    tab: new,
                    pending: PendingTab(4),
                    background: false,
                },
            ]
        );
        // A new window from the panel opens too.
        let actions = apply(
            &mut b,
            &EngineEvent::NewWindowRequested {
                opener: view,
                url: url("https://w.example/"),
            },
        );
        assert!(matches!(
            actions.as_slice(),
            [EngineAction::OpenWindow { url, .. }] if url.as_str() == "https://w.example/"
        ));
        // A view nobody knows still opens nothing.
        assert!(
            apply(
                &mut b,
                &EngineEvent::NewTabRequested {
                    opener: TabId(99),
                    pending: PendingTab(5),
                    background: false,
                },
            )
            .is_empty()
        );
    }
}
