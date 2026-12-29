//! Windows, tabs, and the identifiers that cross crate boundaries.

use std::path::PathBuf;
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use url::Url;

use crate::blocked::{BlockedPage, BlockedSites};
use crate::bookmarks::Bookmarks;
use crate::default_browser::DefaultBrowser;
use crate::download::Downloads;
use crate::extension::{Extension, SidePanel};
use crate::history::History;
use crate::launch::LaunchData;
use crate::load_failure::LoadFailure;
use crate::media::MediaGrants;
use crate::profile::{DEFAULT_PROFILE_NAME, Profile, ProfileEntry};
use crate::session::Session;
use crate::settings::Settings;
use crate::update::{Channel, UpdateStatus};
use crate::zoom::SiteZoom;

/// Identifies a browser window. Allocated by [`Browser`]; engine ids never
/// leave the engine crate.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct WindowId(pub u64);

/// Identifies a tab. Allocated by [`Browser`]; engine ids never leave the
/// engine crate.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct TabId(pub u64);

/// Identifies a folder of tabs in a window's strip. Allocated by
/// [`Browser`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct FolderId(pub u64);

/// A named folder of tabs in the strip. Its tabs sit together in the
/// window's tab order; collapsed, the strip shows the folder alone and a
/// click lists its tabs; expanded, its tabs follow it in the strip.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Folder {
    pub id: FolderId,
    pub name: String,
    pub expanded: bool,
    /// The picture on the folder's chip.
    pub icon: FolderIcon,
}

/// The picture on a folder's chip, picked where the folder is named.
/// Stored by its kebab-case name (`icon = "map-pin"`). The chrome has a
/// drawing for each; [`FolderIcon::ALL`] is the palette it offers, in
/// rows of [`FolderIcon::COLUMNS`], the default first.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum FolderIcon {
    #[default]
    Folder,
    Home,
    Briefcase,
    Book,
    Bookmark,
    Star,
    Heart,
    Flag,
    Code,
    Terminal,
    Lock,
    Zap,
    Mail,
    Message,
    Calendar,
    Clock,
    Music,
    Film,
    Image,
    Cart,
    Gift,
    Coffee,
    MapPin,
    Globe,
}

impl FolderIcon {
    /// How many icons the palette shows in a row.
    pub const COLUMNS: usize = 8;

    /// The palette, row by row; the default is its top left.
    pub const ALL: [FolderIcon; 24] = [
        FolderIcon::Folder,
        FolderIcon::Home,
        FolderIcon::Briefcase,
        FolderIcon::Book,
        FolderIcon::Bookmark,
        FolderIcon::Star,
        FolderIcon::Heart,
        FolderIcon::Flag,
        FolderIcon::Code,
        FolderIcon::Terminal,
        FolderIcon::Lock,
        FolderIcon::Zap,
        FolderIcon::Mail,
        FolderIcon::Message,
        FolderIcon::Calendar,
        FolderIcon::Clock,
        FolderIcon::Music,
        FolderIcon::Film,
        FolderIcon::Image,
        FolderIcon::Cart,
        FolderIcon::Gift,
        FolderIcon::Coffee,
        FolderIcon::MapPin,
        FolderIcon::Globe,
    ];

    /// What the icon is called under the pointer.
    pub fn label(self) -> &'static str {
        match self {
            FolderIcon::Folder => "Folder",
            FolderIcon::Home => "Home",
            FolderIcon::Briefcase => "Briefcase",
            FolderIcon::Book => "Book",
            FolderIcon::Bookmark => "Bookmark",
            FolderIcon::Star => "Star",
            FolderIcon::Heart => "Heart",
            FolderIcon::Flag => "Flag",
            FolderIcon::Code => "Code",
            FolderIcon::Terminal => "Terminal",
            FolderIcon::Lock => "Lock",
            FolderIcon::Zap => "Lightning",
            FolderIcon::Mail => "Mail",
            FolderIcon::Message => "Message",
            FolderIcon::Calendar => "Calendar",
            FolderIcon::Clock => "Clock",
            FolderIcon::Music => "Music",
            FolderIcon::Film => "Film",
            FolderIcon::Image => "Picture",
            FolderIcon::Cart => "Shopping",
            FolderIcon::Gift => "Gift",
            FolderIcon::Coffee => "Coffee",
            FolderIcon::MapPin => "Place",
            FolderIcon::Globe => "Globe",
        }
    }
}

/// One thing in the strip, in order: a tab outside any folder, or a
/// folder with the tabs in it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StripItem {
    Tab(TabId),
    Folder { folder: FolderId, tabs: Vec<TabId> },
}

/// Where a tab is in its page load.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LoadState {
    #[default]
    Idle,
    Loading,
    Complete,
}

/// A decoded image, straight RGBA8, row-major, top-left origin: a
/// favicon, or an image copied to the clipboard. The pixels sit behind an
/// `Arc` so a renderer can tell a new image from the one it already
/// uploaded by pointer, without hashing the pixels every frame.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RgbaImage {
    pub width: u32,
    pub height: u32,
    pub rgba: Arc<[u8]>,
}

