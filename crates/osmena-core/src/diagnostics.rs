//! What a browser records about itself and how it is read: the facts of
//! a snapshot, the incidents of a run, the rules that turn a snapshot
//! into findings, and the report an incident is written up as.
//!
//! Pure: no file, no thread, no window. The shell records, publishes
//! and writes; this module says what the words mean. Two rules hold for
//! everything here: a page's address is recorded without its query and
//! fragment ([`page_address`]), and typed text is never recorded at all
//! (no type below has a place for it).

use std::collections::VecDeque;
use std::fmt::{self, Write as _};
use std::path::PathBuf;
use std::time::Duration;

use url::Url;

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
    /// The length of the tab's title in characters. The title's text is
    /// never held here: a title is the page's own text, and nothing a
    /// report or a log line writes carries it ([`title_length_text`]).
    pub title_length: usize,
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
    /// The window's title, as far as a report may carry it.
    pub title: WindowTitle,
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

/// A system window's title as a snapshot holds it. A browser's own window
/// keeps its title: the brand and the profile's name, which are not page
/// text. Any other window of the process holds only its title's length,
/// because an engine's window, a dialog or a popup may show a page's title
/// or address.
#[derive(Clone, Debug, PartialEq)]
pub enum WindowTitle {
    /// A browser window's title, as the system has it.
    Shown(String),
    /// Another window's title, by its length in characters.
    Length(usize),
}

impl WindowTitle {
    /// The title as a report writes it: quoted for a browser window, its
    /// length for any other (`title: 12 characters`).
    pub fn describe(&self) -> String {
        match self {
            WindowTitle::Shown(title) => format!("{title:?}"),
            WindowTitle::Length(length) => format!("title: {length} characters"),
        }
    }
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

impl IncidentKind {
    /// The kind as a file name and a journal line spell it.
    pub fn slug(self) -> &'static str {
        match self {
            IncidentKind::Panic => "panic",
            IncidentKind::Hang => "hang",
            IncidentKind::Stall => "stall",
            IncidentKind::PostMortem => "post-mortem",
            IncidentKind::TabCrashed => "tab-crashed",
            IncidentKind::TabUnresponsive => "tab-unresponsive",
            IncidentKind::EngineError => "engine-error",
            IncidentKind::PointerStarved => "pointer-starved",
            IncidentKind::InputWedge => "input-wedge",
            IncidentKind::Requested => "requested",
        }
    }

    /// Whether an incident of this kind is written up. A stall is a
    /// journal line and a sample only.
    pub fn has_report(self) -> bool {
        self != IncidentKind::Stall
    }
}

/// `YYYYMMDD-HHMMSS` in UTC for a Unix time: how run logs and reports
/// are named, so that names sort by time.
pub fn stamp(unix: u64) -> String {
    let days = unix / 86_400;
    let rest = unix % 86_400;
    // Civil date from days since 1970-01-01 (Howard Hinnant's
    // `civil_from_days`), on years that begin in March.
    let z = days as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let day_of_era = z.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted_month = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * shifted_month + 2) / 5 + 1;
    let month = if shifted_month < 10 {
        shifted_month + 3
    } else {
        shifted_month - 9
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}{month:02}{day:02}-{:02}{:02}{:02}",
        rest / 3_600,
        rest % 3_600 / 60,
        rest % 60
    )
}

/// `<stamp>-<kind>.md`.
pub fn report_file_name(kind: IncidentKind, at_unix: u64) -> String {
    format!("{}-{}.md", stamp(at_unix), kind.slug())
}

/// `run-<stamp>-<pid>.log`.
pub fn run_log_name(start_unix: u64, pid: u32) -> String {
    format!("run-{}-{pid}.log", stamp(start_unix))
}

/// A page's address as it may be recorded: without query, fragment and
/// credentials. An address that is its own content (`data:`,
/// `javascript:`) keeps only its scheme. An address wrapped in another
/// (`view-source:https://…`, `blob:https://…`) keeps its wrapper's scheme
/// and the wrapped address cleaned by this same function, so the wrapped
/// address's credentials, query and fragment go too. A path that is no
/// URL (`mailto:`) is kept as it was, minus query and fragment.
pub fn page_address(url: &Url) -> String {
    if matches!(url.scheme(), "data" | "javascript") {
        return format!("{}:", url.scheme());
    }
    if url.cannot_be_a_base()
        && let Ok(inner) = Url::parse(url.path())
    {
        return format!("{}:{}", url.scheme(), page_address(&inner));
    }
    let mut bare = url.clone();
    bare.set_query(None);
    bare.set_fragment(None);
    // Refused for an address with no host, which has none to drop.
    let _ = bare.set_username("");
    let _ = bare.set_password(None);
    bare.to_string()
}

/// The log target of text a page wrote, such as a tab's title. It is for
/// stderr only. The recorder refuses this target and its sub-targets
/// (`web_page_text::…`) at info and debug, whatever target prefixes it
/// records, so page text is not recorded at those levels. The recorder
/// takes warn and error records from any target, so page text is never
/// logged at warn or error. The rule is `records` in
/// `osmena-shell/src/diagnostics/logger.rs`, which is tested there. An
/// engine uses the same string, so one `RUST_LOG` filter shows the
/// browser's page text too.
pub const PAGE_TEXT_TARGET: &str = "web_page_text";

/// A tab's title as the diagnostics write it: its length in characters and
/// no text. A title with no characters is `(no title)`.
pub fn title_length_text(length: usize) -> String {
    if length == 0 {
        "(no title)".to_string()
    } else {
        format!("(title: {length} characters)")
    }
}

/// A tab as `--exit-after` names it at quit: its id, its address and its
/// title. The title's text reaches only the page-text line of
/// [`quit_lines`]; the recorded line has its length alone.
pub struct QuitTab {
    /// The tab's id.
    pub id: TabId,
    /// The tab's address; [`page_address`] reduces it for a line.
    pub url: Url,
    /// The tab's title, as the page wrote it.
    pub title: String,
}

/// One line that `--exit-after` logs at quit: the text, and the log target
/// it is logged under.
pub struct QuitLine {
    /// The log target. `None` is the caller's own module target; the
    /// titles line has [`PAGE_TEXT_TARGET`], so the recorder never takes it.
    pub target: Option<&'static str>,
    /// The line's text, without a target or a level.
    pub text: String,
}

/// The two lines `--exit-after` logs at quit, in order: first the recorded
/// line, which names each tab by its id, its reduced address and its
/// title's length, then the titles line, which quotes each title under
/// [`PAGE_TEXT_TARGET`]. `after` is the delay the run was given.
pub fn quit_lines(after: Duration, tabs: &[QuitTab]) -> [QuitLine; 2] {
    [
        QuitLine {
            target: None,
            text: format!(
                "--exit-after {:.1}s: quitting with {} tab(s): {}",
                after.as_secs_f64(),
                tabs.len(),
                quit_tabs_text(tabs)
            ),
        },
        QuitLine {
            target: Some(PAGE_TEXT_TARGET),
            text: format!("--exit-after: the tabs' titles: {}", quit_titles_text(tabs)),
        },
    ]
}

