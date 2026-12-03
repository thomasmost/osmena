//! What a browser was doing when it froze, crashed or stopped answering
//! the pointer: one recorder per process, a run log on disk, and a
//! report per incident, all under `<data dir>/diagnostics/`. The types,
//! the findings and the report's text are `osmena_core::diagnostics`;
//! this module owns the files and the process-wide state.

use std::cell::{Cell, RefCell};
use std::fs::File;
use std::io::Write;
use std::ops::{Deref, DerefMut};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError, RwLock, TryLockError};
use std::time::{Duration, Instant};

use osmena_core::diagnostics::{
    Incident, IncidentKind, JOURNAL_CAPACITY, JOURNAL_TAIL, Journal, JournalLine, LOG_CAPACITY,
    LOG_TAIL, PointerTest, Report, Snapshot, Stack, render, render_snapshot, report_file_name,
    run_log_name,
};

#[cfg(feature = "test-hooks")]
pub(crate) mod faults;
pub(crate) mod lines;
mod logger;
pub(crate) mod panel;
pub(crate) mod post_mortem;
mod retention;
mod run_log;
pub(crate) mod starvation;
pub(crate) mod system;
pub(crate) mod watchdog;

/// A build without the hooks was asked for a fault: say so, once.
#[cfg(not(feature = "test-hooks"))]
pub(crate) fn warn_of_faults_asked() {
    if std::env::var_os("OSMENA_TEST_FAULT").is_some() {
        log::warn!(
            "OSMENA_TEST_FAULT is set, but this build has no test hooks: build with `--features test-hooks`"
        );
    }
}

/// Installs the browser's logger behind the run log's tee (see `logger`).
pub use logger::install_logger;

mod panic;

/// The logger helpers the shell uses to pick what the run log records.
pub(crate) use logger::{crate_of, record_targets, scrub};
/// Installs the recorder's panic hook over whatever hook is there.
pub(crate) use panic::install_panic_hook;

/// The first line of a browser's `main`: when this process was started as
/// the exit watcher of a run log, it writes that run's post-mortem if the
/// browser ended without saying so, and returns the code to exit with.
pub use post_mortem::watch_if_asked;

/// What a run log's first two lines say.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct RunHeader {
    /// The browser's name, from its `Brand`.
    pub brand: String,
    /// The CI build number, or "local".
    pub build: String,
    /// The engine's name and version, "<name> <version>".
    pub engine: String,
    /// The operating system's family, its version on macOS, and the architecture.
    pub system: String,
    /// The process id, as the run log's name carries it.
    pub pid: u32,
    /// When the run started, in seconds since the Unix epoch.
    pub start_unix: u64,
}

/// An automatic report of one kind is written at most this often.
pub(crate) const REPORT_EVERY: Duration = Duration::from_secs(60);
/// A copy of the snapshot goes into the run log at most this often.
pub(crate) const COPY_EVERY: Duration = Duration::from_secs(60);
/// How long the panic hook tries for the recorder's lock.
const PANIC_PATIENCE: Duration = Duration::from_millis(200);

/// What a report has beyond its kind and its summary.
#[derive(Default)]
pub(crate) struct ReportParts {
    /// More than the summary: a panic's message and place, a hang's phase.
    pub detail: String,
    /// The state to show: a fresh one, or the last one published.
    pub snapshot: Option<Snapshot>,
    /// The result of a pointer test, when the report is about one.
    pub pointer_test: Option<PointerTest>,
    /// Thread backtraces to include, each with its title.
    pub stacks: Vec<Stack>,
    /// The browser put it right itself.
    pub healed: bool,
    /// Outside the one-a-minute limit.
    pub forced: bool,
}

/// What the panic hook did about one panic: the report it wrote, the
/// report of the same place written earlier in this run, or nothing that
/// names a file.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum PanicNote {
    /// The report of this panic (a bare report too), with its path.
    Written(PathBuf),
    /// This place was reported earlier in the run, and that report's path.
    Earlier(PathBuf),
    /// No report could be written, or the recorder is not running.
    Nothing,
}

/// What the panic hook read off a panic.
pub(crate) struct Panicked {
    /// The panic's message, or a note that its payload is not text.
    pub message: String,
    /// "file:line:column", the site.
    pub place: String,
    /// The panicking thread's name, or "unnamed".
    pub thread: String,
    /// The backtrace, captured on the panicking thread.
    pub backtrace: String,
    /// What the main thread was doing.
    pub phase: &'static str,
}

struct Inner {
    log: Option<run_log::RunLog>,
    journal: Journal,
    log_lines: Journal,
    incidents: Vec<Incident>,
    snapshot: Option<Snapshot>,
    /// When a copy of the snapshot last went into the run log, and what
    /// it was with its clocks stilled (`steady`).
    last_copy: Option<(Duration, Snapshot)>,
    /// When a report of each kind was last written.
    last_report: Vec<(IncidentKind, Instant)>,
    /// The panic sites seen in this run: how often each was seen, and the
    /// path of its report when one was written.
    panic_sites: Vec<(String, u32, Option<PathBuf>)>,
}

/// One run's recorder: the journal, the log, the incidents and the last
/// snapshot, behind one lock. `start` makes the process's one; tests make
/// their own on a temporary directory.
pub(crate) struct Recorder {
    /// Where reports go; `None` when the directory could not be made or
    /// written, and then nothing is written at all.
    dir: Option<PathBuf>,
    header: RunHeader,
    started: Instant,
    inner: Mutex<Inner>,
    /// A second handle on the part of the run log being written, for the
    /// panic hook without the lock. The run log replaces its contents when
    /// it rolls over to a second part, and empties them when it cannot
    /// write through one: the slot is then `None`, and a bare report writes
    /// its file without the run log's line. `None` here means there is no
    /// run log at all.
    spare: Option<Arc<Mutex<Option<File>>>>,
    ended: AtomicBool,
}

thread_local! {
    /// This thread is inside a recording call: a log record that arrives
    /// now (from a `Debug` impl, from the logger beneath) is not recorded.
    static BUSY: Cell<bool> = const { Cell::new(false) };
    /// What the panic hook did about this thread's latest panic, until
    /// `take_panic_note` takes it.
    static PANIC_NOTE: RefCell<Option<PanicNote>> = const { RefCell::new(None) };
}

/// Leave what the panic hook did about this thread's panic. Only the
/// hook calls it. Nothing that can panic runs while the cell is borrowed:
/// the only code in the borrow is the replacement of an old value, which
/// is a drop of a path. A borrow that is already held (which cannot
/// happen here) is skipped rather than waited for.
fn set_panic_note(note: PanicNote) {
    let _ = PANIC_NOTE.try_with(|cell| {
        if let Ok(mut slot) = cell.try_borrow_mut() {
            *slot = Some(note);
        }
    });
}

/// What the panic hook left for this thread's latest panic, taken: a
/// second call gives `PanicNote::Nothing`. A boundary takes it right
/// after it catches a panic, before anything else can panic on the thread.
pub(crate) fn take_panic_note() -> PanicNote {
    PANIC_NOTE
        .try_with(|cell| cell.try_borrow_mut().ok().and_then(|mut slot| slot.take()))
        .ok()
        .flatten()
        .unwrap_or(PanicNote::Nothing)
}

/// Stands in for the panic hook in a test: leaves `note` as the hook would.
#[cfg(test)]
pub(crate) fn note_panic_for_test(note: PanicNote) {
    set_panic_note(note);
}

/// The recorder's lock, held with `BUSY` set on this thread until the guard
/// is dropped. Every method that takes the lock does so through
/// `Recorder::lock`, so a log record that the thread makes while holding it
/// passes on unrecorded instead of asking for the lock again.
struct Locked<'a> {
    inner: MutexGuard<'a, Inner>,
    /// Declared after `inner`, so that the lock is let go first.
    _busy: Mark,
}