/// A tab's icon.
pub type Favicon = RgbaImage;

/// The key a site's settings (its favicon, its zoom level) are kept
/// under: the host, in lower case. `None` for an address without one.
pub fn site_key(url: &Url) -> Option<String> {
    url.host_str()
        .filter(|h| !h.is_empty())
        .map(str::to_ascii_lowercase)
}

/// The empty page every engine shows without a request.
pub fn about_blank() -> Url {
    Url::parse("about:blank").expect("about:blank parses")
}

/// One page shown as a tab.
#[derive(Clone, Debug, PartialEq)]
pub struct Tab {
    pub id: TabId,
    pub url: Url,
    pub title: String,
    pub favicon: Option<Favicon>,
    pub load: LoadState,
    pub can_go_back: bool,
    pub can_go_forward: bool,
    pub status: String,
    /// `Some(reason)` after the engine reported this tab's content crashed.
    /// The tab stays in the model so its URL is not lost; the UI shows an
    /// error panel with a reload button instead of page content.
    pub crashed: Option<String>,
    /// The engine said this tab's page has stopped answering
    /// (`EngineEvent::TabUnresponsive`): the chrome offers to wait or
    /// to stop it. Cleared by the engine's word, a crash, a reload, a
    /// navigation, and the user's answer.
    pub unresponsive: bool,
    /// The folder this tab is in, if any.
    pub folder: Option<FolderId>,
    /// The page's zoom level in percent (`crate::zoom`), shared by every
    /// tab on the same host.
    pub zoom: u16,
    /// A tab that is not on show and has no engine tab of its own, except
    /// the hidden one a warm may have made (`warming`). Its engine tab is
    /// made when it is shown, or the warm's tab is shown instead. Restored
    /// tabs and slept ones (`slept` tells them apart) are both deferred.
    /// Never the active tab.
    pub deferred: bool,
    /// A deferred tab the engine is loading out of sight for its title
    /// and favicon (`Command::WarmTab`); the engine's tab goes again
    /// once they are in (`Command::WarmDone`), or stays and is shown if
    /// the user gets there first. Only ever set with `deferred`.
    pub warming: bool,
    /// The engine has been asked whether this tab may sleep
    /// (`EngineAction::AskSleep`) and has not answered. Cleared by the
    /// answer, by the tab being shown, and by a navigation.
    pub asking_sleep: bool,
    /// This tab was put to sleep: with `deferred` it is asleep (no engine
    /// tab; it reloads when shown), without it the tab has been woken and
    /// the chrome says memory was saved. Not in the session: a restored
    /// tab is not a slept one. Cleared when the tab is next put behind
    /// another, or navigates once its waking load is over (`woke`).
    pub slept: bool,
    /// A slept tab's first load after waking has completed. Until then a
    /// change of address is the wake's own (a redirect, say) and keeps
    /// `slept`.
    pub woke: bool,
    /// The block page this tab shows instead of its page: its site is
    /// blocked on this profile. `url` keeps the attempted address, so the
    /// address bar says where the user tried to go; the engine shows
    /// `about:blank` behind the chrome's page.
    pub blocked: Option<BlockedPage>,
    /// The load that failed, whose error page the chrome paints in the
    /// page's place (`EngineEvent::LoadFailed`). It stays, like the page
    /// before a navigation does, until another page arrives
    /// (`UrlChanged`): a retry that fails again, the engine's own
    /// included, changes nothing on screen.
    pub failed: Option<LoadFailure>,
    /// The side panel an extension opened for this tab alone: shown
    /// while the tab is active, in place of the window's.
    pub panel: Option<SidePanel>,
    /// The microphone and the camera, while the page is using them:
    /// the strip marks the tab (`EngineEvent::MediaCaptureChanged`).
    pub capture: crate::media::MediaCapture,
    /// What the user said about the links for another application this
    /// tab's page asked to open, by scheme (`crate::external`). Cleared
    /// when the tab's address changes.
    pub external: crate::external::ExternalAnswers,
    /// The address this tab's page was last counted at as a visit in the
    /// history, or came back with (a restored tab, a tab moved to another
    /// window): a load that completes there again, a reload or a wake, is
    /// the same visit and not another. Cleared when the tab goes to
    /// another address, whatever becomes of that one ([`Tab::leave_for`]).
    pub visited: Option<Url>,
}

impl Tab {
    pub fn new(id: TabId, url: Url) -> Tab {
        Tab {
            id,
            url,
            title: String::new(),
            favicon: None,
            load: LoadState::Idle,
            can_go_back: false,
            can_go_forward: false,
            status: String::new(),
            crashed: None,
            unresponsive: false,
            folder: None,
            zoom: 100,
            deferred: false,
            warming: false,
            asking_sleep: false,
            slept: false,
            woke: false,
            blocked: None,
            failed: None,
            panel: None,
            capture: crate::media::MediaCapture::default(),
            external: crate::external::ExternalAnswers::default(),
            visited: None,
        }
    }