/// The recorded part of the quit line: each tab by its id, its reduced
/// address and its title's length, in the tabs' order.
fn quit_tabs_text(tabs: &[QuitTab]) -> String {
    tabs.iter()
        .map(|tab| {
            format!(
                "tab {} at {} {}",
                tab.id.0,
                page_address(&tab.url),
                title_length_text(tab.title.chars().count())
            )
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// The titles of the tabs, each quoted, in the tabs' order. Logged under
/// [`PAGE_TEXT_TARGET`] and never recorded.
fn quit_titles_text(tabs: &[QuitTab]) -> String {
    tabs.iter()
        .map(|tab| format!("{:?}", tab.title))
        .collect::<Vec<_>>()
        .join(", ")
}

/// The name of a value's variant (or of its type, for a struct), from
/// its `Debug` form, without formatting anything the value carries: a
/// command or an event is journaled by name, never with its payload.
pub fn variant_name(value: &impl fmt::Debug) -> String {
    /// Takes the leading identifier and refuses the rest, which ends
    /// the formatting there.
    struct Name(String);
    impl fmt::Write for Name {
        fn write_str(&mut self, text: &str) -> fmt::Result {
            for character in text.chars() {
                if character.is_alphanumeric() || character == '_' {
                    self.0.push(character);
                } else {
                    return Err(fmt::Error);
                }
            }
            Ok(())
        }
    }
    let mut name = Name(String::new());
    let _ = write!(name, "{value:?}");
    name.0
}

/// A length of time for a reader: `340 ms`, `2.4 s`, `3 min 12 s`,
/// `2 h 1 min`.
pub fn span(length: Duration) -> String {
    let millis = length.as_millis();
    let secs = length.as_secs();
    if millis < 1_000 {
        format!("{millis} ms")
    } else if secs < 60 {
        format!("{:.1} s", length.as_secs_f64())
    } else if secs < 3_600 {
        format!("{} min {} s", secs / 60, secs % 60)
    } else {
        format!("{} h {} min", secs / 3_600, secs % 3_600 / 60)
    }
}

impl JournalLine {
    /// The line as the run log holds it: milliseconds since start in
    /// seven digits or more, the source in nine columns, the text.
    pub fn to_log_line(&self) -> String {
        format!(
            "{:07} {:<9} {}",
            self.at.as_millis(),
            self.source,
            self.text.replace('\n', "\\n")
        )
    }

    /// A run log's line read back. `None` for the header, a snapshot
    /// copy, the end mark, and a line cut off before its text.
    pub fn parse(line: &str) -> Option<JournalLine> {
        let (millis, rest) = line.split_once(' ')?;
        if millis.len() < 7 || !millis.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        let (source, text) = rest.split_once(' ')?;
        let text = text.trim_start();
        if source.is_empty() || text.is_empty() {
            return None;
        }
        Some(JournalLine {
            at: Duration::from_millis(millis.parse().ok()?),
            source: source.to_string(),
            text: text.to_string(),
        })
    }
}

/// Counts of one thing from one source, not yet a line of their own.
#[derive(Clone, Debug)]
struct Pending {
    at: Duration,
    source: String,
    what: String,
    count: u64,
    last: String,
}

impl Pending {
    fn line(&self) -> JournalLine {
        let text = if self.last.is_empty() {
            format!("{} x{}", self.what, self.count)
        } else {
            format!("{} x{}, last {}", self.what, self.count, self.last)
        };
        JournalLine {
            at: self.at,
            source: self.source.clone(),
            text,
        }
    }
}

/// The newest lines of what was recorded, with counted events folded
/// into one line per burst.
#[derive(Clone, Debug)]
pub struct Journal {
    capacity: usize,
    lines: VecDeque<JournalLine>,
    pending: Option<Pending>,
}

impl Journal {
    /// A journal that keeps its newest `capacity` lines (at least one).
    pub fn new(capacity: usize) -> Journal {
        Journal {
            capacity: capacity.max(1),
            lines: VecDeque::new(),
            pending: None,
        }
    }

    fn keep(&mut self, line: JournalLine) {
        if self.lines.len() == self.capacity {
            self.lines.pop_front();
        }
        self.lines.push_back(line);
    }

    /// A line of its own. Returns what is now final and must be written
    /// to the run log: a pending count line that this one closes, then
    /// the line.
    pub fn record(&mut self, at: Duration, source: &str, text: &str) -> Vec<JournalLine> {
        let mut done = self.flush();
        let line = JournalLine {
            at,
            source: source.to_string(),
            text: text.to_string(),
        };
        self.keep(line.clone());
        done.push(line);
        done
    }

    /// One more of something that is only counted (`what`: "moves",
    /// "keys"). Folded into the pending count line of the same source
    /// and `what`; returns a count line it closed, if it closed another.
    pub fn count(
        &mut self,
        at: Duration,
        source: &str,
        what: &str,
        last: &str,
    ) -> Vec<JournalLine> {
        if let Some(pending) = &mut self.pending
            && pending.source == source
            && pending.what == what
        {
            pending.at = at;
            pending.count += 1;
            pending.last = last.to_string();
            return Vec::new();
        }
        let done = self.flush();
        self.pending = Some(Pending {
            at,
            source: source.to_string(),
            what: what.to_string(),
            count: 1,
            last: last.to_string(),
        });
        done
    }

    /// Makes the pending count line final and returns it.
    pub fn flush(&mut self) -> Vec<JournalLine> {
        match self.pending.take() {
            Some(pending) => {
                let line = pending.line();
                self.keep(line.clone());
                vec![line]
            }
            None => Vec::new(),
        }
    }

    /// The newest `lines` lines, oldest first, a pending count among
    /// them as the last.
    pub fn tail(&self, lines: usize) -> Vec<JournalLine> {
        let pending = self.pending.as_ref().map(Pending::line);
        let kept = lines.saturating_sub(usize::from(pending.is_some()));
        let skip = self.lines.len().saturating_sub(kept);
        self.lines
            .iter()
            .skip(skip)
            .cloned()
            .chain(pending)
            .collect()
    }
}

/// A side of the pointer's routing as a reader sees it named.
pub fn side_name(side: PointerSide) -> &'static str {
    match side {
        PointerSide::Chrome => "chrome",
        PointerSide::Page => "page",
        PointerSide::Panel => "side panel",
    }
}

/// The side of a pointer capture as a finding or the snapshot names it.
/// The chrome and the page are sides; the panel is named as itself.
fn capture_side(side: PointerSide) -> &'static str {
    match side {
        PointerSide::Chrome => "chrome side",
        PointerSide::Page => "page side",
        PointerSide::Panel => "side panel",
    }
}

/// A hold of the chrome's on the pointer as a reader sees it named.
pub fn hold_name(hold: &PointerHold) -> String {
    match hold {
        PointerHold::Prompt => "a prompt".to_string(),
        PointerHold::Launcher => "the Launch Panel".to_string(),
        PointerHold::Diagnostics => "the Diagnostics panel".to_string(),
        PointerHold::FolderList(folder) => format!("the folder list (folder {})", folder.0),
        PointerHold::Suggestions => "the address suggestions".to_string(),
        PointerHold::ChromePopup => "a popup of the chrome".to_string(),
    }
}

// The files that own each kind of state. An owner is text for a reader.
const OWNER_CAPTURE: &str = "crates/osmena-chrome/src/routing.rs";
const OWNER_HOLDS: &str = "crates/osmena-chrome/src/chrome.rs";
const OWNER_WINDOW: &str = "crates/osmena-shell/src/window.rs";
const OWNER_DIALOGS: &str = "crates/osmena-shell/src/app.rs";
const OWNER_SYSTEM: &str = "crates/osmena-shell/src/diagnostics/system.rs";
const OWNER_SHELL: &str = "crates/osmena-shell/src/shell.rs";
const OWNER_MODEL: &str = "crates/osmena-core/src/model.rs";
const OWNER_ENGINE: &str = "the engine crate's Engine::diagnose and TabHost::diagnose (the traits: crates/osmena-engine/src/lib.rs)";

/// Keys count as being typed when the last one is this recent.
const TYPING_RECENT: Duration = Duration::from_secs(10);
/// The pointer is quiet when its last event is at least this old.
const POINTER_QUIET: Duration = Duration::from_secs(30);
/// A window must have had this many key events before its keys count.
const KEYS_ENOUGH: u64 = 5;
/// A window under this opacity is see-through.
const SEE_THROUGH: f64 = 0.05;

/// What looks wrong in a snapshot, worst first. Within one severity the
/// findings are in the order the rules ran.
pub fn findings(snapshot: &Snapshot) -> Vec<Finding> {
    let mut out = Vec::new();
    for profile in &snapshot.profiles {
        for window in &profile.windows {
            capture_findings(profile, window, &mut out);
            hold_findings(profile, window, &mut out);
            starvation_findings(snapshot, profile, window, &mut out);
        }
    }
    system_window_findings(snapshot, &mut out);
    fact_findings(snapshot, &mut out);
    // Worst first; within one severity, in the order the rules ran.
    out.sort_by_key(|finding| std::cmp::Reverse(finding.severity));
    out
}

fn window_name(profile: &ProfileFacts, window: &WindowFacts) -> String {
    format!("Window {} of profile {:?}", window.id.0, profile.name)
}

fn view_part(view: Option<TabId>) -> String {
    match view {
        Some(view) => format!(", tab {}", view.0),
        None => String::new(),
    }
}

fn capture_findings(profile: &ProfileFacts, window: &WindowFacts, out: &mut Vec<Finding>) {
    let Some(capture) = &window.input.capture else {
        return;
    };
    out.extend(stuck_buttons(profile, window, capture));
    out.extend(view_finding(profile, window, capture));
}

/// Rule 1: the capture holds a button the system reports up.
fn stuck_buttons(
    profile: &ProfileFacts,
    window: &WindowFacts,
    capture: &CaptureFacts,
) -> Option<Finding> {
    let down = window.input.system_buttons.as_ref()?;
    let up: Vec<&str> = capture
        .buttons
        .iter()
        .map(String::as_str)
        .filter(|button| !down.iter().any(|d| d.as_str() == *button))
        .collect();
    if up.is_empty() {
        return None;
    }
    Some(Finding {
        severity: Severity::Error,
        title: format!(
            "{}: the pointer capture holds {}, which the system reports up",
            window_name(profile, window),
            up.join(", ")
        ),
        detail: format!(
            "Held for {} by the {}{}. Every pointer event goes there until the button is released; the system says it already was.",
            span(capture.held_for),
            capture_side(capture.side),
            view_part(capture.view)
        ),
        owner: OWNER_CAPTURE,
    })
}

/// Rules 2a and 2b: the capture's view is in no window, or is not the one
/// the window shows.
fn view_finding(
    profile: &ProfileFacts,
    window: &WindowFacts,
    capture: &CaptureFacts,
) -> Option<Finding> {
    let view = capture.view?;
    if capture.side == PointerSide::Chrome {
        return None;
    }
    let name = window_name(profile, window);
    let buttons = capture.buttons.join(", ");
    let held = span(capture.held_for);
    if !profile_has_view(profile, view) {
        return Some(Finding {
            severity: Severity::Error,
            title: format!(
                "{name}: the pointer capture belongs to tab {}, which is in no window",
                view.0
            ),
            detail: format!(
                "Held for {held} with {buttons}. Its press went to a view that has since closed."
            ),
            owner: OWNER_CAPTURE,
        });
    }
    if !is_not_shown(window, capture.side, view) {
        return None;
    }
    Some(Finding {
        severity: Severity::Warning,
        title: format!(
            "{name}: the pointer capture belongs to tab {}, which is not what the window shows",
            view.0
        ),
        detail: format!(
            "Held for {held} with {buttons}. The window shows tab {}. This is ordinary while the button is truly down across a tab switch, and a wedge otherwise.",
            window.active.0
        ),
        owner: OWNER_CAPTURE,
    })
}

fn profile_has_view(profile: &ProfileFacts, view: TabId) -> bool {
    profile.windows.iter().any(|window| {
        window.tabs.iter().any(|tab| tab.id == view)
            || window.views.iter().any(|(id, _)| *id == view)
    })
}

fn is_not_shown(window: &WindowFacts, side: PointerSide, view: TabId) -> bool {
    match side {
        PointerSide::Page => view != window.active,
        PointerSide::Panel => {
            !window.views.iter().any(|(id, _)| *id == view)
                || window.tabs.iter().any(|tab| tab.id == view)
        }
        PointerSide::Chrome => false,
    }
}

fn hold_findings(profile: &ProfileFacts, window: &WindowFacts, out: &mut Vec<Finding>) {
    for hold in &window.input.holds {
        let finding = match hold {
            PointerHold::FolderList(folder) if !folder_has_tab(window, *folder) => {
                Some(stale_folder_list(profile, window, *folder))
            }
            _ if window.fullscreen && cannot_draw_in_full_screen(hold) => {
                Some(full_screen_hold(profile, window, hold))
            }
            _ => None,
        };
        out.extend(finding);
    }
}

fn folder_has_tab(window: &WindowFacts, folder: FolderId) -> bool {
    let value = folder.0.to_string();
    window.tabs.iter().any(|tab| {
        tab.state
            .iter()
            .any(|fact| fact.label == FOLDER_FACT && fact.value == value)
    })
}

/// Rule 3a: the folder list is open for a folder that left the window.
fn stale_folder_list(profile: &ProfileFacts, window: &WindowFacts, folder: FolderId) -> Finding {
    Finding {
        severity: Severity::Error,
        title: format!(
            "{}: the folder list is open for folder {}, which has no tab in the window",
            window_name(profile, window),
            folder.0
        ),
        detail: "The chrome keeps the pointer from the page while the list is open, and nothing is left to draw it. The snapshot records no age for a hold.".to_string(),
        owner: OWNER_HOLDS,
    }
}

fn cannot_draw_in_full_screen(hold: &PointerHold) -> bool {
    matches!(
        hold,
        PointerHold::FolderList(_) | PointerHold::Suggestions | PointerHold::ChromePopup
    )
}

/// Rule 3b: a hold that full screen cannot draw.
fn full_screen_hold(profile: &ProfileFacts, window: &WindowFacts, hold: &PointerHold) -> Finding {
    Finding {
        severity: Severity::Warning,
        title: format!(
            "{}: {} keeps the pointer from the page in full screen, where it is not drawn",
            window_name(profile, window),
            hold_name(hold)
        ),
        detail:
            "Full screen draws no strip and no toolbar. The snapshot records no age for a hold."
                .to_string(),
        owner: OWNER_HOLDS,
    }
}

/// Rule 4: keys arrive while the pointer does not.
fn starvation_findings(
    snapshot: &Snapshot,
    profile: &ProfileFacts,
    window: &WindowFacts,
    out: &mut Vec<Finding>,
) {
    let input = &window.input;
    let Some(keys_ago) = input
        .key_events
        .since_last
        .filter(|since| *since <= TYPING_RECENT)
    else {
        return;
    };
    let pointer_quiet = input
        .pointer_events
        .since_last
        .is_none_or(|since| since >= POINTER_QUIET);
    if !(window.focused && input.key_events.count >= KEYS_ENOUGH && pointer_quiet) {
        return;
    }
    let pointer = &input.pointer_events;
    let severity = if pointer.count == 0 && snapshot.uptime >= POINTER_QUIET {
        Severity::Warning
    } else {
        Severity::Note
    };
    let last_pointer = match pointer.since_last {
        Some(since) => format!("the last {} ago", span(since)),
        None => "never".to_string(),
    };
    out.push(Finding {
        severity,
        title: format!(
            "{}: keys arrive and pointer events do not",
            window_name(profile, window)
        ),
        detail: format!(
            "{} key events, the last {} ago; {} pointer events, {last_pointer}. Ordinary while typing with a still pointer; with the pointer moving, the events are lost ahead of the window.",
            input.key_events.count,
            span(keys_ago),
            pointer.count
        ),
        owner: OWNER_WINDOW,
    });
}

fn frame_text(frame: [f64; 4]) -> String {
    format!(
        "[{:.1}, {:.1}, {:.1}, {:.1}]",
        frame[0], frame[1], frame[2], frame[3]
    )
}

fn system_window_findings(snapshot: &Snapshot, out: &mut Vec<Finding>) {
    for window in &snapshot.system_windows {
        out.extend(under_pointer_finding(window));
        out.extend(sheet_finding(window));
        out.extend(modal_finding(window));
    }
}

/// Rule 5: another window of the process is under the pointer.
fn under_pointer_finding(window: &SystemWindow) -> Option<Finding> {
    if !window.under_pointer
        || !window.visible
        || window.browser_window.is_some()
        || window.ignores_pointer
    {
        return None;
    }
    let severity = if window.alpha < SEE_THROUGH {
        Severity::Error
    } else {
        Severity::Warning
    };
    let mut flags = String::new();
    if window.key {
        flags.push_str(", key");
    }
    if window.modal {
        flags.push_str(", modal");
    }
    Some(Finding {
        severity,
        title: format!(
            "A window of this process that is no browser window is under the pointer: {}",
            window.class
        ),
        detail: format!(
            "{}, frame {}, alpha {}, level {}{flags}. It gets the pointer events the browser window does not.",
            window.title.describe(),
            frame_text(window.frame),
            window.alpha,
            window.level
        ),
        owner: OWNER_SYSTEM,
    })
}

/// Rule 6a: a browser window has a sheet.
fn sheet_finding(window: &SystemWindow) -> Option<Finding> {
    let id = window.browser_window?;
    if !window.has_sheet {
        return None;
    }
    Some(Finding {
        severity: Severity::Warning,
        title: format!("Window {} has a sheet attached", id.0),
        detail: "A sheet takes every pointer event of its window until it ends. The journal's last \"dialog\" line says which was opened.".to_string(),
        owner: OWNER_DIALOGS,
    })
}

/// Rule 6b: a modal window is open in the process.
fn modal_finding(window: &SystemWindow) -> Option<Finding> {
    if !window.modal {
        return None;
    }
    Some(Finding {
        severity: Severity::Warning,
        title: format!("A modal window is open in this process: {}", window.class),
        detail: format!(
            "{}, frame {}. While it is open no other window of the process gets the pointer.",
            window.title.describe(),
            frame_text(window.frame)
        ),
        owner: OWNER_DIALOGS,
    })
}

/// Rule 7: every fact that carries a concern, in the places the snapshot
/// keeps them.
fn fact_findings(snapshot: &Snapshot, out: &mut Vec<Finding>) {
    fact_concerns(&snapshot.process, "The process", OWNER_SHELL, out);
    fact_concerns(&snapshot.system, "The system", OWNER_SYSTEM, out);
    for profile in &snapshot.profiles {
        let engine = format!("The engine of profile {:?}", profile.name);
        fact_concerns(&profile.engine, &engine, OWNER_ENGINE, out);
        for window in &profile.windows {
            let name = window_name(profile, window);
            fact_concerns(
                &window.input.chrome,
                &format!("{name}'s chrome"),
                OWNER_HOLDS,
                out,
            );
            for tab in &window.tabs {
                let place = format!("{name}, tab {}", tab.id.0);
                fact_concerns(&tab.state, &place, OWNER_MODEL, out);
            }
            for (view, facts) in &window.views {
                let place = format!("{name}, view {}", view.0);
                fact_concerns(facts, &place, OWNER_ENGINE, out);
            }
        }
    }
}

fn fact_concerns(facts: &[Fact], place: &str, owner: &'static str, out: &mut Vec<Finding>) {
    for fact in facts {
        if let Some(why) = &fact.concern {
            out.push(Finding {
                severity: Severity::Warning,
                title: format!("{place}: {} is {}", fact.label, fact.value),
                detail: why.clone(),
                owner,
            });
        }
    }
}

impl IncidentKind {
    /// The kind as a report's title says it.
    fn title(self) -> &'static str {
        match self {
            IncidentKind::Panic => "Panic",
            IncidentKind::Hang => "Hang",
            IncidentKind::Stall => "Stall",
            IncidentKind::PostMortem => "Post-mortem",
            IncidentKind::TabCrashed => "Tab crashed",
            IncidentKind::TabUnresponsive => "Tab not responding",
            IncidentKind::EngineError => "Engine error",
            IncidentKind::PointerStarved => "Pointer starved",
            IncidentKind::InputWedge => "Input wedge",
            IncidentKind::Requested => "Requested report",
        }
    }
}