impl Deref for Locked<'_> {
    type Target = Inner;

    fn deref(&self) -> &Inner {
        &self.inner
    }
}

impl DerefMut for Locked<'_> {
    fn deref_mut(&mut self) -> &mut Inner {
        &mut self.inner
    }
}

impl Recorder {
    /// Open a recorder writing under `dir`. Never fails: when the
    /// directory or the run log cannot be made, the recorder keeps
    /// everything in memory, writes nothing, and the second value says
    /// why, for the caller to log once.
    pub(crate) fn open(dir: &Path, header: RunHeader, cap: u64) -> (Recorder, Option<String>) {
        let made =
            retention::prepare(dir).and_then(|()| run_log::RunLog::create(dir, &header, cap));
        let (dir, log, spare, problem) = match made {
            Ok(log) => {
                let spare = Some(log.spare());
                (Some(dir.to_path_buf()), Some(log), spare, None)
            }
            Err(error) => (None, None, None, Some(error.to_string())),
        };
        let recorder = Recorder {
            dir,
            header,
            started: Instant::now(),
            inner: Mutex::new(Inner {
                log,
                journal: Journal::new(JOURNAL_CAPACITY),
                log_lines: Journal::new(LOG_CAPACITY),
                incidents: Vec::new(),
                snapshot: None,
                last_copy: None,
                last_report: Vec::new(),
                panic_sites: Vec::new(),
            }),
            spare,
            ended: AtomicBool::new(false),
        };
        (recorder, problem)
    }

    /// A panic: one report per site per run, written on the panicking
    /// thread. A site seen before adds a counted journal line. Never
    /// waits for the lock longer than `PANIC_PATIENCE`. The note says
    /// what became of the report, for the panic hook to leave.
    pub(crate) fn panicked(&self, panic: &Panicked) -> PanicNote {
        let system_reports = self.system_reports();
        let deadline = Instant::now() + PANIC_PATIENCE;
        let guard = loop {
            match self.inner.try_lock() {
                Ok(guard) => break Some(guard),
                Err(TryLockError::Poisoned(poisoned)) => break Some(poisoned.into_inner()),
                Err(TryLockError::WouldBlock) if Instant::now() < deadline => {
                    std::thread::sleep(Duration::from_millis(10));
                }
                Err(TryLockError::WouldBlock) => break None,
            }
        };
        let _mark = Mark::set();
        match guard {
            Some(mut inner) => self.panicked_locked(&mut inner, panic, &system_reports),
            None => match self.bare_report(panic) {
                Some(path) => PanicNote::Written(path),
                None => PanicNote::Nothing,
            },
        }
    }

    fn panicked_locked(
        &self,
        inner: &mut Inner,
        panic: &Panicked,
        system_reports: &[PathBuf],
    ) -> PanicNote {
        if let Some((_, count, report)) = inner
            .panic_sites
            .iter_mut()
            .find(|(site, _, _)| *site == panic.place)
        {
            *count += 1;
            let note = match report {
                Some(path) => PanicNote::Earlier(path.clone()),
                None => PanicNote::Nothing,
            };
            let text = format!("panic again at {} (x{count})", panic.place);
            let lines = inner.journal.record(self.uptime(), "incident", &text);
            Self::put(inner, lines);
            return note;
        }
        inner.panic_sites.push((panic.place.clone(), 1, None));
        let parts = ReportParts {
            detail: format!(
                "Message: {}\nPlace: {}\nThread: {}\nPhase of the main thread: {}\n",
                panic.message, panic.place, panic.thread, panic.phase
            ),
            stacks: vec![Stack {
                title: format!("Backtrace of thread {}", panic.thread),
                text: panic.backtrace.clone(),
            }],
            forced: true,
            ..Default::default()
        };
        let summary = format!("{} at {}", first_line(&panic.message), panic.place);
        let saved = self.report_locked(inner, IncidentKind::Panic, &summary, parts, system_reports);
        if let (Some(path), Some(site)) = (&saved, inner.panic_sites.last_mut()) {
            site.2 = Some(path.clone());
        }
        match saved {
            Some(path) => PanicNote::Written(path),
            None => PanicNote::Nothing,
        }
    }

    /// The report of a panic the recorder could not take the lock for:
    /// no journal and no incident list, written through the spare handle.
    fn bare_report(&self, panic: &Panicked) -> Option<PathBuf> {
        let line = format!(
            "{:07} incident  panic {} at {} (recorder busy: bare report)\n",
            self.uptime().as_millis(),
            first_line(&panic.message),
            panic.place
        );
        if let Some(spare) = &self.spare {
            let mut taken = match spare.try_lock() {
                Ok(slot) => Some(slot),
                Err(TryLockError::Poisoned(poisoned)) => Some(poisoned.into_inner()),
                Err(TryLockError::WouldBlock) => None,
            };
            // An empty slot (no copy of the part could be taken) skips the line.
            if let Some(file) = taken.as_mut().and_then(|slot| slot.as_mut()) {
                let _ = file.write_all(line.as_bytes());
            }
        }
        let dir = self.dir.as_ref()?;
        let path = free_name(dir, &report_file_name(IncidentKind::Panic, unix_now()));
        let text = format!(
            "# Panic\n\nThe recorder was busy when this was written, so the journal, the log \
             and the snapshot are missing: read the run log `{}` beside this file.\n\n\
             Message: {}\nPlace: {}\nThread: {}\nPhase of the main thread: {}\n\n\
             ## Backtrace\n\n```text\n{}\n```\n",
            run_log_name(self.header.start_unix, self.header.pid),
            panic.message,
            panic.place,
            panic.thread,
            panic.phase,
            panic.backtrace
        );
        std::fs::write(&path, text).ok().map(|()| path)
    }

    /// Time since the recorder was opened: the run's uptime.
    pub(crate) fn uptime(&self) -> Duration {
        self.started.elapsed()
    }

    /// The directory reports go to, or `None` when it could not be used.
    pub(crate) fn dir(&self) -> Option<&Path> {
        self.dir.as_deref()
    }

    /// The run log's first part's path, or `None` when there is no run log.
    pub(crate) fn run_log_path(&self) -> Option<PathBuf> {
        self.lock().log.as_ref().map(run_log::RunLog::path)
    }