    /// Show the block page `page` instead of the page: the title and
    /// favicon of the page before go with it (the strip and the address
    /// bar show the attempted address), the URL stays.
    pub fn block(&mut self, page: BlockedPage) {
        self.blocked = Some(page);
        self.failed = None;
        self.title.clear();
        self.favicon = None;
    }

    /// Show the error page for `failure` instead of the page. The tab is
    /// named after the site that did not load. A tab warming out of sight
    /// keeps the title and favicon its session gave it.
    pub fn fail(&mut self, failure: LoadFailure) {
        self.leave_for(&failure.url);
        self.url = failure.url.clone();
        if !self.warming {
            self.title = failure.host().unwrap_or_default().to_string();
            self.favicon = None;
        }
        self.failed = Some(failure);
    }

    /// The tab is at `url` now: a visit counted at another address is
    /// over, so coming back to that one is a new visit.
    pub(crate) fn leave_for(&mut self, url: &Url) {
        if self.visited.as_ref().is_some_and(|at| at != url) {
            self.visited = None;
        }
    }

    /// The text to show in the tab strip: the page title, or the URL until
    /// a title arrives.
    pub fn display_title(&self) -> &str {
        if self.title.is_empty() {
            self.url.as_str()
        } else {
            &self.title
        }
    }
}

/// The find bar's state in a window: what is searched for, and where
/// the engine says the active tab stands ("3 of 41").
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FindState {
    pub text: String,
    pub match_case: bool,
    /// The active match's ordinal, from 1; 0 before any result.
    pub current: u32,
    pub total: u32,
}

/// A browser window. Invariants: a window always has at least one tab,
/// `active` names one of them, and `selected` holds `active` plus any other
/// tabs of this window the user added to the selection (Ctrl-click,
/// Shift-click). Closing the last tab closes the window.
#[derive(Clone, Debug, PartialEq)]
pub struct Window {
    pub id: WindowId,
    pub tabs: Vec<Tab>,
    pub active: TabId,
    pub selected: Vec<TabId>,
    /// The window fills the screen and shows no chrome, only the page.
    pub fullscreen: bool,
    /// The folders of this window's strip, in the order they were made.
    /// Every folder has at least one tab; a folder whose last tab goes
    /// goes with it.
    pub folders: Vec<Folder>,
    /// The find bar, while it is open.
    pub find: Option<FindState>,
    /// The side panel an extension opened for the whole window: shown on
    /// every tab that has none of its own. Like the find bar it is not
    /// part of the session.
    pub panel: Option<SidePanel>,
}

impl Window {
    /// A window with one tab, which is active and selected.
    pub fn with_tab(id: WindowId, tab: Tab) -> Window {
        let active = tab.id;
        Window {
            id,
            tabs: vec![tab],
            active,
            selected: vec![active],
            fullscreen: false,
            folders: Vec::new(),
            find: None,
            panel: None,
        }
    }

    /// The side panel this window shows: the active tab's, else the
    /// window's.
    pub fn shown_panel(&self) -> Option<&SidePanel> {
        self.tab(self.active)
            .and_then(|t| t.panel.as_ref())
            .or(self.panel.as_ref())
    }

    /// Whether `view` is the view of any panel in this window, shown or
    /// not.
    pub fn has_panel_view(&self, view: TabId) -> bool {
        self.panels().any(|p| p.view == view)
    }

    /// Every panel in this window: its tabs' in strip order, then its
    /// own.
    pub(crate) fn panels(&self) -> impl Iterator<Item = &SidePanel> {
        self.tabs
            .iter()
            .filter_map(|t| t.panel.as_ref())
            .chain(self.panel.as_ref())
    }

    /// Take the panel whose view is `view` out of this window, wherever
    /// it is.
    pub(crate) fn take_panel_view(&mut self, view: TabId) -> Option<SidePanel> {
        if self.panel.as_ref().is_some_and(|p| p.view == view) {
            return self.panel.take();
        }
        self.tabs
            .iter_mut()
            .find(|t| t.panel.as_ref().is_some_and(|p| p.view == view))
            .and_then(|t| t.panel.take())
    }

    pub fn folder(&self, id: FolderId) -> Option<&Folder> {
        self.folders.iter().find(|f| f.id == id)
    }

    pub fn folder_mut(&mut self, id: FolderId) -> Option<&mut Folder> {
        self.folders.iter_mut().find(|f| f.id == id)
    }

    /// The tabs in folder `id`, in strip order.
    pub fn folder_tabs(&self, id: FolderId) -> Vec<TabId> {
        self.tabs
            .iter()
            .filter(|t| t.folder == Some(id))
            .map(|t| t.id)
            .collect()
    }