/// Writes one line of a snapshot's text, indented two spaces a level.
fn line(out: &mut String, depth: usize, text: &str) {
    let _ = writeln!(out, "{}{text}", "  ".repeat(depth));
}

/// A fact as its line: `label: value`, with `  (!) concern` when it looks wrong.
fn fact_line(fact: &Fact) -> String {
    match &fact.concern {
        Some(why) => format!("{}: {}  (!) {why}", fact.label, fact.value),
        None => format!("{}: {}", fact.label, fact.value),
    }
}

fn facts_at(out: &mut String, depth: usize, facts: &[Fact]) {
    for fact in facts {
        line(out, depth, &fact_line(fact));
    }
}

/// Writes facts one level under a heading. The heading is written only
/// when there are facts under it.
fn facts_under(out: &mut String, depth: usize, heading: &str, facts: &[Fact]) {
    if !facts.is_empty() {
        line(out, depth, heading);
        facts_at(out, depth + 1, facts);
    }
}

/// A count and how long ago its last event came: `40, the last 200 ms
/// ago`, or `0, never`.
fn count_text(count: &EventCount) -> String {
    match count.since_last {
        Some(since) => format!("{}, the last {} ago", count.count, span(since)),
        None => format!("{}, never", count.count),
    }
}

fn yes_no(flag: bool) -> &'static str {
    if flag { "yes" } else { "no" }
}

/// A system window's line: its class, title, frame, opacity and level,
/// then the flags that are true of it.
fn system_window_line(window: &SystemWindow) -> String {
    let mut text = format!(
        "{} {} {} alpha {:.2} level {}",
        window.class,
        window.title.describe(),
        frame_text(window.frame),
        window.alpha,
        window.level
    );
    let mut flags: Vec<String> = Vec::new();
    if !window.visible {
        flags.push("hidden".into());
    }
    if window.ignores_pointer {
        flags.push("ignores the pointer".into());
    }
    if window.key {
        flags.push("key".into());
    }
    if window.has_sheet {
        flags.push("has a sheet".into());
    }
    if window.modal {
        flags.push("modal".into());
    }
    if let Some(id) = window.browser_window {
        flags.push(format!("browser window {}", id.0));
    }
    if window.under_pointer {
        flags.push("under the pointer".into());
    }
    for flag in flags {
        text.push_str(", ");
        text.push_str(&flag);
    }
    text
}

/// The capture's line: its side, its view, its buttons, how long it held.
fn capture_text(capture: Option<&CaptureFacts>) -> String {
    let Some(capture) = capture else {
        return "none".to_string();
    };
    let mut parts = vec![capture_side(capture.side).to_string()];
    if let Some(view) = capture.view {
        parts.push(format!("tab {}", view.0));
    }
    parts.extend(capture.buttons.iter().cloned());
    parts.push(format!("held {}", span(capture.held_for)));
    parts.join(", ")
}

fn holds_text(holds: &[PointerHold]) -> String {
    if holds.is_empty() {
        "none".to_string()
    } else {
        holds.iter().map(hold_name).collect::<Vec<_>>().join(", ")
    }
}

fn buttons_text(buttons: Option<&[String]>) -> String {
    match buttons {
        None => "not asked".to_string(),
        Some([]) => "none down".to_string(),
        Some(names) => names.join(", "),
    }
}

fn keyboard_text(view: Option<TabId>) -> String {
    match view {
        Some(view) => format!("tab {}", view.0),
        None => "the chrome".to_string(),
    }
}

fn cursor_text(cursor: Option<(f32, f32)>) -> String {
    match cursor {
        Some((x, y)) => format!("({x:.1}, {y:.1})"),
        None => "outside".to_string(),
    }
}

/// One window: what a press would do and why, the counts, the chrome,
/// then every tab and every view.
fn window_section(out: &mut String, window: &WindowFacts) {
    let focus = if window.focused {
        "focused"
    } else {
        "not focused"
    };
    let full = if window.fullscreen {
        ", full screen"
    } else {
        ""
    };
    line(
        out,
        1,
        &format!(
            "window {} ({focus}{full}), active tab {}",
            window.id.0, window.active.0
        ),
    );
    let input = &window.input;
    line(
        out,
        2,
        &format!("a press would go to: {}", side_name(input.side)),
    );
    line(
        out,
        2,
        &format!("capture: {}", capture_text(input.capture.as_ref())),
    );
    line(out, 2, &format!("holds: {}", holds_text(&input.holds)));
    line(
        out,
        2,
        &format!(
            "system buttons: {}",
            buttons_text(input.system_buttons.as_deref())
        ),
    );
    line(
        out,
        2,
        &format!("pointer events: {}", count_text(&input.pointer_events)),
    );
    line(
        out,
        2,
        &format!("key events: {}", count_text(&input.key_events)),
    );
    line(
        out,
        2,
        &format!(
            "chrome draws the page area: {}",
            yes_no(input.chrome_draws_page)
        ),
    );
    line(
        out,
        2,
        &format!("keyboard: {}", keyboard_text(input.keyboard_view)),
    );
    line(out, 2, &format!("cursor: {}", cursor_text(input.cursor)));
    facts_under(out, 2, "chrome", &input.chrome);
    for tab in &window.tabs {
        line(
            out,
            2,
            &format!(
                "tab {} {} {}",
                tab.id.0,
                tab.address,
                title_length_text(tab.title_length)
            ),
        );
        facts_at(out, 3, &tab.state);
    }
    for (view, facts) in &window.views {
        line(out, 2, &format!("view {}", view.0));
        facts_at(out, 3, facts);
    }
}

/// One open profile: its name, its engine's facts, its windows.
fn profile_section(out: &mut String, profile: &ProfileFacts) {
    line(out, 0, &format!("profile {:?}", profile.name));
    facts_under(out, 1, "engine", &profile.engine);
    for window in &profile.windows {
        window_section(out, window);
    }
}

fn system_windows_section(out: &mut String, windows: &[SystemWindow]) {
    if !windows.is_empty() {
        line(out, 0, "system windows");
        for window in windows {
            line(out, 1, &system_window_line(window));
        }
    }
}

/// The snapshot as plain text, two spaces to a level. A heading is written
/// only where something is under it, so an empty snapshot is its uptime.
pub fn render_snapshot(snapshot: &Snapshot) -> String {
    let mut out = String::new();
    line(&mut out, 0, &format!("uptime {}", span(snapshot.uptime)));
    facts_under(&mut out, 0, "process", &snapshot.process);
    facts_under(&mut out, 0, "system", &snapshot.system);
    system_windows_section(&mut out, &snapshot.system_windows);
    for profile in &snapshot.profiles {
        profile_section(&mut out, profile);
    }
    out
}