    /// The recorder's lock, with `BUSY` set for as long as it is held (see
    /// `Locked`). Every method that takes the lock goes through here.
    fn lock(&self) -> Locked<'_> {
        let busy = Mark::set();
        Locked {
            inner: self.inner.lock().unwrap_or_else(PoisonError::into_inner),
            _busy: busy,
        }
    }

    /// The only place a journal line reaches the file.
    fn put(inner: &mut Inner, lines: Vec<JournalLine>) {
        if let Some(log) = inner.log.as_mut() {
            for line in lines {
                log.line(&line.to_log_line());
            }
        }
    }

    /// A journal line from `source`, written to the run log before this
    /// returns. Nothing once the run has ended.
    pub(crate) fn journal(&self, source: &str, text: &str) {
        if self.ended.load(Ordering::Relaxed) {
            return;
        }
        busy(|| {
            let mut inner = self.lock();
            let lines = inner.journal.record(self.uptime(), source, text);
            Self::put(&mut inner, lines);
        });
    }

    /// A counted event: a line only when something else is recorded next
    /// (see `Journal::count`). Nothing once the run has ended.
    pub(crate) fn count(&self, source: &str, what: &str, last: &str) {
        if self.ended.load(Ordering::Relaxed) {
            return;
        }
        busy(|| {
            let mut inner = self.lock();
            let lines = inner.journal.count(self.uptime(), source, what, last);
            Self::put(&mut inner, lines);
        });
    }

    /// A line of the browser's log, kept apart from the journal and written
    /// to the run log. Nothing once the run has ended.
    pub(crate) fn log_line(&self, text: &str) {
        if self.ended.load(Ordering::Relaxed) {
            return;
        }
        busy(|| {
            let mut inner = self.lock();
            let lines = inner.log_lines.record(self.uptime(), "log", text);
            Self::put(&mut inner, lines);
        });
    }

    /// An incident with no report: a journal line and a place in the list.
    pub(crate) fn incident(&self, kind: IncidentKind, summary: &str, healed: bool) -> Incident {
        let incident = Incident {
            kind,
            at_unix: unix_now(),
            uptime: self.uptime(),
            summary: summary.to_string(),
            healed,
            report: None,
        };
        busy(|| {
            let mut inner = self.lock();
            let lines = inner
                .journal
                .record(self.uptime(), "incident", &incident_text(&incident));
            Self::put(&mut inner, lines);
            inner.incidents.push(incident.clone());
        });
        incident
    }

    /// An incident with a report, unless the per-kind limit holds it back
    /// (then an incident only). `Some(path)` when a file was written.
    pub(crate) fn report(
        &self,
        kind: IncidentKind,
        summary: &str,
        parts: ReportParts,
    ) -> Option<PathBuf> {
        let system_reports = self.system_reports();
        busy(|| {
            let mut inner = self.lock();
            self.report_locked(&mut inner, kind, summary, parts, &system_reports)
        })
        .flatten()
    }

    /// The system's own reports of this executable since the run began.
    /// Never called with the lock held: it lists two directories.
    fn system_reports(&self) -> Vec<PathBuf> {
        system::system_reports(&system::executable_name(), self.header.start_unix)
    }

    /// A report and its incident with the lock held: the per-kind limit
    /// (unless `parts.forced`), the file, the journal line and the place
    /// in the run's list.
    fn report_locked(
        &self,
        inner: &mut Inner,
        kind: IncidentKind,
        summary: &str,
        parts: ReportParts,
        system_reports: &[PathBuf],
    ) -> Option<PathBuf> {
        let held_back = !parts.forced
            && inner
                .last_report
                .iter()
                .any(|(k, at)| *k == kind && at.elapsed() < REPORT_EVERY);
        let mut incident = Incident {
            kind,
            at_unix: unix_now(),
            uptime: self.uptime(),
            summary: summary.to_string(),
            healed: parts.healed,
            report: None,
        };
        if !held_back && let Some(dir) = &self.dir {
            let path = free_name(dir, &report_file_name(kind, incident.at_unix));
            let text = compose_locked(inner, &incident, &parts, system_reports);
            if std::fs::write(&path, text).is_ok() {
                incident.report = Some(path);
                inner.last_report.retain(|(k, _)| *k != kind);
                inner.last_report.push((kind, Instant::now()));
            }
        }
        let lines = inner
            .journal
            .record(self.uptime(), "incident", &incident_text(&incident));
        Self::put(inner, lines);
        let saved = incident.report.clone();
        inner.incidents.push(incident);
        saved
    }

    /// The text a report of `kind` would have now, with no file written,
    /// no incident recorded and no limit applied.
    pub(crate) fn compose(&self, kind: IncidentKind, summary: &str, parts: &ReportParts) -> String {
        let incident = Incident {
            kind,
            at_unix: unix_now(),
            uptime: self.uptime(),
            summary: summary.to_string(),
            healed: parts.healed,
            report: None,
        };
        let system_reports = self.system_reports();
        let inner = self.lock();
        compose_locked(&inner, &incident, parts, &system_reports)
    }

    /// Remove the runs and reports beyond what is kept. Nothing when
    /// there is no directory.
    pub(crate) fn prune(&self) {
        if let Some(dir) = &self.dir {
            let _ = retention::prune(dir);
        }
    }

    /// Keeps `snapshot` as the last one, and copies it into the run log
    /// when a copy is due (the first, then one a minute while it changes).
    pub(crate) fn publish(&self, snapshot: Snapshot) {
        busy(|| {
            let mut inner = self.lock();
            let still = steady(&snapshot);
            let now = self.uptime();
            let copy_due = match &inner.last_copy {
                None => true,
                Some((at, last)) => now.saturating_sub(*at) >= COPY_EVERY && *last != still,
            };
            if copy_due {
                if let Some(log) = inner.log.as_mut() {
                    log.line(&format!("# snapshot {:07}", now.as_millis()));
                    for line in render_snapshot(&snapshot).lines() {
                        log.line(&format!("#   {line}"));
                    }
                }
                inner.last_copy = Some((now, still));
            }
            inner.snapshot = Some(snapshot);
        });
    }

    /// The last snapshot published, or `None` before the first.
    pub(crate) fn last_snapshot(&self) -> Option<Snapshot> {
        self.lock().snapshot.clone()
    }

    /// The incidents of this run, in the order they happened.
    pub(crate) fn incidents(&self) -> Vec<Incident> {
        self.lock().incidents.clone()
    }

    /// The journal's last `JOURNAL_TAIL` lines and the log's last `LOG_TAIL`.
    /// Only the tests read them: no report is composed from this method.
    #[cfg(test)]
    pub(crate) fn tails(&self) -> (Vec<JournalLine>, Vec<JournalLine>) {
        let inner = self.lock();
        (
            inner.journal.tail(JOURNAL_TAIL),
            inner.log_lines.tail(LOG_TAIL),
        )
    }

    /// The run has ended on purpose: the end mark, once.
    pub(crate) fn end(&self) {
        if self.ended.swap(true, Ordering::Relaxed) {
            return;
        }
        let mut inner = self.lock();
        let lines = inner.journal.flush();
        Self::put(&mut inner, lines);
        if let Some(log) = inner.log.as_mut() {
            log.line(run_log::END_MARK);
        }
    }
}

fn unix_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// An incident as its journal line says it, which the post-mortem reads
/// back: "<slug> <summary>", then " (healed)" and " -> <file name>" when
/// they apply.
pub(crate) fn incident_text(incident: &Incident) -> String {
    let mut text = format!("{} {}", incident.kind.slug(), incident.summary);
    if incident.healed {
        text.push_str(" (healed)");
    }
    if let Some(name) = incident.report.as_ref().and_then(|p| p.file_name()) {
        text.push_str(&format!(" -> {}", name.to_string_lossy()));
    }
    text
}

/// The text of a report on `incident`, from what the recorder holds.
fn compose_locked(
    inner: &Inner,
    incident: &Incident,
    parts: &ReportParts,
    system_reports: &[PathBuf],
) -> String {
    let (journal, log) = (
        inner.journal.tail(JOURNAL_TAIL),
        inner.log_lines.tail(LOG_TAIL),
    );
    render(&Report {
        incident,
        detail: &parts.detail,
        earlier: &inner.incidents,
        snapshot: parts.snapshot.as_ref().or(inner.snapshot.as_ref()),
        pointer_test: parts.pointer_test.as_ref(),
        journal: &journal,
        log: &log,
        stacks: &parts.stacks,
        system_reports,
    })
}

/// `name` in `dir`, or `name` with "-2" … "-9" before its extension when
/// a report of the same kind was already written in the same second.
fn free_name(dir: &Path, name: &str) -> PathBuf {
    let path = dir.join(name);
    if !path.exists() {
        return path;
    }
    let stem = name.trim_end_matches(".md");
    (2..=9)
        .map(|n| dir.join(format!("{stem}-{n}.md")))
        .find(|p| !p.exists())
        .unwrap_or(path)
}