    /// The strip as drawn: tabs outside folders on their own, and each
    /// folder, where its first tab is, with all its tabs.
    pub fn strip_items(&self) -> Vec<StripItem> {
        let mut items = Vec::new();
        let mut seen: Vec<FolderId> = Vec::new();
        for tab in &self.tabs {
            match tab.folder {
                Some(folder) if self.folder(folder).is_some() => {
                    if !seen.contains(&folder) {
                        seen.push(folder);
                        items.push(StripItem::Folder {
                            folder,
                            tabs: self.folder_tabs(folder),
                        });
                    }
                }
                _ => items.push(StripItem::Tab(tab.id)),
            }
        }
        items
    }

    /// The next free name in the sequence "Folder A", "Folder B", ...,
    /// "Folder Z", "Folder AA", ...
    pub fn suggested_folder_name(&self) -> String {
        (1u32..)
            .map(|n| format!("Folder {}", letters(n)))
            .find(|name| !self.folders.iter().any(|f| f.name == *name))
            .expect("the sequence is unbounded")
    }

    /// Put the tabs of folder `id` together, where the first of them is.
    pub(crate) fn gather_folder(&mut self, id: FolderId) {
        let Some(first) = self.tabs.iter().position(|t| t.folder == Some(id)) else {
            return;
        };
        let mut members = Vec::new();
        let mut rest = Vec::new();
        for tab in self.tabs.drain(..) {
            if tab.folder == Some(id) {
                members.push(tab);
            } else {
                rest.push(tab);
            }
        }
        let at = first.min(rest.len());
        rest.splice(at..at, members);
        self.tabs = rest;
    }

    /// Drop folders with no tabs left, and the folder of a tab whose
    /// folder is gone.
    pub(crate) fn prune_folders(&mut self) {
        let tabs = &self.tabs;
        self.folders
            .retain(|f| tabs.iter().any(|t| t.folder == Some(f.id)));
        let folders = &self.folders;
        for tab in &mut self.tabs {
            if tab
                .folder
                .is_some_and(|id| !folders.iter().any(|f| f.id == id))
            {
                tab.folder = None;
            }
        }
    }

    pub fn is_selected(&self, tab: TabId) -> bool {
        self.selected.contains(&tab)
    }

    /// The selected tabs in strip order. Always includes the active tab.
    pub fn selection(&self) -> Vec<TabId> {
        self.tabs
            .iter()
            .map(|t| t.id)
            .filter(|id| self.selected.contains(id))
            .collect()
    }

    /// Make `tab` (which must be one of this window's tabs) the only
    /// selected tab. Does not change the active tab.
    pub(crate) fn select_only(&mut self, tab: TabId) {
        self.selected.clear();
        self.selected.push(tab);
    }
    pub fn index_of(&self, tab: TabId) -> Option<usize> {
        self.tabs.iter().position(|t| t.id == tab)
    }

    pub fn tab(&self, tab: TabId) -> Option<&Tab> {
        self.tabs.iter().find(|t| t.id == tab)
    }

    pub fn tab_mut(&mut self, tab: TabId) -> Option<&mut Tab> {
        self.tabs.iter_mut().find(|t| t.id == tab)
    }

    /// Index of the active tab. Panics only if the window invariant is broken.
    pub fn active_index(&self) -> usize {
        self.index_of(self.active)
            .expect("window invariant: active tab is one of the window's tabs")
    }

    pub fn active_tab(&self) -> &Tab {
        &self.tabs[self.active_index()]
    }

    /// Put `tab` right after `anchor` in the strip, in `anchor`'s folder
    /// (a page's new tab sits beside the page that opened it); at the end,
    /// outside any folder, if `anchor` is not here.
    pub(crate) fn insert_tab_after(&mut self, anchor: TabId, mut tab: Tab) {
        match self.tabs.iter().position(|t| t.id == anchor) {
            Some(index) => {
                tab.folder = self.tabs[index].folder;
                self.tabs.insert(index + 1, tab);
            }
            None => {
                tab.folder = None;
                self.tabs.push(tab);
            }
        }
    }

    /// Put `tab` right of the active tab, in its folder. A collapsed
    /// folder shows as one chip, so there the tab goes after the whole
    /// folder, outside it, where it can be seen.
    pub(crate) fn insert_tab_after_active(&mut self, mut tab: Tab) {
        let collapsed = self
            .active_tab()
            .folder
            .filter(|id| self.folder(*id).is_some_and(|f| !f.expanded));
        match collapsed.and_then(|id| self.tabs.iter().rposition(|t| t.folder == Some(id))) {
            Some(last) => {
                tab.folder = None;
                self.tabs.insert(last + 1, tab);
            }
            None => self.insert_tab_after(self.active, tab),
        }
    }

