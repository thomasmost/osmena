//! The engine-free model of a browser.
//!
//! This crate knows nothing about any engine, egui, or winit. It holds the
//! window and tab model, the named commands the UI emits, the events an
//! engine reports, the input a tab receives, the keymap, settings, profile
//! paths, and the [`Brand`] and [`EngineInfo`] a browser identifies itself
//! with. The shell turns commands into engine calls; an engine crate turns
//! its callbacks into [`EngineEvent`]s. Both go through the pure functions
//! [`dispatch`] and [`apply`], which is what keeps this crate unit-testable
//! without a browser engine.

pub mod blocked;
pub mod bookmarks;
pub mod bookmarks_html;
pub mod brand;
pub mod command;
pub mod default_browser;
pub mod diagnostics;
pub mod download;
pub mod event;
pub mod extension;
pub mod external;
pub mod history;
pub mod input;
pub mod keymap;
pub mod launch;
pub mod load_failure;
pub mod media;
pub mod model;
pub mod profile;
pub mod session;
pub mod settings;
pub mod suggest;
pub mod update;
pub mod zoom;

pub use blocked::{BLOCKED_LINES, BlockedError, BlockedPage, BlockedSites, line_seed, pick_line};
pub use bookmarks::{Bookmark, BookmarkGroup, Bookmarks, BookmarksError};
pub use brand::{Brand, EngineInfo, ExtensionSupport, PageTools};
pub use command::{
    BookmarksFile, Command, EngineAction, FolderTarget, PageCommand, ProfileForm, Prompt, dispatch,
    follow_channel,
};
pub use default_browser::DefaultBrowser;
pub use diagnostics::{
    CaptureFacts, DiagnosticsView, EventCount, Fact, Finding, Incident, IncidentKind, InputFacts,
    Journal, JournalLine, PointerHold, PointerSide, PointerTest, ProfileFacts, QuitTab, Report,
    Severity, Snapshot, Stack, SystemWindow, TabFacts, WindowFacts, WindowTitle,
};
pub use download::{
    Download, DownloadId, DownloadPolicy, DownloadReport, DownloadState, Downloads, DownloadsError,
    describe_bytes, describe_download, system_downloads_dir,
};
pub use event::{
    Cursor, EditState, EngineEvent, Media, MediaKind, Misspelling, PageContext, PendingTab,
    SleepRefusal, SleepVerdict, apply, window_losing_panel,
};
pub use extension::{
    Extension, ExtensionCommand, ExtensionReply, ExtensionRequest, ExtensionSource,
    InstalledExtension, InstalledExtensions, InstalledExtensionsError, ShortcutVerdict,
    ShortcutsOff, SidePanel, shortcut_verdict,
};
pub use external::{ExternalAnswer, ExternalAnswers};
pub use history::{History, HistoryEntry, HistoryError};
pub use input::{ButtonAction, EngineInput, KeyInput, MouseButton};
pub use keymap::{ChordParseError, CommandKind, KeyChord, Keymap, KeymapError, Platform};
pub use launch::{
    DRIVE_LIFETIME, DriveFile, DriveKind, DriveState, Fetched, LaunchData, LaunchSettings,
    LaunchUpdate, Place, TOP_SITES, TopSite, Units, WEATHER_LIFETIME, WeatherCode, WeatherReport,
    WeatherSettings, WidgetKind, top_sites,
};
pub use load_failure::{LoadFailure, LoadFailureKind};
pub use media::{MediaCapture, MediaGrants, MediaRequest};
pub use model::{
    Browser, ClosedTab, Favicon, FindState, Folder, FolderIcon, FolderId, LoadState, RgbaImage,
    StripItem, Tab, TabId, Window, WindowId, about_blank, site_key,
};
pub use profile::{Avatar, Profile, ProfileEntry, ProfileError};
pub use session::{
    Session, SessionClosedPlace, SessionError, SessionFolder, SessionTab, SessionWindow,
    WindowGeometry,
};
pub use settings::{
    ChromeColor, DownloadSettings, ProfileSettings, SearchSettings, Settings, SettingsError,
    TabSleep, UrlTemplate, write_atomically,
};
pub use suggest::{
    Completion, Suggestion, SuggestionCache, SuggestionSource, completion, suggestions,
};
pub use update::{Asset, AvailableUpdate, BuildId, Channel, Manifest, UpdateSource, UpdateStatus};
pub use zoom::{SiteZoom, ZOOM_MAX, ZOOM_MIN, ZOOM_STEPS, ZoomError, next_step};