/// `snapshot` with its clocks stilled, so that two snapshots of a
/// browser nobody touched compare equal: the uptime, a capture's age and
/// the time since the last event are what always moves.
fn steady(snapshot: &Snapshot) -> Snapshot {
    let mut still = snapshot.clone();
    still.uptime = Duration::ZERO;
    for profile in &mut still.profiles {
        for window in &mut profile.windows {
            window.input.pointer_events.since_last = None;
            window.input.key_events.since_last = None;
            if let Some(capture) = &mut window.input.capture {
                capture.held_for = Duration::ZERO;
            }
        }
    }
    still
}

/// Run `f` unless this thread is already recording; `BUSY` is put back
/// even if `f` panics.
fn busy<R>(f: impl FnOnce() -> R) -> Option<R> {
    struct Reset;
    impl Drop for Reset {
        fn drop(&mut self) {
            let _ = BUSY.try_with(|b| b.set(false));
        }
    }
    if BUSY.try_with(|b| b.replace(true)).unwrap_or(true) {
        return None;
    }
    let _reset = Reset;
    Some(f())
}

/// Sets this thread's `BUSY` until dropped, and puts back what it was (so
/// a nested mark leaves the outer one's setting in place).
pub(super) struct Mark(bool);

impl Mark {
    /// Sets `BUSY` now; the returned mark puts back what it was when dropped.
    pub(super) fn set() -> Mark {
        Mark(BUSY.try_with(|b| b.replace(true)).unwrap_or(true))
    }
}

impl Drop for Mark {
    fn drop(&mut self) {
        let was = self.0;
        let _ = BUSY.try_with(|b| b.set(was));
    }
}

/// The first line of `text`, as a summary and a log line show it.
fn first_line(text: &str) -> &str {
    text.lines().next().unwrap_or("")
}

static RECORDER: OnceLock<Arc<Recorder>> = OnceLock::new();

/// The process's recorder, or `None` before `start`.
pub(crate) fn recorder() -> Option<&'static Arc<Recorder>> {
    RECORDER.get()
}

/// Start recording this run under `dir`. Called once, by `run`, when
/// this process is the browser. A directory that cannot be used costs
/// one warning; the browser runs as before. Removes nothing: `prune`
/// does, on the line after this call in `run`.
pub(crate) fn start(dir: PathBuf, header: RunHeader) {
    let (recorder, problem) = Recorder::open(&dir, header, run_log::PART_CAP);
    // Before the recorder is set: this line is not for the run log.
    if let Some(problem) = problem {
        log::warn!(
            "diagnostics: nothing will be written under {}: {problem}",
            dir.display()
        );
    }
    let _ = RECORDER.set(Arc::new(recorder));
}

/// Records a journal line from `source`; does nothing before `start`.
pub(crate) fn journal(source: &str, text: impl AsRef<str>) {
    if let Some(r) = recorder() {
        r.journal(source, text.as_ref());
    }
}

/// Records a counted event (see `Recorder::count`); does nothing before `start`.
pub(crate) fn count(source: &str, what: &str, last: impl AsRef<str>) {
    if let Some(r) = recorder() {
        r.count(source, what, last.as_ref());
    }
}

/// Records a line of the browser's log; does nothing before `start`.
pub(crate) fn log_line(text: &str) {
    if let Some(r) = recorder() {
        r.log_line(text);
    }
}

/// An incident with no report: a journal line and a place in the run's
/// list. Without a recorder, the incident is built here at uptime zero.
pub(crate) fn incident(kind: IncidentKind, summary: &str, healed: bool) -> Incident {
    match recorder() {
        Some(r) => r.incident(kind, summary, healed),
        None => Incident {
            kind,
            at_unix: unix_now(),
            uptime: Duration::ZERO,
            summary: summary.to_string(),
            healed,
            report: None,
        },
    }
}

/// An incident with a report, unless the per-kind limit holds it back
/// (then an incident only). `Some(path)` when a file was written.
pub(crate) fn report(kind: IncidentKind, summary: &str, parts: ReportParts) -> Option<PathBuf> {
    recorder().and_then(|r| r.report(kind, summary, parts))
}

/// The text a report would have now, with no file written. `None` only
/// when no recorder was started.
pub(crate) fn compose(kind: IncidentKind, summary: &str, parts: &ReportParts) -> Option<String> {
    recorder().map(|r| r.compose(kind, summary, parts))
}

/// Keep the newest five runs and fifty reports and remove the rest.
/// Called by `run` on the line after `start`.
pub(crate) fn prune() {
    if let Some(r) = recorder() {
        r.prune();
    }
}

/// Publishes the browser's snapshot; does nothing before `start`.
pub(crate) fn publish(snapshot: Snapshot) {
    if let Some(r) = recorder() {
        r.publish(snapshot);
    }
}

/// The last snapshot published; `None` before `start` and before the first.
pub(crate) fn last_snapshot() -> Option<Snapshot> {
    recorder().and_then(|r| r.last_snapshot())
}

/// The incidents of this run; empty without a recorder.
pub(crate) fn incidents() -> Vec<Incident> {
    recorder().map(|r| r.incidents()).unwrap_or_default()
}

/// The run log's first part's path; `None` before `start` and without a
/// run log.
pub(crate) fn run_log_path() -> Option<PathBuf> {
    recorder().and_then(|r| r.run_log_path())
}

/// Where reports are saved; `None` when they cannot be.
pub(crate) fn dir() -> Option<PathBuf> {
    recorder().and_then(|r| r.dir().map(Path::to_path_buf))
}

/// The run's uptime; zero without a recorder.
pub(crate) fn uptime() -> Duration {
    recorder().map_or(Duration::ZERO, |r| r.uptime())
}

/// The run has ended on purpose: the end mark, once.
pub(crate) fn clean_exit() {
    if let Some(r) = recorder() {
        r.end();
    }
}

/// The system this run is on, for the header: the family, on macOS its
/// version (`sw_vers -productVersion`, asked once), and the architecture.
pub(crate) fn system_name() -> String {
    let version = if cfg!(target_os = "macos") {
        std::process::Command::new("/usr/bin/sw_vers")
            .arg("-productVersion")
            .output()
            .ok()
            .filter(|out| out.status.success())
            .map(|out| String::from_utf8_lossy(&out.stdout).trim().to_string())
    } else {
        None
    };
    match version {
        Some(version) => format!(
            "{} {version} {}",
            std::env::consts::OS,
            std::env::consts::ARCH
        ),
        None => format!("{} {}", std::env::consts::OS, std::env::consts::ARCH),
    }
}

/// Writes the end mark when `run` returns, on whatever path. A `run`
/// left by a panic is not a clean exit.
pub(crate) struct EndMark;

impl Drop for EndMark {
    fn drop(&mut self) {
        if !std::thread::panicking() {
            clean_exit();
        }
    }
}

/// What the main thread is doing. Written by the main thread alone.
static PHASE: RwLock<&'static str> = RwLock::new("idle");

/// What a turn has booked so far, for the main thread.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Accounts {
    /// The time the phases that ended inside the open phase took.
    inside: Duration,
    /// The phase of the turn with the most time of its own, and that time.
    longest: (Duration, &'static str),
}

thread_local! {
    static ACCOUNTS: Cell<Accounts> = const {
        Cell::new(Accounts { inside: Duration::ZERO, longest: (Duration::ZERO, "idle") })
    };
}

/// The accounts once `phase` has closed, having taken `took`, entered when
/// the time inside the enclosing phase was `inside_before`. Also returns
/// the phase's own time: what was not inside a phase entered within it.
/// Takes durations, not clocks, so that it is tested with given ones.
fn closed(
    accounts: Accounts,
    phase: &'static str,
    took: Duration,
    inside_before: Duration,
) -> (Accounts, Duration) {
    let own = took.saturating_sub(accounts.inside);
    let longest = if own > accounts.longest.0 {
        (own, phase)
    } else {
        accounts.longest
    };
    let accounts = Accounts {
        inside: inside_before + took,
        longest,
    };
    (accounts, own)
}