    /// Put `tab` back at `index`, or as near as the strip now allows: at
    /// the end of a shorter strip, and at the nearer end of `folder` when
    /// that is still here and `index` is no longer in it. With `folder`
    /// gone (or `None`) the tab is loose, unless both its neighbours are
    /// in one folder. A folder it lands in is expanded, to show it.
    pub(crate) fn insert_tab_back(&mut self, index: usize, folder: Option<FolderId>, mut tab: Tab) {
        let in_folder = |t: &Tab| folder.is_some() && t.folder == folder;
        let run = self
            .tabs
            .iter()
            .position(in_folder)
            .zip(self.tabs.iter().rposition(in_folder));
        let at = match run {
            Some((first, last)) => {
                tab.folder = folder;
                index.clamp(first, last + 1)
            }
            None => {
                let at = index.min(self.tabs.len());
                tab.folder = folder_between(&self.tabs, at);
                at
            }
        };
        if let Some(f) = tab.folder.and_then(|id| self.folder_mut(id)) {
            f.expanded = true;
        }
        self.tabs.insert(at, tab);
    }
}

/// The folder a tab put at `index` of `tabs` lands in: the one both its
/// neighbours share, if they do.
pub(crate) fn folder_between(tabs: &[Tab], index: usize) -> Option<FolderId> {
    let before = tabs.get(index.checked_sub(1)?)?.folder;
    before.filter(|_| tabs.get(index).is_some_and(|after| after.folder == before))
}

/// A tab the user closed: its address, and where it was, for "Reopen
/// closed tab" to put it back.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClosedTab {
    pub url: Url,
    /// The window it was in; `None` when that is not known (a session
    /// file that does not say).
    pub window: Option<WindowId>,
    /// Its place in that window's strip at the moment it closed.
    pub index: usize,
    /// The folder it was in.
    pub folder: Option<FolderId>,
}

/// `1` → "A", `26` → "Z", `27` → "AA", like spreadsheet columns.
fn letters(mut n: u32) -> String {
    let mut out = Vec::new();
    while n > 0 {
        n -= 1;
        out.push(b'A' + (n % 26) as u8);
        n /= 26;
    }
    out.reverse();
    String::from_utf8(out).expect("ASCII letters")
}

/// The whole browser state for one process (one profile).
#[derive(Debug)]
pub struct Browser {
    pub profile: Profile,
    pub settings: Settings,
    pub windows: Vec<Window>,
    /// Last engine-level error reported by the engine, shown in the status area.
    pub engine_error: Option<String>,
    /// Something the shell has to say that is no error of the engine's
    /// (a profile restarted after a fault): shown in the status area as
    /// written, until dismissed. Never saved.
    pub notice: Option<String>,
    /// The tabs the user closed, oldest first, at most
    /// [`Browser::MAX_CLOSED_TABS`]; "Reopen closed tab" pops the last.
    pub closed_tabs: Vec<ClosedTab>,
    /// The installed extensions, as the engine last reported them. Empty
    /// for an engine without extensions.
    pub extensions: Vec<Extension>,
    pub bookmarks: Bookmarks,
    /// Where the user has been; see [`History`].
    pub history: History,
    /// The other profiles on this machine, as the shell last listed them
    /// (when a window gained focus, or a profile was made or deleted):
    /// what the Profiles menu offers.
    pub profiles: Vec<ProfileEntry>,
    /// Where the browser is with updates, as the shell last reported it
    /// (checking, downloading, ready to restart, failed).
    pub update: UpdateStatus,
    /// The channel the browser follows for updates, as the shell last
    /// said it (`update.toml` in the brand's data directory). The
    /// browser's, not this profile's: every open profile shows the same.
    pub update_channel: Channel,
    /// The zoom levels of sites that differ from the default.
    pub zoom: SiteZoom,
    /// The sites this profile refuses to show (`blocked.toml`).
    pub blocked: BlockedSites,
    /// The origins allowed the microphone or the camera in this run.
    pub media_grants: MediaGrants,
    /// What is being, and was, downloaded.
    pub downloads: Downloads,
    /// The user confirmed quitting with downloads still going.
    pub quit_confirmed: bool,
    /// The last run ended without a clean exit and left this session,
    /// which the chrome offers to restore until answered.
    pub crashed_session: Option<Session>,
    /// What the shell fetched for the Launch Panel's tiles.
    pub launch: LaunchData,
    /// Whether this browser is the system's default for web links, as
    /// the shell last found out.
    pub default_browser: DefaultBrowser,
    /// The offer to become the default was answered "Not now" (or taken)
    /// in this run; it comes back at the next start.
    pub default_browser_dismissed: bool,
    /// The browser window that has the system's focus now, as the shell
    /// last said; `None` until it says, and while no browser window has
    /// it. A request that names no window lands in
    /// [`Browser::focused_window`].
    pub focused: Option<WindowId>,
    next_window_id: u64,
    next_tab_id: u64,
    next_folder_id: u64,
}

impl Browser {
    /// How many closed tabs are remembered for reopening.
    pub const MAX_CLOSED_TABS: usize = 32;