/// A text in a block of four-backtick fences, so a line of three
/// backticks inside it stays text.
fn fenced(text: &str) -> String {
    let mut out = String::from("````text\n");
    out.push_str(text);
    if !text.ends_with('\n') {
        out.push('\n');
    }
    out.push_str("````\n");
    out
}

/// A section: its `## ` heading, a blank line, the body, and a blank line
/// before the next section.
fn section(out: &mut String, heading: &str, body: &str) {
    let _ = write!(out, "\n## {heading}\n\n{}\n", body.trim_end());
}

fn render_header(out: &mut String, report: &Report<'_>) {
    let incident = report.incident;
    let _ = write!(out, "# {}: {}\n\n", incident.kind.title(), incident.summary);
    let _ = write!(
        out,
        "- Kind: `{}`\n- When: {} UTC, {} after the browser started\n- Healed by the browser: {}\n",
        incident.kind.slug(),
        stamp(incident.at_unix),
        span(incident.uptime),
        yes_no(incident.healed)
    );
}

fn severity_name(severity: Severity) -> &'static str {
    match severity {
        Severity::Error => "Error",
        Severity::Warning => "Warning",
        Severity::Note => "Note",
    }
}

fn finding_text(number: usize, finding: &Finding) -> String {
    format!(
        "{number}. **{}.** {}\n   {}\n   Owner: `{}`",
        severity_name(finding.severity),
        finding.title,
        finding.detail,
        finding.owner
    )
}

fn findings_body(snapshot: Option<&Snapshot>) -> String {
    let Some(snapshot) = snapshot else {
        return "No snapshot was taken, so there is nothing to read findings from.".to_string();
    };
    let found = findings(snapshot);
    if found.is_empty() {
        return "None: nothing in the snapshot looks wrong.".to_string();
    }
    found
        .iter()
        .enumerate()
        .map(|(index, finding)| finding_text(index + 1, finding))
        .collect::<Vec<_>>()
        .join("\n")
}

fn earlier_line(incident: &Incident) -> String {
    let healed = if incident.healed { " (healed)" } else { "" };
    let report = match incident
        .report
        .as_ref()
        .and_then(|path| path.file_name())
        .and_then(|name| name.to_str())
    {
        Some(name) => format!(", report `{name}`"),
        None => String::new(),
    };
    format!(
        "- {}: `{}` {}{healed}{report}",
        span(incident.uptime),
        incident.kind.slug(),
        incident.summary
    )
}

fn earlier_body(earlier: &[Incident]) -> String {
    if earlier.is_empty() {
        return "Nothing before this.".to_string();
    }
    earlier
        .iter()
        .map(earlier_line)
        .collect::<Vec<_>>()
        .join("\n")
}

fn pointer_test_text(pointer: &PointerTest) -> String {
    let mut text = format!(
        "### Pointer test\n\n- Moves: {}, presses: {}, wheel steps: {}\n",
        pointer.moves, pointer.presses, pointer.wheel
    );
    for fact in &pointer.system {
        let _ = writeln!(text, "- {}", fact_line(fact));
    }
    text
}

fn snapshot_body(report: &Report<'_>) -> String {
    let mut body = String::new();
    if let Some(pointer) = report.pointer_test {
        body.push_str(&pointer_test_text(pointer));
        body.push('\n');
    }
    match report.snapshot {
        Some(snapshot) => body.push_str(&fenced(&render_snapshot(snapshot))),
        None => body.push_str(
            "No snapshot had been taken when this was written. The journal and the log below are what there is.",
        ),
    }
    body
}

fn lines_body(lines: &[JournalLine]) -> String {
    if lines.is_empty() {
        return "Nothing recorded.".to_string();
    }
    let text: String = lines
        .iter()
        .map(|entry| format!("{}\n", entry.to_log_line()))
        .collect();
    fenced(&text)
}

fn stacks_body(stacks: &[Stack]) -> String {
    let mut body = String::new();
    for stack in stacks {
        let _ = write!(body, "### {}\n\n{}\n", stack.title, fenced(&stack.text));
    }
    body
}

fn paths_body(paths: &[PathBuf]) -> String {
    if paths.is_empty() {
        return "None written during this run.".to_string();
    }
    paths
        .iter()
        .map(|path| format!("- `{}`", path.display()))
        .collect::<Vec<_>>()
        .join("\n")
}

/// One incident's report as one Markdown text: the header, then the
/// sections in the order AC2.1 gives, then exactly one final newline.
pub fn render(report: &Report<'_>) -> String {
    let mut out = String::new();
    render_header(&mut out, report);
    let what = if report.detail.is_empty() {
        report.incident.summary.as_str()
    } else {
        report.detail
    };
    section(&mut out, "What happened", what);
    section(&mut out, "Findings", &findings_body(report.snapshot));
    section(
        &mut out,
        "Earlier in this run",
        &earlier_body(report.earlier),
    );
    section(&mut out, "Snapshot", &snapshot_body(report));
    section(&mut out, "Journal", &lines_body(report.journal));
    section(&mut out, "Log", &lines_body(report.log));
    if !report.stacks.is_empty() {
        section(&mut out, "Stacks", &stacks_body(report.stacks));
    }
    section(
        &mut out,
        "The system's reports",
        &paths_body(report.system_reports),
    );
    format!("{}\n", out.trim_end())
}

/// The README written into the diagnostics directory: what each file is
/// and where a reader starts.
pub const README_TEXT: &str = r#"# Diagnostics

These files are written by the browser about itself. Nothing here is sent anywhere. Page addresses are recorded without their query and fragment, and typed text is never recorded.

## Where to start

Read the newest report, the file named `<YYYYMMDD-HHMMSS>-<kind>.md` with the latest time: names sort by time, in UTC. `README.md` and `run-*-post-mortem.md` are not reports and are not what is meant here. The report's **Findings** section names the state that looks wrong and the source file that owns it, and **What happened** says why the report was written. If the browser died and there is no report, look for `run-*-post-mortem.md`. If there is no report at all, read the tail of the newest `run-*.log`.

## The files

| File | What it is |
| --- | --- |
| `README.md` | This file. |
| `run-<YYYYMMDD-HHMMSS>-<pid>.log` | The run log: every line the run recorded, in order. A second part, `...-2.log`, starts after 16 MB. Five runs are kept. |
| `<YYYYMMDD-HHMMSS>-<kind>.md` | A report, one per incident that has one. Fifty are kept. The kinds are listed below. |
| `<report name>-sample-<n>.txt`, `stall-<time>-sample.txt` | Every thread's stack, sampled while the main thread was stuck (macOS). |
| `run-<...>-post-mortem.md` | Written at the start of a run for an earlier run that died without a report. |

The report kinds, one line each:

- `panic`: a panic in the browser's own code.
- `hang`: the main thread stopped answering.
- `tab-crashed`: a tab's page crashed.
- `tab-unresponsive`: a tab's page stopped answering.
- `engine-error`: the engine reported an error.
- `pointer-starved`: the pointer was held back from the page for too long.
- `input-wedge`: input was held by the chrome and nothing released it.
- `requested`: the user asked for a report.

A stall writes no report: it is a line in the run log and a sample.

## Reading a run log

Each line is `<milliseconds since start> <source> <text>`. The sources are `shell`, `profile:<name>`, `window:<id>`, `log` and `incident`. Lines beginning with `#` are not events: the header, copies of the snapshot, and `# clean exit` as the last line of a run that ended on purpose. A run log without `# clean exit` belongs to a run that died, or to the run still going. Pointer moves and plain keys appear only as counts, such as `moves x37`.

## Reading a report

The sections come in this order, one line each:

- **What happened**: why the report was written.
- **Findings**: what looks wrong in the snapshot, worst first, each with the file that owns it.
- **Earlier in this run**: the incidents before this one.
- **Snapshot**: the pointer test, when one ran, then the browser's state at the moment.
- **Journal**: the newest recorded lines.
- **Log**: the newest log lines.
- **Stacks**: the stacks taken for the incident, when there are any.
- **The system's reports**: the system's own crash reports written during the run.

## When the pointer is dead

- The events did not arrive: `pointer-starved`. Read the system's windows in the snapshot.
- They arrived and went to the wrong place: `input-wedge`, or a finding about the pointer capture or a hold.
- They reached the view and the page ignored them: read the view's facts in the snapshot.
"#;

#[cfg(test)]
mod tests {
    use super::*;

    fn url(s: &str) -> Url {
        Url::parse(s).expect("test URL parses")
    }

    #[test]
    fn a_page_address_loses_its_query_its_fragment_and_its_credentials() {
        assert_eq!(
            page_address(&url("https://user:secret@docs.example/a/b?token=abc#frag")),
            "https://docs.example/a/b"
        );
        assert_eq!(
            page_address(&url("http://127.0.0.1:8080/x?y")),
            "http://127.0.0.1:8080/x"
        );
    }

    #[test]
    fn an_address_without_a_host_keeps_what_names_the_page() {
        assert_eq!(page_address(&url("about:blank")), "about:blank");
        assert_eq!(
            page_address(&url("file:///Users/me/page.html?x#y")),
            "file:///Users/me/page.html"
        );
        assert_eq!(
            page_address(&url("view-source:https://a.example/p?q=1")),
            "view-source:https://a.example/p"
        );
        assert_eq!(
            page_address(&url("view-source:https://user:secret@a.example/p?q=1")),
            "view-source:https://a.example/p"
        );
    }

    #[test]
    fn a_blob_address_is_cleaned_like_the_address_it_wraps() {
        let cleaned = page_address(&url("blob:https://user:secret@a.example/0f3c?x#y"));
        assert_eq!(cleaned, "blob:https://a.example/0f3c");
        assert!(!cleaned.contains("secret"), "{cleaned}");
        assert!(!cleaned.contains('?'), "{cleaned}");
    }

    #[test]
    fn an_address_that_is_its_own_content_keeps_only_its_scheme() {
        assert_eq!(page_address(&url("data:text/html,<p>secret</p>")), "data:");
        assert_eq!(page_address(&url("javascript:alert(1)")), "javascript:");
    }

    #[test]
    fn a_title_is_recorded_as_its_length_in_characters() {
        assert_eq!(title_length_text(0), "(no title)");
        assert_eq!(title_length_text(1), "(title: 1 characters)");
        assert_eq!(title_length_text(19), "(title: 19 characters)");
    }

    #[test]
    fn a_tab_is_named_by_its_id_its_address_and_its_title_length_in_the_recorded_quit_line() {
        let tabs = [
            QuitTab {
                id: TabId(1),
                url: url("file:///ci/smoke.html?token=1"),
                title: "Smoke test page".into(),
            },
            QuitTab {
                id: TabId(2),
                url: url("data:text/html,<p>x</p>"),
                title: String::new(),
            },
        ];
        assert_eq!(
            quit_tabs_text(&tabs),
            "tab 1 at file:///ci/smoke.html (title: 15 characters), tab 2 at data: (no title)"
        );
    }