/// A turn longer than this is journaled.
pub(crate) const SLOW_TURN: Duration = Duration::from_millis(250);

/// The phase the main thread is in, as a panic's report names it; "unknown"
/// when the phase cannot be read at that moment.
pub(crate) fn phase() -> &'static str {
    match PHASE.try_read() {
        Ok(phase) => *phase,
        Err(TryLockError::Poisoned(phase)) => **phase.get_ref(),
        Err(TryLockError::WouldBlock) => "unknown",
    }
}

fn set_phase(phase: &'static str) -> &'static str {
    std::mem::replace(
        &mut *PHASE.write().unwrap_or_else(PoisonError::into_inner),
        phase,
    )
}

/// Puts the previous phase back when dropped.
pub(crate) struct PhaseGuard {
    phase: &'static str,
    previous: &'static str,
    entered: Instant,
    /// The time inside the enclosing phase when this one was entered.
    inside_before: Duration,
    /// The modal mark before this guard set it, for a modal phase only.
    modal_before: Option<bool>,
}

/// Whether the main thread is in a phase it is blocked in on purpose (a
/// native menu, a system dialog, a system window drag), which the
/// watchdog does not judge.
static MODAL: AtomicBool = AtomicBool::new(false);

/// Whether the main thread is in a modal phase now (see `enter_modal`).
pub(crate) fn is_modal() -> bool {
    MODAL.load(Ordering::Relaxed)
}

/// The main thread is doing `phase` until the guard is dropped.
pub(crate) fn enter(phase: &'static str) -> PhaseGuard {
    let mut accounts = ACCOUNTS.get();
    let inside_before = std::mem::replace(&mut accounts.inside, Duration::ZERO);
    ACCOUNTS.set(accounts);
    PhaseGuard {
        phase,
        previous: set_phase(phase),
        entered: Instant::now(),
        inside_before,
        modal_before: None,
    }
}

/// As `enter`, for a phase the main thread is blocked in on purpose: the
/// watchdog does not judge the main thread while the guard is held.
pub(crate) fn enter_modal(phase: &'static str) -> PhaseGuard {
    let mut guard = enter(phase);
    guard.modal_before = Some(MODAL.swap(true, Ordering::Relaxed));
    guard
}

impl PhaseGuard {
    /// Books the phase as having taken `took`, and returns its own time.
    /// Leaves the accounts as the enclosing phase needs them.
    fn book(&self, took: Duration) -> Duration {
        let (accounts, own) = closed(ACCOUNTS.get(), self.phase, took, self.inside_before);
        ACCOUNTS.set(accounts);
        own
    }
}

impl Drop for PhaseGuard {
    fn drop(&mut self) {
        self.book(self.entered.elapsed());
        set_phase(self.previous);
        if let Some(before) = self.modal_before {
            MODAL.store(before, Ordering::Relaxed);
        }
    }
}

/// One call of the event loop into the shell. Dropped at its end: a
/// turn that took longer than `SLOW_TURN` is journaled with the phase
/// it spent the most time in.
pub(crate) struct TurnGuard(Option<PhaseGuard>);

/// Opens a turn of the event loop in `phase`, and the phase with it.
pub(crate) fn turn(phase: &'static str) -> TurnGuard {
    let mut accounts = ACCOUNTS.get();
    accounts.longest = (Duration::ZERO, phase);
    ACCOUNTS.set(accounts);
    TurnGuard(Some(enter(phase)))
}

/// The journal's line for a turn that took `took`, or `None` for a quick one.
pub(crate) fn slow_turn_text(took: Duration, longest: (Duration, &'static str)) -> Option<String> {
    (took > SLOW_TURN).then(|| {
        format!(
            "slow turn {} ms, {} ms of it in {}",
            took.as_millis(),
            longest.0.as_millis(),
            longest.1
        )
    })
}

impl Drop for TurnGuard {
    fn drop(&mut self) {
        let Some(guard) = self.0.take() else { return };
        let took = guard.entered.elapsed();
        guard.book(took);
        set_phase("idle");
        std::mem::forget(guard);
        if let Some(text) = slow_turn_text(took, ACCOUNTS.get().longest) {
            journal("shell", text);
        }
    }
}

/// The run header the tests use: pid 4242, one fixed start.
#[cfg(test)]
pub(super) fn header() -> RunHeader {
    RunHeader {
        brand: "Test".into(),
        build: "local".into(),
        engine: "Engine 1".into(),
        system: "test".into(),
        pid: 4242,
        start_unix: 1_796_225_487,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use osmena_core::diagnostics::{
        CaptureFacts, EventCount, InputFacts, PointerSide, ProfileFacts, Snapshot, TabFacts,
        WindowFacts,
    };
    use osmena_core::model::{TabId, WindowId};
    use std::path::{Path, PathBuf};

    /// Taken by every test that touches the process-wide phase or the modal
    /// mark, so that two of them never run at once.
    static PHASE_TESTS: std::sync::Mutex<()> = std::sync::Mutex::new(());
    use std::time::Duration;

    fn recorder(dir: &Path) -> Recorder {
        let (recorder, problem) = Recorder::open(dir, header(), run_log::PART_CAP);
        assert_eq!(problem, None);
        recorder
    }

    fn run_log_text(r: &Recorder) -> String {
        std::fs::read_to_string(r.run_log_path().unwrap()).unwrap()
    }

    /// The reports in `dir`: the names ending in ".md" other than README.md.
    fn reports(dir: &Path) -> Vec<String> {
        let mut out: Vec<String> = std::fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .filter(|n| n.ends_with(".md") && n != "README.md")
            .collect();
        out.sort();
        out
    }

    fn snapshot() -> Snapshot {
        Snapshot {
            uptime: Duration::from_secs(5),
            profiles: vec![ProfileFacts {
                name: "default".into(),
                engine: vec![],
                windows: vec![WindowFacts {
                    id: WindowId(1),
                    focused: true,
                    fullscreen: false,
                    active: TabId(7),
                    input: InputFacts {
                        cursor: None,
                        side: PointerSide::Page,
                        capture: None,
                        holds: vec![],
                        system_buttons: None,
                        pointer_events: EventCount::default(),
                        key_events: EventCount::default(),
                        chrome_draws_page: false,
                        keyboard_view: Some(TabId(7)),
                        chrome: vec![],
                    },
                    tabs: vec![TabFacts {
                        id: TabId(7),
                        title: "Example".into(),
                        address: "https://example.com/".into(),
                        state: vec![],
                    }],
                    views: vec![],
                }],
            }],
            ..Default::default()
        }
    }

    fn parts_with(snapshot: Option<Snapshot>) -> ReportParts {
        ReportParts {
            snapshot,
            ..Default::default()
        }
    }

    #[test]
    fn a_journal_line_is_in_the_run_log_when_the_call_returns() {
        let dir = tempfile::tempdir().unwrap();
        let r = recorder(dir.path());
        r.journal("window:1", "press Left (412, 388) -> page tab 7");
        let text = run_log_text(&r);
        let line = text.lines().last().unwrap();
        assert!(line.ends_with("window:1  press Left (412, 388) -> page tab 7"));
        assert!(line.split(' ').next().unwrap().len() >= 7);
    }

    #[test]
    fn counted_things_are_one_line_when_something_else_follows() {
        let dir = tempfile::tempdir().unwrap();
        let r = recorder(dir.path());
        for _ in 0..3 {
            r.count("window:1", "moves", "last (1, 2) -> chrome");
        }
        assert!(!run_log_text(&r).contains("moves"));
        r.journal("window:1", "press Left");
        let text = run_log_text(&r);
        let lines: Vec<&str> = text.lines().collect();
        let counted: Vec<usize> = lines
            .iter()
            .enumerate()
            .filter(|(_, l)| l.contains("moves x3"))
            .map(|(i, _)| i)
            .collect();
        let press = lines.iter().position(|l| l.contains("press Left")).unwrap();
        assert_eq!(counted.len(), 1);
        assert!(counted[0] < press);
    }

    #[test]
    fn the_log_and_the_journal_keep_apart() {
        let dir = tempfile::tempdir().unwrap();
        let r = recorder(dir.path());
        r.log_line("DEBUG osmena_shell::app hello");
        let text = run_log_text(&r);
        assert!(
            text.lines()
                .any(|l| l.contains(" log") && l.ends_with("DEBUG osmena_shell::app hello"))
        );
        let (journal, log) = r.tails();
        assert!(!journal.iter().any(|l| l.text.contains("hello")));
        assert!(
            log.iter()
                .any(|l| l.text == "DEBUG osmena_shell::app hello")
        );
    }

    #[test]
    fn an_incident_without_a_report_is_a_line_and_a_place_in_the_list() {
        let dir = tempfile::tempdir().unwrap();
        let r = recorder(dir.path());
        r.incident(IncidentKind::Stall, "2.4 s in pump/engine.spin", false);
        assert!(run_log_text(&r).contains("incident  stall 2.4 s in pump/engine.spin"));
        assert_eq!(r.incidents().len(), 1);
        assert!(reports(dir.path()).is_empty());
    }

    #[test]
    fn a_report_is_a_file_named_for_its_kind_and_listed_with_the_incident() {
        let dir = tempfile::tempdir().unwrap();
        let r = recorder(dir.path());
        let path = r
            .report(
                IncidentKind::TabCrashed,
                "tab 7 crashed",
                parts_with(Some(snapshot())),
            )
            .unwrap();
        assert!(path.exists());
        assert!(path.to_string_lossy().ends_with("-tab-crashed.md"));
        assert!(
            std::fs::read_to_string(&path)
                .unwrap()
                .contains("tab 7 crashed")
        );
        let incidents = r.incidents();
        assert_eq!(incidents[0].report, Some(path.clone()));
        let file = path.file_name().unwrap().to_string_lossy().to_string();
        assert!(
            run_log_text(&r)
                .lines()
                .last()
                .unwrap()
                .ends_with(&format!(" -> {file}"))
        );
    }

    #[test]
    fn a_second_report_of_a_kind_within_the_minute_is_an_incident_only() {
        let dir = tempfile::tempdir().unwrap();
        let r = recorder(dir.path());
        assert!(
            r.report(
                IncidentKind::TabCrashed,
                "tab 7 crashed",
                parts_with(Some(snapshot()))
            )
            .is_some()
        );
        assert!(
            r.report(
                IncidentKind::TabCrashed,
                "tab 8 crashed",
                parts_with(Some(snapshot()))
            )
            .is_none()
        );
        assert_eq!(reports(dir.path()).len(), 1);
        assert_eq!(r.incidents().len(), 2);
        assert!(
            r.report(
                IncidentKind::EngineError,
                "engine said no",
                parts_with(None)
            )
            .is_some()
        );
    }

    #[test]
    fn a_forced_report_is_written_inside_the_minute() {
        let dir = tempfile::tempdir().unwrap();
        let r = recorder(dir.path());
        assert!(
            r.report(IncidentKind::Requested, "asked", parts_with(None))
                .is_some()
        );
        let forced = ReportParts {
            forced: true,
            ..Default::default()
        };
        assert!(
            r.report(IncidentKind::Requested, "asked again", forced)
                .is_some()
        );
        assert_eq!(reports(dir.path()).len(), 2);
    }

    #[test]
    fn a_report_with_no_snapshot_uses_the_last_one_published() {
        let dir = tempfile::tempdir().unwrap();
        let r = recorder(dir.path());
        r.publish(snapshot());
        let path = r
            .report(IncidentKind::Requested, "asked", parts_with(None))
            .unwrap();
        assert!(std::fs::read_to_string(&path).unwrap().contains("default"));

        let other = tempfile::tempdir().unwrap();
        let r = recorder(other.path());
        r.journal("shell", "before the hang");
        let path = r
            .report(IncidentKind::Hang, "stopped", parts_with(None))
            .unwrap();
        assert!(
            std::fs::read_to_string(&path)
                .unwrap()
                .contains("before the hang")
        );
    }

    #[test]
    fn the_first_snapshot_is_copied_into_the_run_log_and_an_unchanged_one_is_not() {
        let dir = tempfile::tempdir().unwrap();
        let r = recorder(dir.path());
        r.publish(snapshot());
        let text = run_log_text(&r);
        assert_eq!(
            text.lines()
                .filter(|l| l.starts_with("# snapshot "))
                .count(),
            1
        );
        assert!(text.lines().any(|l| l.starts_with("#   ")));

        let mut later = snapshot();
        later.uptime = Duration::from_secs(9);
        r.publish(later.clone());
        let text = run_log_text(&r);
        assert_eq!(
            text.lines()
                .filter(|l| l.starts_with("# snapshot "))
                .count(),
            1
        );
        assert_eq!(r.last_snapshot(), Some(later));
    }

    #[test]
    fn steady_stills_the_clocks_and_nothing_else() {
        let mut a = snapshot();
        a.profiles[0].windows[0].input.capture = Some(CaptureFacts {
            side: PointerSide::Page,
            view: Some(TabId(7)),
            buttons: vec!["left".into()],
            held_for: Duration::from_secs(1),
        });
        a.profiles[0].windows[0].input.pointer_events.since_last = Some(Duration::from_secs(2));
        let mut b = a.clone();
        b.uptime = Duration::from_secs(60);
        b.profiles[0].windows[0]
            .input
            .capture
            .as_mut()
            .unwrap()
            .held_for = Duration::from_secs(9);
        b.profiles[0].windows[0].input.pointer_events.since_last = Some(Duration::from_secs(4));
        assert_eq!(steady(&a), steady(&b));

        let mut c = a.clone();
        c.profiles[0].windows[0].tabs[0].title = "Other".into();
        assert_ne!(steady(&a), steady(&c));
    }

    #[test]
    fn a_directory_that_cannot_be_made_costs_a_reason_and_nothing_else() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::write(tmp.path().join("blocked"), "a file").unwrap();
        let (r, problem) = Recorder::open(
            &tmp.path().join("blocked").join("diagnostics"),
            header(),
            run_log::PART_CAP,
        );
        assert!(problem.is_some());
        assert_eq!(r.dir(), None);
        r.journal("shell", "kept in memory");
        assert!(
            r.report(IncidentKind::Requested, "asked", ReportParts::default())
                .is_none()
        );
        r.publish(snapshot());
        r.end();
        assert_eq!(r.incidents().len(), 1);
        assert!(r.tails().0.iter().any(|l| l.text == "kept in memory"));
    }

    #[test]
    fn the_end_mark_is_the_last_line_and_is_written_once() {
        let dir = tempfile::tempdir().unwrap();
        let r = recorder(dir.path());
        r.count("window:1", "moves", "last (1, 2) -> chrome");
        r.end();
        r.end();
        r.journal("shell", "late");
        let text = run_log_text(&r);
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.last(), Some(&"# clean exit"));
        assert_eq!(lines.iter().filter(|l| **l == "# clean exit").count(), 1);
        assert!(lines[..lines.len() - 1].iter().any(|l| l.contains("moves")));
        assert!(!text.contains("late"));
    }

    #[test]
    fn opening_a_recorder_removes_nothing_and_pruning_keeps_the_newest_five_runs() {
        let dir = tempfile::tempdir().unwrap();
        for day in 20..=25 {
            std::fs::write(
                dir.path().join(format!("run-202611{day:02}-120000-1.log")),
                "",
            )
            .unwrap();
        }
        let r = recorder(dir.path());
        let runs = || {
            let mut v: Vec<String> = std::fs::read_dir(dir.path())
                .unwrap()
                .map(|e| e.unwrap().file_name().into_string().unwrap())
                .filter(|n| n.starts_with("run-") && n.ends_with(".log"))
                .collect();
            v.sort();
            v
        };
        assert_eq!(runs().len(), 7);
        assert!(dir.path().join("README.md").exists());
        r.prune();
        let left = runs();
        assert_eq!(left.len(), 5);
        assert!(left.contains(&osmena_core::diagnostics::run_log_name(
            header().start_unix,
            4242
        )));
    }

    #[test]
    fn a_report_is_composed_without_a_file_an_incident_or_the_limit() {
        let dir = tempfile::tempdir().unwrap();
        let r = recorder(dir.path());
        r.journal("shell", "before");
        let first = r.compose(
            IncidentKind::Requested,
            "asked for",
            &parts_with(Some(snapshot())),
        );
        let second = r.compose(
            IncidentKind::Requested,
            "asked for",
            &parts_with(Some(snapshot())),
        );
        for text in [&first, &second] {
            assert!(text.contains("asked for"));
            assert!(text.contains("before"));
            assert!(text.contains("default"));
        }
        assert!(reports(dir.path()).is_empty());
        assert!(r.incidents().is_empty());
        assert!(
            r.report(IncidentKind::Requested, "asked", ReportParts::default())
                .is_some()
        );
    }

    #[test]
    fn a_recorder_that_can_save_nothing_still_composes() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::write(tmp.path().join("blocked"), "a file").unwrap();
        let (r, _) = Recorder::open(
            &tmp.path().join("blocked").join("diagnostics"),
            header(),
            run_log::PART_CAP,
        );
        r.journal("shell", "kept in memory");
        let text = r.compose(
            IncidentKind::Requested,
            "asked for",
            &ReportParts::default(),
        );
        assert!(text.contains("asked for"));
        assert!(text.contains("kept in memory"));
        r.prune();
    }

    #[test]
    fn an_incidents_line_says_healed_and_names_its_file() {
        let plain = Incident {
            kind: IncidentKind::Stall,
            at_unix: 0,
            uptime: Duration::ZERO,
            summary: "x".into(),
            healed: false,
            report: None,
        };
        assert_eq!(incident_text(&plain), "stall x");
        let healed = Incident {
            healed: true,
            ..plain.clone()
        };
        assert_eq!(incident_text(&healed), "stall x (healed)");
        let filed = Incident {
            report: Some(PathBuf::from("/a/b/x.md")),
            ..plain.clone()
        };
        assert_eq!(incident_text(&filed), "stall x -> x.md");
        let both = Incident {
            healed: true,
            report: Some(PathBuf::from("/a/b/x.md")),
            ..plain
        };
        assert_eq!(incident_text(&both), "stall x (healed) -> x.md");
    }

    #[test]
    fn a_turn_names_the_phase_with_the_most_time_of_its_own() {
        // Given durations, as the guards book them from the clock: a menu
        // of 80 ms entered in a frame, and the frame's 110 ms in all.
        let start = Accounts {
            inside: Duration::ZERO,
            longest: (Duration::ZERO, "window-event"),
        };
        let (after_menu, menu_own) = closed(start, "menu", ms(80), Duration::ZERO);
        assert_eq!(menu_own, ms(80));
        let (after_frame, frame_own) = closed(after_menu, "frame", ms(110), Duration::ZERO);
        assert_eq!(
            frame_own,
            ms(30),
            "the frame's own time is what the menu did not take"
        );
        assert_eq!(after_frame.longest, (ms(80), "menu"));
    }

    #[test]
    fn a_phase_keeps_the_time_it_took_inside_its_enclosing_phase() {
        let start = Accounts {
            inside: ms(5),
            longest: (Duration::ZERO, "window-event"),
        };
        // Entered when 5 ms were already inside the turn's phase; takes 50 ms.
        let (after, own) = closed(start, "pump", ms(50), ms(5));
        assert_eq!(own, ms(45));
        assert_eq!(after.inside, ms(55), "the enclosing phase sees all 50 ms");
        assert_eq!(after.longest, (ms(45), "pump"));
    }

    #[test]
    fn the_guards_put_the_phase_back_when_a_turn_ends() {
        let _alone = PHASE_TESTS
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let turn = turn("window-event");
        {
            let _f = enter("frame");
            assert_eq!(phase(), "frame");
            {
                let _m = enter("menu");
                assert_eq!(phase(), "menu");
            }
            assert_eq!(phase(), "frame");
        }
        drop(turn);
        assert_eq!(phase(), "idle");
    }

    #[test]
    fn the_guards_book_a_menu_inside_its_frame_and_it_is_the_longest_phase_at_once() {
        // A frame that does nothing of its own but hold a menu that sleeps.
        // No assertion here depends on scheduling. The menu's own time is at
        // least the sleep, and nothing else is booked before the check that
        // names the longest phase, so that check is made straight after the
        // menu's block, where the longest can only be the turn's zero entry
        // or the menu. The checks after it are lower bounds, which a longer
        // time elsewhere cannot break.
        let _alone = PHASE_TESTS
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let turn = turn("window-event");
        {
            let _frame = enter("frame");
            {
                let _menu = enter("menu");
                std::thread::sleep(ms(5));
            }
            // The menu's time was booked inside the frame: at least the sleep.
            assert!(ACCOUNTS.get().inside >= ms(5));
            assert_eq!(ACCOUNTS.get().longest.1, "menu");
            let pump = enter("pump");
            // Entering a phase zeroes the time inside the enclosing one.
            assert_eq!(ACCOUNTS.get().inside, Duration::ZERO);
            drop(pump);
            // The pump's booking keeps what was inside the frame before it.
            assert!(ACCOUNTS.get().inside >= ms(5));
        }
        // The longest phase keeps at least the menu's time.
        assert!(ACCOUNTS.get().longest.0 >= ms(5));
        drop(turn);
        assert_eq!(phase(), "idle");
    }

    /// `n` milliseconds.
    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    #[test]
    fn a_modal_phase_is_marked_until_its_guard_goes_and_an_inner_phase_keeps_the_mark() {
        let _alone = PHASE_TESTS
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        assert!(!is_modal());
        {
            let _menu = enter_modal("menu");
            assert!(is_modal());
            assert_eq!(phase(), "menu");
            {
                // A redraw the system asks for while the menu is up.
                let _frame = enter("frame");
                assert!(is_modal(), "still inside the menu");
            }
            assert!(is_modal());
        }
        assert!(!is_modal());
    }

    #[test]
    fn only_a_slow_turn_gets_a_line() {
        assert_eq!(
            slow_turn_text(Duration::from_millis(200), (Duration::ZERO, "idle")),
            None
        );
        assert_eq!(
            slow_turn_text(
                Duration::from_millis(412),
                (Duration::from_millis(380), "pump/engine.spin")
            ),
            Some("slow turn 412 ms, 380 ms of it in pump/engine.spin".to_string())
        );
    }

    /// A panic at `place` with `message`, as the hook would read it.
    fn panic_of(message: &str, place: &str) -> Panicked {
        Panicked {
            message: message.into(),
            place: place.into(),
            thread: "worker".into(),
            backtrace: "0: frame\n1: frame".into(),
            phase: "pump/apply",
        }
    }

    /// The path a note names, when it names one that was written.
    fn written(note: PanicNote) -> Option<PathBuf> {
        match note {
            PanicNote::Written(path) => Some(path),
            _ => None,
        }
    }

    #[test]
    fn a_panic_is_a_report_with_its_message_place_backtrace_and_phase() {
        let dir = tempfile::tempdir().unwrap();
        let r = recorder(dir.path());
        let path = written(r.panicked(&panic_of("index out of bounds", "src/a.rs:10:5"))).unwrap();
        assert!(path.to_string_lossy().ends_with("-panic.md"));
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("index out of bounds"));
        assert!(text.contains("src/a.rs:10:5"));
        assert!(text.contains("worker"));
        assert!(
            text.lines()
                .any(|l| l == "Phase of the main thread: pump/apply")
        );
        assert!(text.contains("0: frame"));
        let incidents = r.incidents();
        assert_eq!(incidents.len(), 1);
        assert!(matches!(incidents[0].kind, IncidentKind::Panic));
    }

    #[test]
    fn the_same_site_again_is_a_counted_line_and_no_report() {
        let dir = tempfile::tempdir().unwrap();
        let r = recorder(dir.path());
        assert!(written(r.panicked(&panic_of("boom", "src/a.rs:10:5"))).is_some());
        assert!(written(r.panicked(&panic_of("boom", "src/a.rs:10:5"))).is_none());
        assert!(written(r.panicked(&panic_of("boom", "src/a.rs:10:5"))).is_none());
        assert_eq!(reports(dir.path()).len(), 1);
        let text = run_log_text(&r);
        assert!(text.contains("panic again at src/a.rs:10:5 (x2)"));
        assert!(text.contains("panic again at src/a.rs:10:5 (x3)"));
        assert_eq!(r.incidents().len(), 1);
    }

    #[test]
    fn another_site_inside_the_minute_is_another_report() {
        let dir = tempfile::tempdir().unwrap();
        let r = recorder(dir.path());
        assert!(written(r.panicked(&panic_of("one", "src/a.rs:1:1"))).is_some());
        assert!(written(r.panicked(&panic_of("two", "src/b.rs:2:2"))).is_some());
        assert_eq!(reports(dir.path()).len(), 2);
    }

    #[test]
    fn a_site_seen_before_says_where_its_report_is_and_a_new_one_says_its_own() {
        let dir = tempfile::tempdir().unwrap();
        let r = recorder(dir.path());
        let first = written(r.panicked(&panic_of("one", "src/a.rs:1:1"))).unwrap();
        assert_eq!(
            r.panicked(&panic_of("one", "src/a.rs:1:1")),
            PanicNote::Earlier(first.clone())
        );
        let second = written(r.panicked(&panic_of("two", "src/b.rs:2:2"))).unwrap();
        assert_ne!(first, second);
        assert_eq!(
            r.panicked(&panic_of("two", "src/b.rs:2:2")),
            PanicNote::Earlier(second)
        );
    }

    #[test]
    fn a_panic_whose_report_cannot_be_written_says_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let blocked = dir.path().join("not-a-directory");
        std::fs::write(
            &blocked,
            "a file, where the diagnostics directory should be",
        )
        .unwrap();
        let (r, problem) = Recorder::open(&blocked, header(), 400);
        assert!(problem.is_some());
        assert_eq!(
            r.panicked(&panic_of("no directory", "src/h.rs:8:8")),
            PanicNote::Nothing
        );
    }

    #[test]
    fn the_panic_note_is_taken_once_and_then_nothing() {
        set_panic_note(PanicNote::Written(PathBuf::from("/d/x-panic.md")));
        assert_eq!(
            take_panic_note(),
            PanicNote::Written(PathBuf::from("/d/x-panic.md"))
        );
        assert_eq!(take_panic_note(), PanicNote::Nothing);
    }

    #[test]
    fn a_panic_while_the_lock_is_held_writes_a_bare_report_and_does_not_wait() {
        let dir = tempfile::tempdir().unwrap();
        let r = recorder(dir.path());
        let guard = r.inner.lock().unwrap();
        let started = Instant::now();
        let path = written(r.panicked(&panic_of("held", "src/c.rs:3:3"))).unwrap();
        assert!(started.elapsed() < Duration::from_secs(2));
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("held"));
        assert!(text.contains("The recorder was busy"));
        assert!(text.contains("Phase of the main thread: pump/apply"));
        drop(guard);
        assert!(run_log_text(&r).contains("bare report"));
    }

    #[test]
    fn a_poisoned_lock_still_takes_a_panics_report() {
        let dir = tempfile::tempdir().unwrap();
        let r = Arc::new(recorder(dir.path()));
        let r2 = r.clone();
        let _ = std::thread::spawn(move || {
            let _g = r2.inner.lock().unwrap();
            panic!("poison");
        })
        .join();
        let path = written(r.panicked(&panic_of("after poison", "src/d.rs:4:4"))).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("after poison"));
        assert!(!text.contains("The recorder was busy"));
        r.journal("shell", "a journal line after the poison");
        assert!(run_log_text(&r).contains("a journal line after the poison"));
    }

    /// Runs `body` on a thread of its own and waits five seconds for it. A
    /// body that waits for a lock its own thread holds never returns, so
    /// the test fails here instead of hanging the binary; the blocked
    /// thread is left behind and ends with the process.
    fn finishes_within_five_seconds(body: impl FnOnce() + Send + 'static) {
        let (done, finished) = std::sync::mpsc::channel();
        std::thread::Builder::new()
            .name("lock-test".into())
            .spawn(move || {
                body();
                let _ = done.send(());
            })
            .unwrap();
        finished
            .recv_timeout(Duration::from_secs(5))
            .expect("the call waited for a lock its own thread holds");
    }

    #[test]
    fn a_log_record_on_the_thread_that_holds_the_lock_returns_and_is_not_recorded() {
        let dir = tempfile::tempdir().unwrap();
        let r = Arc::new(recorder(dir.path()));
        let shared = r.clone();
        finishes_within_five_seconds(move || {
            let held = shared.lock();
            shared.log_line("DEBUG osmena_shell written-while-the-lock-is-held");
            drop(held);
        });
        assert!(!run_log_text(&r).contains("written-while-the-lock-is-held"));
    }

    #[test]
    fn a_bare_report_after_the_roll_over_writes_its_line_into_the_second_part() {
        let dir = tempfile::tempdir().unwrap();
        let (r, problem) = Recorder::open(dir.path(), header(), 400);
        assert_eq!(problem, None);
        for n in 0..12 {
            r.journal("shell", &format!("filler line {n}"));
        }
        let first = r.run_log_path().unwrap();
        let second = dir.path().join(format!("run-{}-2.log", header().run()));
        assert!(second.exists(), "the log should have rolled over");
        let guard = r.lock();
        let path =
            written(r.panicked(&panic_of("bare after the roll over", "src/e.rs:5:5"))).unwrap();
        drop(guard);
        assert!(path.exists());
        let second_text = std::fs::read_to_string(&second).unwrap();
        assert!(second_text.contains("bare after the roll over"));
        let first_text = std::fs::read_to_string(&first).unwrap();
        assert!(!first_text.contains("bare after the roll over"));
    }

    #[test]
    fn a_bare_report_with_an_empty_spare_writes_its_file_and_no_run_log_line() {
        let dir = tempfile::tempdir().unwrap();
        let r = recorder(dir.path());
        *r.spare.as_ref().unwrap().lock().unwrap() = None;
        let guard = r.inner.lock().unwrap();
        let path = written(r.panicked(&panic_of("no spare", "src/g.rs:7:7"))).unwrap();
        drop(guard);
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("no spare"));
        assert!(text.contains("The recorder was busy"));
        assert!(!run_log_text(&r).contains("no spare"));
    }
}