    pub fn new(profile: Profile, settings: Settings) -> Browser {
        Browser {
            profile,
            settings,
            windows: Vec::new(),
            engine_error: None,
            notice: None,
            closed_tabs: Vec::new(),
            extensions: Vec::new(),
            bookmarks: Bookmarks::default(),
            history: History::default(),
            profiles: Vec::new(),
            update: UpdateStatus::Idle,
            update_channel: Channel::Stable,
            zoom: SiteZoom::default(),
            blocked: BlockedSites::default(),
            media_grants: MediaGrants::default(),
            downloads: Downloads::default(),
            quit_confirmed: false,
            crashed_session: None,
            launch: LaunchData::default(),
            default_browser: DefaultBrowser::default(),
            default_browser_dismissed: false,
            focused: None,
            next_window_id: 1,
            next_tab_id: 1,
            next_folder_id: 1,
        }
    }

    /// Whether the chrome offers to make this browser the default: it is
    /// not, the system lets it ask, the profile has not said "Don't ask
    /// again", and this run has not said "Not now".
    pub fn offers_default_browser(&self) -> bool {
        self.default_browser == DefaultBrowser::No
            && self.settings.check_default_browser
            && !self.default_browser_dismissed
    }

    /// The profile's display name (`[profile] name` in the settings, or
    /// the directory name).
    pub fn profile_name(&self) -> String {
        self.settings.profile.display_name(&self.profile.name)
    }

    /// The file the bookmarks are read from and written to: the default
    /// profile's when this profile shares them, else its own.
    pub fn bookmarks_path(&self) -> PathBuf {
        if self.settings.profile.share_bookmarks
            && !self.profile.is_default()
            && let Ok(default) = self.profile.sibling(DEFAULT_PROFILE_NAME)
        {
            return default.bookmarks_path();
        }
        self.profile.bookmarks_path()
    }

    pub fn window_of_folder(&self, folder: FolderId) -> Option<WindowId> {
        self.windows
            .iter()
            .find(|w| w.folder(folder).is_some())
            .map(|w| w.id)
    }

    /// Remember `tab` as the most recently closed one.
    pub(crate) fn remember_closed(&mut self, tab: ClosedTab) {
        if self.closed_tabs.len() == Self::MAX_CLOSED_TABS {
            self.closed_tabs.remove(0);
        }
        self.closed_tabs.push(tab);
    }

    pub fn window(&self, id: WindowId) -> Option<&Window> {
        self.windows.iter().find(|w| w.id == id)
    }

    pub fn extension(&self, id: &str) -> Option<&Extension> {
        self.extensions.iter().find(|e| e.id == id)
    }

    /// The extensions shown in the toolbar: those pinned in the settings,
    /// in that order, that are installed and enabled.
    pub fn pinned_extensions(&self) -> Vec<&Extension> {
        self.settings
            .pinned_extensions
            .iter()
            .filter_map(|id| self.extension(id))
            .filter(|e| e.enabled)
            .collect()
    }

    pub fn is_pinned(&self, id: &str) -> bool {
        self.settings.pinned_extensions.iter().any(|p| p == id)
    }

    pub fn window_mut(&mut self, id: WindowId) -> Option<&mut Window> {
        self.windows.iter_mut().find(|w| w.id == id)
    }

    pub fn window_of_tab(&self, tab: TabId) -> Option<WindowId> {
        self.windows
            .iter()
            .find(|w| w.index_of(tab).is_some())
            .map(|w| w.id)
    }

    /// The window one of whose side panels is rendered by `view`. A
    /// panel's view is no tab: [`Browser::tab`] and
    /// [`Browser::window_of_tab`] do not know it.
    pub fn window_of_panel_view(&self, view: TabId) -> Option<WindowId> {
        self.windows
            .iter()
            .find(|w| w.has_panel_view(view))
            .map(|w| w.id)
    }

    /// The window a request that names none lands in: the focused one
    /// while it exists, else the first.
    pub fn focused_window(&self) -> Option<WindowId> {
        self.focused
            .filter(|id| self.window(*id).is_some())
            .or_else(|| self.windows.first().map(|w| w.id))
    }

    pub fn tab(&self, tab: TabId) -> Option<&Tab> {
        self.windows.iter().find_map(|w| w.tab(tab))
    }

    pub fn tab_mut(&mut self, tab: TabId) -> Option<&mut Tab> {
        self.windows.iter_mut().find_map(|w| w.tab_mut(tab))
    }

    /// The URL new tabs open with, from settings, falling back to
    /// `about:blank` if the setting does not parse.
    pub fn new_tab_url(&self) -> Url {
        Url::parse(&self.settings.new_tab_url).unwrap_or_else(|_| about_blank())
    }

    /// The homepage from settings, falling back to the new-tab URL.
    pub fn homepage(&self) -> Url {
        Url::parse(&self.settings.homepage).unwrap_or_else(|_| self.new_tab_url())
    }

    pub(crate) fn allocate_window_id(&mut self) -> WindowId {
        let id = WindowId(self.next_window_id);
        self.next_window_id += 1;
        id
    }

    pub(crate) fn allocate_tab_id(&mut self) -> TabId {
        let id = TabId(self.next_tab_id);
        self.next_tab_id += 1;
        id
    }

    pub(crate) fn allocate_folder_id(&mut self) -> FolderId {
        let id = FolderId(self.next_folder_id);
        self.next_folder_id += 1;
        id
    }
}