    #[test]
    fn the_titles_line_quotes_each_title_in_the_tabs_order() {
        let tabs = [
            QuitTab {
                id: TabId(1),
                url: url("file:///ci/smoke.html"),
                title: "Smoke test page".into(),
            },
            QuitTab {
                id: TabId(2),
                url: url("data:text/html,<p>x</p>"),
                title: "a \"quoted\" one".into(),
            },
        ];
        assert_eq!(
            quit_titles_text(&tabs),
            "\"Smoke test page\", \"a \\\"quoted\\\" one\""
        );
    }

    /// The two quit lines' targets and texts for the given tabs, after a
    /// delay of two seconds.
    fn quit_lines_for(tabs: &[QuitTab]) -> [QuitLine; 2] {
        quit_lines(Duration::from_secs(2), tabs)
    }

    #[test]
    fn the_recorded_quit_line_takes_the_callers_own_target_and_holds_no_title() {
        let title = "Marker quit-title-7a2e in a title";
        let tabs = [QuitTab {
            id: TabId(1),
            url: url("https://example.com/a?token=1"),
            title: title.into(),
        }];
        let [recorded, _] = quit_lines_for(&tabs);
        assert_eq!(recorded.target, None);
        assert!(
            !recorded.text.contains("quit-title-7a2e"),
            "{}",
            recorded.text
        );
    }

    #[test]
    fn the_titles_line_takes_exactly_the_page_text_target_and_holds_every_title() {
        let tabs = [
            QuitTab {
                id: TabId(1),
                url: url("file:///ci/smoke.html"),
                title: "Marker first-title-3c9d".into(),
            },
            QuitTab {
                id: TabId(2),
                url: url("data:text/html,<p>x</p>"),
                title: "Marker second-title-8b1f".into(),
            },
        ];
        let [_, titles] = quit_lines_for(&tabs);
        assert_eq!(titles.target, Some(PAGE_TEXT_TARGET));
        assert!(titles.text.contains("first-title-3c9d"), "{}", titles.text);
        assert!(titles.text.contains("second-title-8b1f"), "{}", titles.text);
    }

    #[test]
    fn with_no_tabs_both_quit_lines_are_well_formed_as_before() {
        let [recorded, titles] = quit_lines_for(&[]);
        assert_eq!(recorded.target, None);
        assert_eq!(recorded.text, "--exit-after 2.0s: quitting with 0 tab(s): ");
        assert_eq!(titles.target, Some(PAGE_TEXT_TARGET));
        assert_eq!(titles.text, "--exit-after: the tabs' titles: ");
    }

    #[test]
    fn the_quit_lines_keep_their_texts_byte_for_byte() {
        let tabs = [
            QuitTab {
                id: TabId(1),
                url: url("file:///ci/smoke.html?token=1"),
                title: "Smoke test page".into(),
            },
            QuitTab {
                id: TabId(2),
                url: url("data:text/html,<p>x</p>"),
                title: "data:text/html,<p>x</p>".into(),
            },
        ];
        let [recorded, titles] = quit_lines(Duration::from_millis(18_000), &tabs);
        assert_eq!(
            recorded.text,
            "--exit-after 18.0s: quitting with 2 tab(s): tab 1 at file:///ci/smoke.html (title: 15 characters), tab 2 at data: (title: 23 characters)"
        );
        assert_eq!(
            titles.text,
            "--exit-after: the tabs' titles: \"Smoke test page\", \"data:text/html,<p>x</p>\""
        );
    }

    /// A marker in every title of the test below. No text written to a
    /// recorded place may hold it; the titles line may.
    const TITLE_MARKER: &str = "marker-title-4f1c";

    #[test]
    fn no_title_text_reaches_a_recorded_text_and_only_the_titles_line_holds_it() {
        let title = format!("Results {TITLE_MARKER} for data:text/html,<p>x</p>");
        let mut window = window();
        window.tabs[0].title_length = title.chars().count();
        window.tabs[1].title_length = title.chars().count();
        let mut snapshot = snapshot(window);
        snapshot.system_windows.push(system_window("NSPanel"));
        snapshot.system_windows[0].title = WindowTitle::Length(title.chars().count());
        snapshot.system_windows[0].modal = true;
        let incident = Incident {
            kind: IncidentKind::Hang,
            at_unix: 0,
            uptime: Duration::from_secs(1),
            summary: "The main thread stopped answering.".into(),
            healed: false,
            report: None,
        };
        let rendered = render(&report(&incident, Some(&snapshot)));
        let tabs = [
            QuitTab {
                id: TabId(1),
                url: url("https://example.com/a?token=1"),
                title: title.clone(),
            },
            QuitTab {
                id: TabId(2),
                url: url("data:text/html,<p>x</p>"),
                title: title.clone(),
            },
        ];
        let recorded_quit = quit_tabs_text(&tabs);
        let page_text = quit_titles_text(&tabs);
        let snapshot_text = render_snapshot(&snapshot);
        for (place, text) in [
            ("the snapshot", snapshot_text.as_str()),
            ("the report", rendered.as_str()),
            ("the recorded quit line", recorded_quit.as_str()),
        ] {
            assert!(
                !text.contains(TITLE_MARKER),
                "{place} holds the title: {text}"
            );
        }
        assert!(page_text.contains(TITLE_MARKER), "{page_text}");
        let length = title_length_text(title.chars().count());
        assert!(snapshot_text.contains(&length), "{snapshot_text}");
    }

