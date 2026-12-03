//! What a browser records about itself and how it is read: the facts of
//! a snapshot, the incidents of a run, the rules that turn a snapshot
//! into findings, and the report an incident is written up as.
//!
//! Pure: no file, no thread, no window. The shell records, publishes
//! and writes; this module says what the words mean. Two rules hold for
//! everything here: a page's address is recorded without its query and
//! fragment ([`page_address`]), and typed text is never recorded at all
//! (no type below has a place for it).

use std::path::PathBuf;
use std::time::Duration;

use crate::model::{FolderId, TabId, WindowId};

/// One thing the shell, an engine or the system says about itself.
#[derive(Clone, Debug, PartialEq)]
pub struct Fact {
    /// What the fact is about.
    pub label: String,
    /// What it is, as text.
    pub value: String,
    /// Why this looks wrong, when it does: such a fact is a finding.
    pub concern: Option<String>,
}

impl Fact {
    /// A fact that looks fine.
    pub fn new(label: impl Into<String>, value: impl Into<String>) -> Fact {
        Fact {
            label: label.into(),
            value: value.into(),
            concern: None,
        }
    }

    /// The same fact, marked as looking wrong.
    pub fn concerning(mut self, why: impl Into<String>) -> Fact {
        self.concern = Some(why.into());
        self
    }
}

/// Where routing sends a pointer event. `Panel` is the extension side
/// panel's view, not the Diagnostics panel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PointerSide {
    /// The chrome: strip, toolbar and the rest drawn around the page.
    Chrome,
    /// The page of the active tab.
    Page,
    /// The extension side panel's view.
    Panel,
}

/// Why the chrome keeps the pointer from the page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PointerHold {
    /// A prompt is open.
    Prompt,
    /// The Launch Panel is open.
    Launcher,
    /// The Diagnostics panel is open.
    Diagnostics,
    /// The list of a folder is open.
    FolderList(FolderId),
    /// The address bar's suggestions are open.
    Suggestions,
    /// A popup of the chrome is open.
    ChromePopup,
}

/// The pointer's capture, while a press holds it.
#[derive(Clone, Debug, PartialEq)]
pub struct CaptureFacts {
    /// The side the press went to.
    pub side: PointerSide,
    /// The view the press went to, when it has one.
    pub view: Option<TabId>,
    /// The buttons held down by the capture.
    pub buttons: Vec<String>,
    /// How long the capture has held.
    pub held_for: Duration,
}

/// A count of events and how long ago the last one came.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EventCount {
    /// How many events arrived.
    pub count: u64,
    /// The time since the last one, when there was one.
    pub since_last: Option<Duration>,
}

/// What a window's input looks like now.
#[derive(Clone, Debug, PartialEq)]
pub struct InputFacts {
    /// The last cursor position, when known.
    pub cursor: Option<(f32, f32)>,
    /// Where a press would go now.
    pub side: PointerSide,
    /// The pointer's capture, when a press holds it.
    pub capture: Option<CaptureFacts>,
    /// The holds the chrome keeps on the pointer.
    pub holds: Vec<PointerHold>,
    /// The buttons the system reports down; `None` where it is not asked.
    pub system_buttons: Option<Vec<String>>,
    /// Pointer events the window has received.
    pub pointer_events: EventCount,
    /// Key events the window has received.
    pub key_events: EventCount,
    /// Whether the chrome draws over the page.
    pub chrome_draws_page: bool,
    /// The view that has the keyboard, when one does.
    pub keyboard_view: Option<TabId>,
    /// egui's own: the layer under the pointer, what is dragged, the focus.
    pub chrome: Vec<Fact>,
}

/// One tab as the snapshot sees it.
#[derive(Clone, Debug, PartialEq)]
pub struct TabFacts {
    /// The tab's id.
    pub id: TabId,
    /// The tab's title.
    pub title: String,
    /// The address without query and fragment ([`page_address`]).
    pub address: String,
    /// What the model holds for the tab.
    pub state: Vec<Fact>,
}

/// One browser window as the snapshot sees it.
#[derive(Clone, Debug, PartialEq)]
pub struct WindowFacts {
    /// The window's id.
    pub id: WindowId,
    /// Whether the window has the keyboard.
    pub focused: bool,
    /// Whether the window is in full screen.
    pub fullscreen: bool,
    /// The tab the window shows.
    pub active: TabId,
    /// The window's input.
    pub input: InputFacts,
    /// The tabs of the window.
    pub tabs: Vec<TabFacts>,
    /// What `TabHost::diagnose` said, view by view. A view that is no
    /// tab of the window is its side panel's.
    pub views: Vec<(TabId, Vec<Fact>)>,
}

/// One open profile as the snapshot sees it.
#[derive(Clone, Debug, PartialEq)]
pub struct ProfileFacts {
    /// The profile's name.
    pub name: String,
    /// What the engine says of the profile.
    pub engine: Vec<Fact>,
    /// The profile's windows.
    pub windows: Vec<WindowFacts>,
}

/// A window of this process as the system lists it.
#[derive(Clone, Debug, PartialEq)]
pub struct SystemWindow {
    /// The window's class name.
    pub class: String,
    /// The window's title.
    pub title: String,
    /// The window's frame: x, y, width, height.
    pub frame: [f64; 4],
    /// Whether the window is on screen.
    pub visible: bool,
    /// The window's opacity, from 0 to 1.
    pub alpha: f64,
    /// The window's stacking level.
    pub level: i64,
    /// Whether the window lets the pointer pass through.
    pub ignores_pointer: bool,
    /// Whether the window has the keyboard.
    pub key: bool,
    /// Whether the window has a sheet attached.
    pub has_sheet: bool,
    /// Whether the window is modal.
    pub modal: bool,
    /// Whether the pointer is over the window.
    pub under_pointer: bool,
    /// The browser window it is, when it is one.
    pub browser_window: Option<WindowId>,
}