#[cfg(test)]
pub(crate) mod test_support {
    use std::path::PathBuf;

    use super::*;

    /// A browser with no windows, a throwaway profile, and default settings.
    pub(crate) fn browser() -> Browser {
        let dir = PathBuf::from("/nonexistent/osmena-test-profile");
        let profile = Profile {
            name: "test".to_string(),
            engine_dir: dir.join("engine"),
            dir,
            guest: false,
        };
        Browser::new(profile, Settings::default())
    }

    pub(crate) fn url(s: &str) -> Url {
        Url::parse(s).expect("test URL parses")
    }
}

#[cfg(test)]
mod tests {
    use super::test_support::{browser, url};
    use super::*;

    #[test]
    fn display_title_falls_back_to_url() {
        let mut tab = Tab::new(TabId(1), url("https://example.com/"));
        assert_eq!(tab.display_title(), "https://example.com/");
        tab.title = "Example".to_string();
        assert_eq!(tab.display_title(), "Example");
    }

    #[test]
    fn new_tab_url_falls_back_to_about_blank_when_setting_is_invalid() {
        let mut b = browser();
        b.settings.new_tab_url = "not a url".to_string();
        assert_eq!(b.new_tab_url().as_str(), "about:blank");
    }

    #[test]
    fn homepage_uses_setting_when_valid() {
        let mut b = browser();
        b.settings.homepage = "https://home.example/".to_string();
        assert_eq!(b.homepage().as_str(), "https://home.example/");
    }

    #[test]
    fn homepage_falls_back_to_new_tab_url_when_invalid() {
        let mut b = browser();
        b.settings.homepage = "not a url".to_string();
        b.settings.new_tab_url = "https://n.example/".to_string();
        assert_eq!(b.homepage().as_str(), "https://n.example/");
    }

    #[test]
    fn closed_tabs_are_capped_dropping_the_oldest() {
        let mut b = browser();
        for i in 0..=Browser::MAX_CLOSED_TABS {
            b.remember_closed(ClosedTab {
                url: url(&format!("https://{i}.example/")),
                window: None,
                index: 0,
                folder: None,
            });
        }
        assert_eq!(b.closed_tabs.len(), Browser::MAX_CLOSED_TABS);
        assert_eq!(b.closed_tabs[0].url.as_str(), "https://1.example/");
        assert_eq!(
            b.closed_tabs.last().unwrap().url.as_str(),
            format!("https://{}.example/", Browser::MAX_CLOSED_TABS)
        );
    }

    #[test]
    fn pinned_extensions_follow_the_settings_order_and_skip_disabled_and_missing() {
        let mut b = browser();
        let ext = |id: &str, enabled: bool| Extension {
            id: id.to_string(),
            name: id.to_uppercase(),
            version: "1".to_string(),
            description: String::new(),
            enabled,
            icon: None,
            action_title: Some("Act".to_string()),
            side_panel: false,
            commands: Vec::new(),
        };
        b.extensions = vec![ext("a", true), ext("b", false), ext("c", true)];
        b.settings.pinned_extensions = vec!["c".into(), "zz".into(), "b".into(), "a".into()];
        let pinned: Vec<&str> = b
            .pinned_extensions()
            .iter()
            .map(|e| e.id.as_str())
            .collect();
        assert_eq!(pinned, vec!["c", "a"]);
        assert!(b.is_pinned("zz"));
        assert!(!b.is_pinned("d"));
        assert!(b.extension("a").unwrap().has_action());
        assert!(!b.extension("b").unwrap().has_action());
    }

    fn window_with_tabs(n: u64) -> Window {
        let mut w = Window::with_tab(WindowId(1), Tab::new(TabId(1), url("https://1.example/")));
        for i in 2..=n {
            w.tabs
                .push(Tab::new(TabId(i), url(&format!("https://{i}.example/"))));
        }
        w
    }

    #[test]
    fn folder_names_run_through_the_alphabet_and_skip_names_in_use() {
        assert_eq!(letters(1), "A");
        assert_eq!(letters(26), "Z");
        assert_eq!(letters(27), "AA");
        assert_eq!(letters(52), "AZ");
        assert_eq!(letters(53), "BA");
        let mut w = window_with_tabs(1);
        assert_eq!(w.suggested_folder_name(), "Folder A");
        w.folders.push(Folder {
            id: FolderId(1),
            name: "Folder A".to_string(),
            expanded: false,
            icon: Default::default(),
        });
        w.folders.push(Folder {
            id: FolderId(2),
            name: "Folder C".to_string(),
            expanded: false,
            icon: Default::default(),
        });
        assert_eq!(w.suggested_folder_name(), "Folder B");
    }