    #[test]
    fn a_variant_is_named_without_what_it_carries() {
        #[derive(Debug)]
        #[expect(
            dead_code,
            reason = "the fields are only read by the derived Debug, which the lint does not count"
        )]
        enum Sample {
            Unit,
            Tuple(u32, String),
            Named { tab: u32, text: String },
        }
        #[derive(Debug)]
        #[expect(
            dead_code,
            reason = "the field is only read by the derived Debug, which the lint does not count"
        )]
        struct Plain {
            a: u32,
        }
        assert_eq!(variant_name(&Sample::Unit), "Unit");
        assert_eq!(variant_name(&Sample::Tuple(7, "typed".into())), "Tuple");
        assert_eq!(
            variant_name(&Sample::Named {
                tab: 1,
                text: "typed".into()
            }),
            "Named"
        );
        assert_eq!(variant_name(&Plain { a: 1 }), "Plain");
    }

    #[test]
    fn naming_a_variant_formats_nothing_it_carries() {
        struct Loud;
        impl std::fmt::Debug for Loud {
            fn fmt(&self, _: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                panic!("formatted")
            }
        }
        #[derive(Debug)]
        enum Holder {
            With(Loud),
        }
        assert_eq!(variant_name(&Holder::With(Loud)), "With");
    }

    #[test]
    fn a_stamp_is_the_utc_date_and_time_in_digits() {
        assert_eq!(stamp(0), "19700101-000000");
        assert_eq!(stamp(951_782_400), "20000229-000000");
        assert_eq!(stamp(1_796_225_487), "20261202-153127");
    }

    #[test]
    fn files_are_named_after_their_time_and_kind() {
        assert_eq!(
            report_file_name(IncidentKind::InputWedge, 0),
            "19700101-000000-input-wedge.md"
        );
        assert_eq!(run_log_name(0, 64021), "run-19700101-000000-64021.log");
    }

    #[test]
    fn every_kind_has_its_own_slug_and_only_a_stall_has_no_report() {
        const ALL_KINDS: [IncidentKind; 10] = [
            IncidentKind::Panic,
            IncidentKind::Hang,
            IncidentKind::Stall,
            IncidentKind::PostMortem,
            IncidentKind::TabCrashed,
            IncidentKind::TabUnresponsive,
            IncidentKind::EngineError,
            IncidentKind::PointerStarved,
            IncidentKind::InputWedge,
            IncidentKind::Requested,
        ];
        let slugs: Vec<&str> = ALL_KINDS.iter().map(|kind| kind.slug()).collect();
        assert_eq!(
            slugs,
            [
                "panic",
                "hang",
                "stall",
                "post-mortem",
                "tab-crashed",
                "tab-unresponsive",
                "engine-error",
                "pointer-starved",
                "input-wedge",
                "requested",
            ]
        );
        let mut distinct = slugs.clone();
        distinct.sort_unstable();
        distinct.dedup();
        assert_eq!(distinct.len(), slugs.len());
        let without_report: Vec<IncidentKind> = ALL_KINDS
            .into_iter()
            .filter(|kind| !kind.has_report())
            .collect();
        assert_eq!(without_report, [IncidentKind::Stall]);
    }

    #[test]
    fn a_span_reads_in_the_unit_that_fits() {
        assert_eq!(span(Duration::from_millis(340)), "340 ms");
        assert_eq!(span(Duration::from_millis(2400)), "2.4 s");
        assert_eq!(span(Duration::from_secs(59)), "59.0 s");
        assert_eq!(span(Duration::from_secs(192)), "3 min 12 s");
        assert_eq!(span(Duration::from_secs(7260)), "2 h 1 min");
    }

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    fn texts(lines: &[JournalLine]) -> Vec<String> {
        lines.iter().map(|line| line.text.clone()).collect()
    }

    #[test]
    fn a_line_is_written_with_its_time_and_its_padded_source() {
        let line = JournalLine {
            at: ms(4567),
            source: "window:1".into(),
            text: "press Left".into(),
        };
        assert_eq!(line.to_log_line(), "0004567 window:1  press Left");
        let late = JournalLine {
            at: ms(12_345_678),
            source: "window:1".into(),
            text: "press Left".into(),
        };
        assert!(late.to_log_line().starts_with("12345678 "));
        let long = JournalLine {
            at: ms(4567),
            source: "profile:work".into(),
            text: "press Left".into(),
        };
        assert_eq!(long.to_log_line(), "0004567 profile:work press Left");
    }

    #[test]
    fn a_line_reads_back_as_it_was_written() {
        let lines = [
            JournalLine {
                at: ms(4567),
                source: "window:1".into(),
                text: "press Left".into(),
            },
            JournalLine {
                at: ms(12_345),
                source: "profile:work".into(),
                text: "press Left".into(),
            },
            JournalLine {
                at: ms(9),
                source: "window:2".into(),
                text: "press  Left (412, 388) -> page tab 7".into(),
            },
        ];
        for line in lines {
            assert_eq!(JournalLine::parse(&line.to_log_line()), Some(line));
        }
    }

    #[test]
    fn what_is_not_a_line_reads_back_as_nothing() {
        assert_eq!(JournalLine::parse("# clean exit"), None);
        assert_eq!(JournalLine::parse(""), None);
        assert_eq!(JournalLine::parse("123 shell x"), None);
        assert_eq!(JournalLine::parse("00x4567 shell x"), None);
        assert_eq!(JournalLine::parse("0004567"), None);
        assert_eq!(JournalLine::parse("0004567 shell"), None);
    }

    #[test]
    fn a_line_break_in_a_text_stays_on_the_line() {
        let line = JournalLine {
            at: ms(1),
            source: "shell".into(),
            text: "a\nb".into(),
        };
        let written = line.to_log_line();
        assert!(!written.contains('\n'));
        assert!(written.ends_with("a\\nb"));
    }

    #[test]
    fn a_recorded_line_is_returned_for_the_run_log() {
        let mut journal = Journal::new(10);
        let done = journal.record(ms(1), "shell", "started");
        let line = JournalLine {
            at: ms(1),
            source: "shell".into(),
            text: "started".into(),
        };
        assert_eq!(done, vec![line.clone()]);
        assert_eq!(journal.tail(10), vec![line]);
    }

    #[test]
    fn counts_of_one_thing_fold_into_one_line() {
        let mut journal = Journal::new(10);
        assert!(
            journal
                .count(ms(10), "window:1", "moves", "(1, 1)")
                .is_empty()
        );
        assert!(
            journal
                .count(ms(20), "window:1", "moves", "(2, 2)")
                .is_empty()
        );
        assert!(
            journal
                .count(ms(30), "window:1", "moves", "(3, 3)")
                .is_empty()
        );
        let tail = journal.tail(10);
        assert_eq!(tail.len(), 1);
        assert_eq!(tail[0].source, "window:1");
        assert_eq!(tail[0].at, ms(30));
        assert_eq!(tail[0].text, "moves x3, last (3, 3)");
    }

    #[test]
    fn a_line_of_its_own_closes_the_count_before_it() {
        let mut journal = Journal::new(10);
        journal.count(ms(10), "window:1", "moves", "(1, 1)");
        journal.count(ms(20), "window:1", "moves", "(2, 2)");
        journal.count(ms(30), "window:1", "moves", "(3, 3)");
        let done = journal.record(ms(40), "window:1", "press Left");
        assert_eq!(done.len(), 2);
        assert_eq!(done[0].at, ms(30));
        assert_eq!(done[0].text, "moves x3, last (3, 3)");
        assert_eq!(done[1].text, "press Left");
        journal.count(ms(41), "window:1", "moves", "(4, 4)");
        assert_eq!(
            texts(&journal.tail(10)).last().map(String::as_str),
            Some("moves x1, last (4, 4)")
        );
    }

    #[test]
    fn a_count_of_another_thing_or_source_closes_the_one_before() {
        let mut journal = Journal::new(10);
        journal.count(ms(10), "window:1", "moves", "a");
        journal.count(ms(20), "window:1", "moves", "b");
        let closed = journal.count(ms(30), "window:1", "keys", "");
        assert_eq!(texts(&closed), ["moves x2, last b"]);
        let closed = journal.count(ms(40), "window:2", "keys", "");
        assert_eq!(closed.len(), 1);
        assert_eq!(closed[0].source, "window:1");
        assert_eq!(closed[0].text, "keys x1");
    }

    #[test]
    fn a_count_with_nothing_to_show_last_says_only_how_many() {
        let mut journal = Journal::new(10);
        journal.count(ms(5), "window:1", "keys", "");
        let flushed = journal.flush();
        assert_eq!(texts(&flushed), ["keys x1"]);
    }

    #[test]
    fn flushing_returns_the_pending_count_once() {
        let mut journal = Journal::new(10);
        journal.count(ms(10), "window:1", "moves", "a");
        journal.count(ms(20), "window:1", "moves", "b");
        assert_eq!(journal.flush().len(), 1);
        assert!(journal.flush().is_empty());
        assert_eq!(texts(&journal.tail(10)), ["moves x2, last b"]);
    }

    #[test]
    fn the_journal_keeps_only_its_newest_lines() {
        let mut journal = Journal::new(3);
        for text in ["a", "b", "c", "d"] {
            journal.record(ms(1), "shell", text);
        }
        assert_eq!(texts(&journal.tail(10)), ["b", "c", "d"]);
        assert_eq!(texts(&journal.tail(2)), ["c", "d"]);
        journal.count(ms(2), "window:1", "moves", "p");
        assert_eq!(texts(&journal.tail(2)), ["d", "moves x1, last p"]);
    }

    fn input() -> InputFacts {
        InputFacts {
            cursor: Some((10.0, 10.0)),
            side: PointerSide::Page,
            capture: None,
            holds: Vec::new(),
            system_buttons: None,
            pointer_events: EventCount {
                count: 40,
                since_last: Some(ms(200)),
            },
            key_events: EventCount {
                count: 12,
                since_last: Some(ms(900)),
            },
            chrome_draws_page: false,
            keyboard_view: Some(TabId(1)),
            chrome: Vec::new(),
        }
    }

    fn tab(id: u64) -> TabFacts {
        TabFacts {
            id: TabId(id),
            title_length: format!("Page {id}").chars().count(),
            address: format!("https://site{id}.example/"),
            state: Vec::new(),
        }
    }

    /// A focused window with tabs 1 and 2, tab 1 active.
    fn window() -> WindowFacts {
        WindowFacts {
            id: WindowId(1),
            focused: true,
            fullscreen: false,
            active: TabId(1),
            input: input(),
            tabs: vec![tab(1), tab(2)],
            views: vec![(TabId(1), Vec::new())],
        }
    }

    fn snapshot(window: WindowFacts) -> Snapshot {
        Snapshot {
            uptime: Duration::from_secs(120),
            process: Vec::new(),
            system: Vec::new(),
            system_windows: Vec::new(),
            profiles: vec![ProfileFacts {
                name: "default".into(),
                engine: Vec::new(),
                windows: vec![window],
            }],
        }
    }

    fn capture(side: PointerSide, view: Option<u64>, buttons: &[&str]) -> CaptureFacts {
        CaptureFacts {
            side,
            view: view.map(TabId),
            buttons: buttons.iter().map(|b| b.to_string()).collect(),
            held_for: Duration::from_secs(42),
        }
    }

    fn system_window(class: &str) -> SystemWindow {
        SystemWindow {
            class: class.into(),
            title: WindowTitle::Length(0),
            frame: [0.0, 0.0, 800.0, 600.0],
            visible: true,
            alpha: 1.0,
            level: 0,
            ignores_pointer: false,
            key: false,
            has_sheet: false,
            modal: false,
            under_pointer: false,
            browser_window: None,
        }
    }

    fn single(mut found: Vec<Finding>) -> Finding {
        assert_eq!(found.len(), 1, "{found:?}");
        found.remove(0)
    }

    fn with_windows(windows: Vec<SystemWindow>) -> Vec<Finding> {
        let mut snapshot = snapshot(window());
        snapshot.system_windows = windows;
        findings(&snapshot)
    }

    /// The default window, quiet of pointer events for 45 s, with a
    /// change applied.
    fn starved(change: impl FnOnce(&mut WindowFacts)) -> Vec<Finding> {
        let mut w = window();
        w.input.pointer_events = EventCount {
            count: 40,
            since_last: Some(Duration::from_secs(45)),
        };
        change(&mut w);
        findings(&snapshot(w))
    }

    /// One finding of each kind the fact rules and the system rules make,
    /// with a capture on tab 2 and a process fact.
    fn mixed_snapshot() -> Snapshot {
        let mut s = snapshot(window());
        s.profiles[0].windows[0].input.pointer_events = EventCount {
            count: 40,
            since_last: Some(Duration::from_secs(45)),
        };
        s.profiles[0].windows[0].input.capture =
            Some(capture(PointerSide::Page, Some(2), &["Left"]));
        s.process = vec![Fact::new("p", "1").concerning("because p")];
        let mut see_through = system_window("NSPanel");
        see_through.under_pointer = true;
        see_through.alpha = 0.0;
        s.system_windows = vec![see_through];
        s
    }

    /// A concern in each of the six places a fact can stand.
    fn concerned_everywhere() -> Snapshot {
        let mut s = snapshot(window());
        s.process = vec![Fact::new("a", "1").concerning("because a")];
        s.system = vec![Fact::new("b", "1").concerning("because b")];
        s.profiles[0].engine = vec![Fact::new("c", "1").concerning("because c")];
        s.profiles[0].windows[0].input.chrome = vec![Fact::new("d", "1").concerning("because d")];
        s.profiles[0].windows[0].tabs[1].state = vec![Fact::new("e", "1").concerning("because e")];
        s.profiles[0].windows[0].views =
            vec![(TabId(1), vec![Fact::new("f", "1").concerning("because f")])];
        s
    }

    #[test]
    fn a_healthy_snapshot_has_no_findings() {
        assert!(findings(&snapshot(window())).is_empty());
        assert!(findings(&Snapshot::default()).is_empty());
    }

    #[test]
    fn a_capture_holding_a_button_the_system_reports_up_is_an_error() {
        let mut w = window();
        w.input.capture = Some(capture(PointerSide::Page, Some(1), &["Left", "Right"]));
        w.input.system_buttons = Some(vec!["Right".into()]);
        let found = single(findings(&snapshot(w)));
        assert_eq!(found.severity, Severity::Error);
        assert!(found.title.contains("holds Left,"), "{}", found.title);
        assert!(!found.title.contains("Right"), "{}", found.title);
        assert!(found.detail.contains("42.0 s"), "{}", found.detail);
        assert!(
            found.detail.contains("page side, tab 1"),
            "{}",
            found.detail
        );
        assert_eq!(found.owner, "crates/osmena-chrome/src/routing.rs");
    }

    #[test]
    fn a_side_panel_capture_holding_a_released_button_names_the_panel() {
        let mut w = window();
        w.views = vec![(TabId(1), Vec::new()), (TabId(50), Vec::new())];
        w.input.capture = Some(capture(PointerSide::Panel, Some(50), &["Left", "Right"]));
        w.input.system_buttons = Some(vec!["Right".into()]);
        let found = single(findings(&snapshot(w)));
        assert!(
            found.detail.contains("by the side panel, tab 50"),
            "{}",
            found.detail
        );
        assert!(!found.detail.contains("panel side"), "{}", found.detail);
    }

    #[test]
    fn a_capture_is_left_alone_when_its_buttons_are_down_or_the_system_was_not_asked() {
        for down in [Some(vec!["Left".into(), "Right".into()]), None] {
            let mut w = window();
            w.input.capture = Some(capture(PointerSide::Page, Some(1), &["Left", "Right"]));
            w.input.system_buttons = down;
            assert!(findings(&snapshot(w)).is_empty());
        }
    }

    #[test]
    fn a_capture_whose_view_is_in_no_window_is_an_error() {
        let mut w = window();
        w.input.capture = Some(capture(PointerSide::Page, Some(9), &["Left"]));
        let found = single(findings(&snapshot(w)));
        assert_eq!(found.severity, Severity::Error);
        assert!(found.title.contains("tab 9"), "{}", found.title);
        assert!(found.title.contains("in no window"), "{}", found.title);
        assert_eq!(found.owner, "crates/osmena-chrome/src/routing.rs");
    }

    #[test]
    fn a_capture_on_a_tab_that_is_not_the_active_one_is_a_warning() {
        let mut w = window();
        w.input.capture = Some(capture(PointerSide::Page, Some(2), &["Left"]));
        let found = single(findings(&snapshot(w)));
        assert_eq!(found.severity, Severity::Warning);
        assert!(found.title.contains("tab 2"), "{}", found.title);
        assert!(
            found.title.contains("not what the window shows"),
            "{}",
            found.title
        );
        assert!(found.detail.contains("shows tab 1"), "{}", found.detail);
    }

    #[test]
    fn a_capture_on_the_active_tab_or_in_the_chrome_is_no_finding() {
        let mut on_active = window();
        on_active.input.capture = Some(capture(PointerSide::Page, Some(1), &["Left"]));
        assert!(findings(&snapshot(on_active)).is_empty());
        let mut in_chrome = window();
        in_chrome.input.capture = Some(capture(PointerSide::Chrome, None, &["Left"]));
        assert!(findings(&snapshot(in_chrome)).is_empty());
    }

    #[test]
    fn a_panel_capture_is_judged_by_the_windows_views() {
        let mut w = window();
        w.views = vec![(TabId(1), Vec::new()), (TabId(50), Vec::new())];
        w.input.capture = Some(capture(PointerSide::Panel, Some(50), &["Left"]));
        assert!(findings(&snapshot(w.clone())).is_empty());
        w.views = vec![(TabId(1), Vec::new())];
        let found = single(findings(&snapshot(w)));
        assert_eq!(found.severity, Severity::Error);
        assert!(found.title.contains("in no window"), "{}", found.title);
    }

    #[test]
    fn a_folder_list_whose_folder_left_the_window_is_an_error() {
        let mut w = window();
        w.input.holds = vec![PointerHold::FolderList(FolderId(4))];
        let found = single(findings(&snapshot(w.clone())));
        assert_eq!(found.severity, Severity::Error);
        assert!(found.title.contains("folder 4"), "{}", found.title);
        assert_eq!(found.owner, "crates/osmena-chrome/src/chrome.rs");
        assert!(found.detail.contains("no age"), "{}", found.detail);
        w.tabs[1].state.push(Fact::new(FOLDER_FACT, "4"));
        assert!(findings(&snapshot(w)).is_empty());
    }

    #[test]
    fn holds_that_full_screen_cannot_draw_are_warnings() {
        let holds = vec![
            PointerHold::Suggestions,
            PointerHold::Prompt,
            PointerHold::Launcher,
            PointerHold::Diagnostics,
        ];
        let mut full = window();
        full.fullscreen = true;
        full.input.holds = holds.clone();
        let found = single(findings(&snapshot(full)));
        assert_eq!(found.severity, Severity::Warning);
        assert!(
            found.title.contains("the address suggestions"),
            "{}",
            found.title
        );
        assert!(found.title.contains("full screen"), "{}", found.title);
        let mut windowed = window();
        windowed.input.holds = holds;
        assert!(findings(&snapshot(windowed)).is_empty());
    }

    #[test]
    fn every_side_and_every_hold_has_its_name() {
        assert_eq!(side_name(PointerSide::Chrome), "chrome");
        assert_eq!(side_name(PointerSide::Page), "page");
        assert_eq!(side_name(PointerSide::Panel), "side panel");
        assert_eq!(hold_name(&PointerHold::Prompt), "a prompt");
        assert_eq!(hold_name(&PointerHold::Launcher), "the Launch Panel");
        assert_eq!(
            hold_name(&PointerHold::Diagnostics),
            "the Diagnostics panel"
        );
        assert_eq!(
            hold_name(&PointerHold::FolderList(FolderId(4))),
            "the folder list (folder 4)"
        );
        assert_eq!(
            hold_name(&PointerHold::Suggestions),
            "the address suggestions"
        );
        assert_eq!(
            hold_name(&PointerHold::ChromePopup),
            "a popup of the chrome"
        );
    }

    #[test]
    fn keys_without_pointer_events_are_a_warning_when_none_ever_came() {
        let mut w = window();
        w.input.pointer_events = EventCount {
            count: 0,
            since_last: None,
        };
        let found = single(findings(&snapshot(w)));
        assert_eq!(found.severity, Severity::Warning);
        assert!(
            found
                .title
                .contains("keys arrive and pointer events do not"),
            "{}",
            found.title
        );
        assert!(found.detail.contains("12 key events"), "{}", found.detail);
        assert!(found.detail.contains("never"), "{}", found.detail);
        assert_eq!(found.owner, "crates/osmena-shell/src/window.rs");
    }

    #[test]
    fn keys_with_a_long_quiet_pointer_are_only_a_note() {
        let found = single(starved(|_| {}));
        assert_eq!(found.severity, Severity::Note);
        assert!(
            found
                .title
                .contains("keys arrive and pointer events do not")
        );
    }

    #[test]
    fn pointer_quiet_is_no_finding_without_recent_keys_or_focus() {
        assert!(
            starved(|w| w.input.key_events.since_last = Some(Duration::from_secs(60))).is_empty()
        );
        assert!(starved(|w| w.input.key_events.count = 2).is_empty());
        assert!(starved(|w| w.focused = false).is_empty());
        assert!(
            starved(|w| w.input.pointer_events.since_last = Some(Duration::from_secs(5)))
                .is_empty()
        );
    }

    #[test]
    fn a_window_of_the_process_over_the_browser_window_is_named() {
        let mut browser = system_window("NSWindow");
        browser.browser_window = Some(WindowId(1));
        let mut panel = system_window("NSPanel");
        panel.under_pointer = true;
        let found = single(with_windows(vec![browser.clone(), panel.clone()]));
        assert_eq!(found.severity, Severity::Warning);
        assert!(found.title.contains("NSPanel"), "{}", found.title);
        assert_eq!(found.owner, "crates/osmena-shell/src/diagnostics/system.rs");
        let mut see_through = panel.clone();
        see_through.alpha = 0.0;
        let found = single(with_windows(vec![browser.clone(), see_through]));
        assert_eq!(found.severity, Severity::Error);
        let mut ignoring = panel.clone();
        ignoring.ignores_pointer = true;
        assert!(with_windows(vec![ignoring]).is_empty());
        let mut hidden = panel.clone();
        hidden.visible = false;
        assert!(with_windows(vec![hidden]).is_empty());
        let mut ours = panel;
        ours.browser_window = Some(WindowId(1));
        assert!(with_windows(vec![ours]).is_empty());
    }

    #[test]
    fn a_sheet_and_a_modal_window_are_each_a_warning() {
        let mut sheet = system_window("NSWindow");
        sheet.browser_window = Some(WindowId(1));
        sheet.has_sheet = true;
        let found = single(with_windows(vec![sheet]));
        assert_eq!(found.severity, Severity::Warning);
        assert!(
            found.title.contains("Window 1 has a sheet"),
            "{}",
            found.title
        );
        assert_eq!(found.owner, "crates/osmena-shell/src/app.rs");
        let mut modal = system_window("NSSavePanel");
        modal.modal = true;
        let found = single(with_windows(vec![modal]));
        assert_eq!(found.severity, Severity::Warning);
        assert!(found.title.contains("modal"), "{}", found.title);
        assert!(found.title.contains("NSSavePanel"), "{}", found.title);
    }

    #[test]
    fn every_fact_with_a_concern_is_a_finding_owned_by_where_it_stands() {
        let found = findings(&concerned_everywhere());
        assert_eq!(found.len(), 6);
        assert!(found.iter().all(|f| f.severity == Severity::Warning));
        let owners: Vec<&str> = found.iter().map(|f| f.owner).collect();
        assert_eq!(
            owners,
            [
                OWNER_SHELL,
                OWNER_SYSTEM,
                OWNER_ENGINE,
                OWNER_HOLDS,
                OWNER_MODEL,
                OWNER_ENGINE
            ]
        );
        let titles: Vec<&str> = found.iter().map(|f| f.title.as_str()).collect();
        for (title, place) in titles.iter().zip([
            "The process",
            "The system",
            "engine of profile \"default\"",
            "chrome",
            "tab 2",
            "view 1",
        ]) {
            assert!(title.contains(place), "{title}");
        }
        let details: Vec<&str> = found.iter().map(|f| f.detail.as_str()).collect();
        assert_eq!(
            details,
            [
                "because a",
                "because b",
                "because c",
                "because d",
                "because e",
                "because f"
            ]
        );
        let mut quiet = snapshot(window());
        quiet.process = vec![Fact::new("a", "1")];
        assert!(findings(&quiet).is_empty());
    }

    #[test]
    fn findings_are_ordered_worst_first_and_keep_their_order_within_a_severity() {
        let found = findings(&mixed_snapshot());
        let severities: Vec<Severity> = found.iter().map(|f| f.severity).collect();
        assert_eq!(
            severities,
            [
                Severity::Error,
                Severity::Warning,
                Severity::Warning,
                Severity::Note
            ]
        );
        assert!(found[1].title.contains("tab 2"), "{}", found[1].title);
        assert!(found[2].title.contains("The process"), "{}", found[2].title);
    }

    #[test]
    fn every_owner_names_a_file() {
        let all = findings(&mixed_snapshot())
            .into_iter()
            .chain(findings(&concerned_everywhere()));
        for finding in all {
            assert!(
                finding.owner.contains("crates/osmena-"),
                "{}",
                finding.owner
            );
            assert!(finding.owner.contains(".rs"), "{}", finding.owner);
        }
    }

    fn incident(kind: IncidentKind) -> Incident {
        Incident {
            kind,
            at_unix: 1_796_225_487,
            uptime: Duration::from_secs(724),
            summary: "the summary".into(),
            healed: false,
            report: None,
        }
    }

    fn report<'a>(incident: &'a Incident, snapshot: Option<&'a Snapshot>) -> Report<'a> {
        Report {
            incident,
            detail: "",
            earlier: &[],
            snapshot,
            pointer_test: None,
            journal: &[],
            log: &[],
            stacks: &[],
            system_reports: &[],
        }
    }

    fn headings(text: &str) -> Vec<&str> {
        text.lines().filter(|l| l.starts_with("## ")).collect()
    }

    fn has_line(text: &str, line: &str) -> bool {
        text.lines().any(|l| l.trim() == line)
    }

    #[test]
    fn a_report_has_its_sections_in_order() {
        let wedge = incident(IncidentKind::InputWedge);
        let snap = snapshot(window());
        let journal = [JournalLine {
            at: ms(4567),
            source: "window:1".into(),
            text: "press Left".into(),
        }];
        let log = [JournalLine {
            at: ms(4570),
            source: "log".into(),
            text: "DEBUG tab 7: focus = true".into(),
        }];
        let stacks = [Stack {
            title: "Main thread".into(),
            text: "frame one\nframe two\n".into(),
        }];
        let system = [PathBuf::from("/d/x.ips")];
        let mut r = report(&wedge, Some(&snap));
        r.journal = &journal[..];
        r.log = &log[..];
        r.stacks = &stacks[..];
        r.system_reports = &system[..];
        let text = render(&r);
        assert_eq!(
            headings(&text),
            [
                "## What happened",
                "## Findings",
                "## Earlier in this run",
                "## Snapshot",
                "## Journal",
                "## Log",
                "## Stacks",
                "## The system's reports",
            ]
        );
        assert_eq!(text.lines().next(), Some("# Input wedge: the summary"));
        assert!(text.ends_with('\n'));
        assert!(!text.ends_with("\n\n"));
    }

    #[test]
    fn a_report_without_stacks_has_no_stacks_section() {
        let wedge = incident(IncidentKind::InputWedge);
        let snap = snapshot(window());
        let text = render(&report(&wedge, Some(&snap)));
        assert_eq!(
            headings(&text),
            [
                "## What happened",
                "## Findings",
                "## Earlier in this run",
                "## Snapshot",
                "## Journal",
                "## Log",
                "## The system's reports",
            ]
        );
    }

    #[test]
    fn a_report_written_before_any_snapshot_says_so_and_keeps_the_journal_and_the_log() {
        let wedge = incident(IncidentKind::InputWedge);
        let journal = [JournalLine {
            at: ms(1),
            source: "window:1".into(),
            text: "press Left".into(),
        }];
        let log = [JournalLine {
            at: ms(2),
            source: "log".into(),
            text: "DEBUG x".into(),
        }];
        let mut r = report(&wedge, None);
        r.journal = &journal[..];
        r.log = &log[..];
        let text = render(&r);
        assert!(text.contains("No snapshot had been taken"), "{text}");
        assert!(
            text.contains("No snapshot was taken, so there is nothing to read findings from."),
            "{text}"
        );
        assert!(text.contains(&journal[0].to_log_line()), "{text}");
        assert!(text.contains(&log[0].to_log_line()), "{text}");
    }

    #[test]
    fn the_header_says_the_kind_the_time_and_whether_it_was_healed() {
        let wedge = incident(IncidentKind::InputWedge);
        let text = render(&report(&wedge, None));
        assert!(text.contains("- Kind: `input-wedge`"), "{text}");
        assert!(text.contains("20261202-153127 UTC"), "{text}");
        assert!(
            text.contains("12 min 4 s after the browser started"),
            "{text}"
        );
        assert!(text.contains("Healed by the browser: no"), "{text}");
        let mut healed = wedge.clone();
        healed.healed = true;
        assert!(
            render(&report(&healed, None)).contains("Healed by the browser: yes"),
            "healed"
        );
    }

    #[test]
    fn what_happened_is_the_detail_or_else_the_summary() {
        let wedge = incident(IncidentKind::InputWedge);
        let mut r = report(&wedge, None);
        r.detail = "panicked at src/x.rs:3";
        assert!(
            render(&r).contains("## What happened\n\npanicked at src/x.rs:3\n"),
            "detail"
        );
        assert!(
            render(&report(&wedge, None)).contains("## What happened\n\nthe summary\n"),
            "summary"
        );
    }

    #[test]
    fn findings_are_numbered_worst_first_with_their_owners() {
        let wedge = incident(IncidentKind::InputWedge);
        let snap = mixed_snapshot();
        let text = render(&report(&wedge, Some(&snap)));
        let error = text.find("1. **Error.**").expect("the error comes first");
        let warning = text.find("**Warning.**").expect("a warning follows");
        let note = text.find("**Note.**").expect("a note comes last");
        assert!(error < warning && warning < note, "{text}");
        assert!(
            text.contains("Owner: `crates/osmena-chrome/src/routing.rs`"),
            "{text}"
        );
        let healthy = snapshot(window());
        assert!(
            render(&report(&wedge, Some(&healthy)))
                .contains("None: nothing in the snapshot looks wrong."),
            "healthy"
        );
    }

    #[test]
    fn earlier_incidents_are_listed_with_their_reports() {
        let wedge = incident(IncidentKind::InputWedge);
        let earlier = [
            Incident {
                kind: IncidentKind::Stall,
                at_unix: 1_796_225_400,
                uptime: Duration::from_secs(31),
                summary: "stall 2.4 s in pump/engine.spin".into(),
                healed: false,
                report: None,
            },
            Incident {
                kind: IncidentKind::InputWedge,
                at_unix: 1_796_225_000,
                uptime: Duration::from_secs(542),
                summary: "capture held Right for 3.1 s".into(),
                healed: true,
                report: Some(PathBuf::from("/d/20261202-152825-input-wedge.md")),
            },
        ];
        let mut r = report(&wedge, None);
        r.earlier = &earlier[..];
        let text = render(&r);
        assert!(
            text.contains("- 31.0 s: `stall` stall 2.4 s in pump/engine.spin"),
            "{text}"
        );
        assert!(
            text.contains("(healed), report `20261202-152825-input-wedge.md`"),
            "{text}"
        );
        assert!(!text.contains("/d/"), "{text}");
        assert!(
            render(&report(&wedge, None))
                .contains("## Earlier in this run\n\nNothing before this.\n")
        );
    }

    #[test]
    fn the_pointer_test_stands_at_the_head_of_the_snapshot() {
        let wedge = incident(IncidentKind::InputWedge);
        let pointer = PointerTest {
            moves: 12,
            presses: 2,
            wheel: 0,
            system: vec![Fact::new("pointer", "(455, 402)")],
        };
        let snap = snapshot(window());
        let mut r = report(&wedge, Some(&snap));
        r.pointer_test = Some(&pointer);
        let text = render(&r);
        assert!(text.contains("### Pointer test"), "{text}");
        assert!(
            text.contains("Moves: 12, presses: 2, wheel steps: 0"),
            "{text}"
        );
        assert!(text.contains("- pointer: (455, 402)"), "{text}");
        let at = |heading: &str| text.find(heading).expect(heading);
        assert!(at("## Snapshot") < at("### Pointer test"));
        assert!(at("### Pointer test") < at("## Journal"));
        let mut without = report(&wedge, None);
        without.pointer_test = Some(&pointer);
        let text = render(&without);
        assert!(text.contains("### Pointer test"), "{text}");
        let at = |heading: &str| text.find(heading).expect(heading);
        assert!(at("## Snapshot") < at("### Pointer test"), "{text}");
        assert!(at("### Pointer test") < at("## Journal"), "{text}");
    }

    #[test]
    fn stacks_are_printed_whole_under_their_titles() {
        let wedge = incident(IncidentKind::InputWedge);
        let stacks = [Stack {
            title: "Main thread, sample at 2 s".into(),
            text: "one\n```\ntwo\n".into(),
        }];
        let mut r = report(&wedge, None);
        r.stacks = &stacks[..];
        let text = render(&r);
        assert!(text.contains("### Main thread, sample at 2 s"), "{text}");
        let block = "````text\none\n```\ntwo\n````\n";
        let start = text
            .find(block)
            .expect("the stack is fenced whole, in four backticks");
        let heading = text
            .find("## The system's reports")
            .expect("the heading follows");
        assert!(heading > start + block.len(), "{text}");
    }

    #[test]
    fn empty_tails_and_no_system_reports_say_so() {
        let wedge = incident(IncidentKind::InputWedge);
        let text = render(&report(&wedge, None));
        assert_eq!(text.matches("Nothing recorded.").count(), 2, "{text}");
        assert_eq!(
            text.matches("None written during this run.").count(),
            1,
            "{text}"
        );
    }

    #[test]
    fn a_snapshot_prints_where_a_press_would_go_and_why() {
        let mut w = window();
        w.fullscreen = true;
        w.input.capture = Some(capture(PointerSide::Page, Some(1), &["Left"]));
        w.input.holds = vec![PointerHold::FolderList(FolderId(4)), PointerHold::Prompt];
        w.input.system_buttons = Some(vec![]);
        w.input.chrome = vec![Fact::new("dragged", "nothing")];
        w.tabs[0].state = vec![Fact::new(FOLDER_FACT, "4")];
        w.views = vec![(TabId(1), vec![Fact::new("focused", "true")])];
        let text = render_snapshot(&snapshot(w));
        for expected in [
            "window 1 (focused, full screen), active tab 1",
            "a press would go to: page",
            "capture: page side, tab 1, Left, held 42.0 s",
            "holds: the folder list (folder 4), a prompt",
            "system buttons: none down",
            "pointer events: 40, the last 200 ms ago",
            "key events: 12, the last 900 ms ago",
            "chrome draws the page area: no",
            "keyboard: tab 1",
            "cursor: (10.0, 10.0)",
            "chrome",
            "dragged: nothing",
            "tab 1 https://site1.example/ (title: 6 characters)",
            "folder: 4",
            "tab 2 https://site2.example/ (title: 6 characters)",
            "view 1",
            "focused: true",
        ] {
            assert!(
                has_line(&text, expected),
                "missing {expected:?} in:\n{text}"
            );
        }
    }

    #[test]
    fn a_snapshot_says_what_was_not_asked_and_what_is_not_there() {
        let text = render_snapshot(&snapshot(window()));
        assert!(has_line(&text, "capture: none"), "{text}");
        assert!(has_line(&text, "holds: none"), "{text}");
        assert!(has_line(&text, "system buttons: not asked"), "{text}");
        let mut w = window();
        w.input.cursor = None;
        w.input.keyboard_view = None;
        w.input.pointer_events = EventCount::default();
        let text = render_snapshot(&snapshot(w));
        assert!(has_line(&text, "cursor: outside"), "{text}");
        assert!(has_line(&text, "keyboard: the chrome"), "{text}");
        assert!(has_line(&text, "pointer events: 0, never"), "{text}");
    }

    #[test]
    fn a_concerning_fact_is_marked_in_the_snapshot() {
        let mut snap = snapshot(window());
        snap.process = vec![Fact::new("spinning", "true").concerning("left set")];
        assert!(
            render_snapshot(&snap).contains("  spinning: true  (!) left set\n"),
            "marked"
        );
    }

    #[test]
    fn the_systems_windows_are_listed_with_what_is_true_of_them() {
        let mut browser = system_window("NSWindow");
        browser.title = WindowTitle::Shown("Example Domain".into());
        browser.key = true;
        browser.under_pointer = true;
        browser.browser_window = Some(WindowId(1));
        let mut hidden = system_window("NSPanel");
        hidden.visible = false;
        let mut snap = snapshot(window());
        snap.system_windows = vec![browser, hidden];
        let text = render_snapshot(&snap);
        let first = text
            .lines()
            .find(|l| l.contains("Example Domain"))
            .expect("the browser window is listed");
        assert!(first.contains("alpha 1.00"), "{first}");
        assert!(first.contains("key"), "{first}");
        assert!(first.contains("browser window 1"), "{first}");
        assert!(first.contains("under the pointer"), "{first}");
        assert!(!first.contains("modal"), "{first}");
        let second = text
            .lines()
            .find(|l| l.contains("NSPanel"))
            .expect("the hidden window is listed");
        assert!(second.contains("hidden"), "{second}");
    }

    #[test]
    fn an_empty_snapshot_is_its_uptime_alone() {
        assert_eq!(render_snapshot(&Snapshot::default()), "uptime 0 ms\n");
    }

    #[test]
    fn a_rendered_report_carries_no_query_and_no_fragment() {
        let mut snap = snapshot(window());
        snap.profiles[0].windows[0].tabs[0].address =
            page_address(&url("https://mail.example/inbox?token=abc#msg-9"));
        let wedge = incident(IncidentKind::InputWedge);
        let text = render(&report(&wedge, Some(&snap)));
        assert!(text.contains("https://mail.example/inbox"), "{text}");
        assert!(!text.contains("token"), "{text}");
        assert!(!text.contains("msg-9"), "{text}");
    }

    #[test]
    fn the_readme_says_what_the_files_are_and_where_to_start() {
        assert!(
            !README_TEXT.contains("newest `*.md`"),
            "the README still sends the reader to the newest *.md"
        );
        for needle in [
            "## Where to start",
            "## The files",
            "run-",
            "post-mortem",
            "# clean exit",
        ] {
            assert!(README_TEXT.contains(needle), "missing {needle}");
        }
        for slug in [
            "panic",
            "hang",
            "tab-crashed",
            "tab-unresponsive",
            "engine-error",
            "pointer-starved",
            "input-wedge",
            "requested",
        ] {
            assert!(README_TEXT.contains(&format!("`{slug}`")), "missing {slug}");
        }
        for section in [
            "What happened",
            "Findings",
            "Earlier in this run",
            "Snapshot",
            "Journal",
            "Log",
            "Stacks",
            "The system's reports",
        ] {
            assert!(README_TEXT.contains(section), "missing {section}");
        }
        for name in [
            concat!("Pal", "adin"),
            concat!("Naut", "ilus"),
            concat!("Ser", "vo"),
            concat!("Chrom", "ium"),
        ] {
            assert!(!README_TEXT.contains(name), "names {name}");
        }
    }
}