/// Everything the browser knows of itself at one moment.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Snapshot {
    /// How long the process has run.
    pub uptime: Duration,
    /// Facts about the process.
    pub process: Vec<Fact>,
    /// Facts about the system.
    pub system: Vec<Fact>,
    /// The windows of this process, as the system lists them.
    pub system_windows: Vec<SystemWindow>,
    /// The open profiles.
    pub profiles: Vec<ProfileFacts>,
}

/// Ordered: `Error` is the worst.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Severity {
    /// Worth knowing.
    Note,
    /// Looks wrong.
    Warning,
    /// Is wrong.
    Error,
}

/// Something the rules say looks wrong.
#[derive(Clone, Debug, PartialEq)]
pub struct Finding {
    /// How bad it is.
    pub severity: Severity,
    /// What it is, in a line.
    pub title: String,
    /// What it means and how long it has stood.
    pub detail: String,
    /// The file that owns the state, for the reader to open.
    pub owner: &'static str,
}

/// What happened, in the kinds the browser tells apart.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum IncidentKind {
    /// A panic in the browser's own code.
    Panic,
    /// The main thread stopped answering.
    Hang,
    /// The main thread slowed down for a while.
    Stall,
    /// The process ended unexpectedly at an earlier run.
    PostMortem,
    /// A tab's page crashed.
    TabCrashed,
    /// A tab's page stopped answering.
    TabUnresponsive,
    /// The engine reported an error.
    EngineError,
    /// The pointer was held back from the page for too long.
    PointerStarved,
    /// Input was held by the chrome and nothing released it.
    InputWedge,
    /// The user asked for a report.
    Requested,
}

/// One occurrence the run recorded.
#[derive(Clone, Debug, PartialEq)]
pub struct Incident {
    /// What kind it was.
    pub kind: IncidentKind,
    /// When it happened, in Unix seconds.
    pub at_unix: u64,
    /// How long the process had run.
    pub uptime: Duration,
    /// What it was, in a line.
    pub summary: String,
    /// The browser put it right itself.
    pub healed: bool,
    /// The report written for it, when one was.
    pub report: Option<PathBuf>,
}

/// One line of the journal or of the log, as the run log holds it.
#[derive(Clone, Debug, PartialEq)]
pub struct JournalLine {
    /// Time since the start of the run.
    pub at: Duration,
    /// Where the line came from.
    pub source: String,
    /// What happened.
    pub text: String,
}

/// What the window received since the Diagnostics panel opened, and
/// what the system says of the pointer.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PointerTest {
    /// Pointer moves received.
    pub moves: u64,
    /// Presses received.
    pub presses: u64,
    /// Wheel events received.
    pub wheel: u64,
    /// What the system says of the pointer.
    pub system: Vec<Fact>,
}

/// A stack, or a sample of every thread's, with what it is of.
#[derive(Clone, Debug, PartialEq)]
pub struct Stack {
    /// What the stack is of.
    pub title: String,
    /// The stack as text.
    pub text: String,
}

/// Everything one report is rendered from. Borrowed: the recorder owns
/// the parts.
#[derive(Clone, Debug)]
pub struct Report<'a> {
    /// The incident the report is about.
    pub incident: &'a Incident,
    /// More than the summary: a panic's message and place, a hang's phase.
    pub detail: &'a str,
    /// The incidents of the run before this one.
    pub earlier: &'a [Incident],
    /// The snapshot taken for the report, when one was.
    pub snapshot: Option<&'a Snapshot>,
    /// The pointer test, when the panel had one running.
    pub pointer_test: Option<&'a PointerTest>,
    /// The journal's newest lines.
    pub journal: &'a [JournalLine],
    /// The run log's newest lines.
    pub log: &'a [JournalLine],
    /// The stacks taken for the incident.
    pub stacks: &'a [Stack],
    /// The paths of the system's own crash reports.
    pub system_reports: &'a [PathBuf],
}

/// What the Diagnostics panel draws.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DiagnosticsView {
    /// The snapshot the panel shows, when one was taken.
    pub snapshot: Option<Snapshot>,
    /// The findings of that snapshot.
    pub findings: Vec<Finding>,
    /// The incidents of the run.
    pub incidents: Vec<Incident>,
    /// The pointer test.
    pub pointer_test: PointerTest,
    /// The last report saved, when one was.
    pub last_saved: Option<PathBuf>,
    /// `None` when reports can be saved; else why not.
    pub cannot_save: Option<String>,
}

/// How many lines the journal keeps in memory.
pub const JOURNAL_CAPACITY: usize = 2000;
/// How many log lines the recorder keeps in memory.
pub const LOG_CAPACITY: usize = 2000;
/// How many journal lines a report quotes.
pub const JOURNAL_TAIL: usize = 400;
/// How many log lines a report quotes.
pub const LOG_TAIL: usize = 400;
/// The label of the fact, in `TabFacts::state`, that names a tab's
/// folder by its id's number. The stale-folder-list rule reads it.
pub const FOLDER_FACT: &str = "folder";