    #[test]
    fn strip_items_put_a_folder_where_its_first_tab_is_with_all_its_tabs() {
        let mut w = window_with_tabs(5);
        w.folders.push(Folder {
            id: FolderId(7),
            name: "F".to_string(),
            expanded: false,
            icon: Default::default(),
        });
        w.tabs[1].folder = Some(FolderId(7));
        w.tabs[3].folder = Some(FolderId(7));
        // A folder that no longer exists does not group.
        w.tabs[4].folder = Some(FolderId(99));
        assert_eq!(
            w.strip_items(),
            vec![
                StripItem::Tab(TabId(1)),
                StripItem::Folder {
                    folder: FolderId(7),
                    tabs: vec![TabId(2), TabId(4)]
                },
                StripItem::Tab(TabId(3)),
                StripItem::Tab(TabId(5)),
            ]
        );
        w.gather_folder(FolderId(7));
        let order: Vec<TabId> = w.tabs.iter().map(|t| t.id).collect();
        assert_eq!(
            order,
            vec![TabId(1), TabId(2), TabId(4), TabId(3), TabId(5)]
        );
        w.prune_folders();
        assert_eq!(w.tabs[4].folder, None, "the stale folder id is cleared");
        assert_eq!(w.folders.len(), 1);
        for tab in &mut w.tabs {
            tab.folder = None;
        }
        w.prune_folders();
        assert!(w.folders.is_empty(), "an empty folder goes");
    }

    fn panel(extension: &str, view: u64) -> SidePanel {
        SidePanel {
            extension: extension.to_string(),
            page: "panel.html".to_string(),
            view: TabId(view),
        }
    }

    #[test]
    fn a_tabs_panel_shows_over_the_windows_and_only_while_that_tab_is_active() {
        // side-panel.AC1.4
        let mut w = window_with_tabs(3);
        assert_eq!(w.shown_panel(), None);
        w.panel = Some(panel("win", 10));
        w.tabs[1].panel = Some(panel("tab", 11));
        // Tab 1 is active and has none of its own: the window's shows.
        assert_eq!(w.shown_panel(), Some(&panel("win", 10)));
        // On the tab that has one, its own shows instead.
        w.active = TabId(2);
        assert_eq!(w.shown_panel(), Some(&panel("tab", 11)));
        // On any other tab the window's is back.
        w.active = TabId(3);
        assert_eq!(w.shown_panel(), Some(&panel("win", 10)));
        // Without a window panel, a tab's shows on that tab alone.
        w.panel = None;
        assert_eq!(w.shown_panel(), None);
        w.active = TabId(2);
        assert_eq!(w.shown_panel(), Some(&panel("tab", 11)));
    }

    #[test]
    fn a_panel_view_is_found_by_its_window_and_is_never_a_tab() {
        let mut b = browser();
        let mut one = window_with_tabs(2);
        one.panel = Some(panel("win", 10));
        one.tabs[1].panel = Some(panel("tab", 11));
        let mut two = Window::with_tab(WindowId(2), Tab::new(TabId(5), url("https://5.example/")));
        two.tabs[0].panel = Some(panel("other", 12));
        b.windows = vec![one, two];
        let w = b.window(WindowId(1)).unwrap();
        // Shown or not, a panel's view is the window's.
        assert!(w.has_panel_view(TabId(10)));
        assert!(w.has_panel_view(TabId(11)));
        assert!(!w.has_panel_view(TabId(12)));
        assert!(!w.has_panel_view(TabId(1)), "a tab is no panel view");
        assert_eq!(b.window_of_panel_view(TabId(11)), Some(WindowId(1)));
        assert_eq!(b.window_of_panel_view(TabId(12)), Some(WindowId(2)));
        assert_eq!(b.window_of_panel_view(TabId(1)), None);
        assert_eq!(b.window_of_panel_view(TabId(99)), None);
        // The lookups by tab id do not know a view.
        for view in [TabId(10), TabId(11), TabId(12)] {
            assert!(b.tab(view).is_none());
            assert!(b.tab_mut(view).is_none());
            assert_eq!(b.window_of_tab(view), None);
        }
        assert_eq!(b.window(WindowId(1)).unwrap().tabs.len(), 2);
    }

    #[test]
    fn a_request_without_a_window_lands_in_the_focused_window_else_the_first() {
        let mut b = browser();
        assert_eq!(b.focused_window(), None);
        b.windows = vec![
            Window::with_tab(WindowId(1), Tab::new(TabId(1), url("https://1.example/"))),
            Window::with_tab(WindowId(2), Tab::new(TabId(2), url("https://2.example/"))),
        ];
        assert_eq!(b.focused_window(), Some(WindowId(1)));
        b.focused = Some(WindowId(2));
        assert_eq!(b.focused_window(), Some(WindowId(2)));
        // A focused window that has closed since is no window.
        b.focused = Some(WindowId(9));
        assert_eq!(b.focused_window(), Some(WindowId(1)));
    }

    #[test]
    fn ids_are_allocated_sequentially() {
        let mut b = browser();
        assert_eq!(b.allocate_tab_id(), TabId(1));
        assert_eq!(b.allocate_tab_id(), TabId(2));
        assert_eq!(b.allocate_window_id(), WindowId(1));
        assert_eq!(b.allocate_window_id(), WindowId(2));
    }
}
