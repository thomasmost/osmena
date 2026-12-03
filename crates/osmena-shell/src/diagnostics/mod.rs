//! What a browser was doing when it froze, crashed or stopped answering
//! the pointer: one recorder per process, a run log on disk, and a
//! report per incident, all under `<data dir>/diagnostics/`. The types,
//! the findings and the report's text are `osmena_core::diagnostics`;
//! this module owns the files and the process-wide state.

use std::cell::Cell;
use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError, RwLock, TryLockError};
use std::time::{Duration, Instant};

use osmena_core::diagnostics::{
    Incident, IncidentKind, JOURNAL_CAPACITY, JOURNAL_TAIL, Journal, JournalLine, LOG_CAPACITY,
    LOG_TAIL, PointerTest, Report, Snapshot, Stack, render, render_snapshot, report_file_name,
    run_log_name,
};

pub(crate) mod lines;
mod logger;
mod retention;
mod run_log;

pub use logger::install_logger;

mod panic;

pub(crate) use logger::{crate_of, record_targets, scrub};
pub(crate) use panic::install_panic_hook;

/// What a run log's first two lines say.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct RunHeader {
    pub brand: String,
    /// The CI build number, or "local".
    pub build: String,
    /// The engine's name and version, "<name> <version>".
    pub engine: String,
    pub system: String,
    pub pid: u32,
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
    pub pointer_test: Option<PointerTest>,
    pub stacks: Vec<Stack>,
    /// The browser put it right itself.
    pub healed: bool,
    /// Outside the one-a-minute limit.
    pub forced: bool,
}

/// What the hook read off a panic.
pub(crate) struct Panicked {
    pub message: String,
    /// "file:line:column", the site.
    pub place: String,
    pub thread: String,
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
    /// The panic sites seen in this run, with how often.
    panic_sites: Vec<(String, u32)>,
}

pub(crate) struct Recorder {
    /// Where reports go; `None` when the directory could not be made or
    /// written, and then nothing is written at all.
    dir: Option<PathBuf>,
    header: RunHeader,
    started: Instant,
    inner: Mutex<Inner>,
    /// A second handle on the run log, for the panic hook without the lock.
    spare: Option<Mutex<File>>,
    ended: AtomicBool,
}

thread_local! {
    /// This thread is inside a recording call: a log record that arrives
    /// now (from a `Debug` impl, from the logger beneath) is not recorded.
    static BUSY: Cell<bool> = const { Cell::new(false) };
}

// `run_log_path` (Phase 3's exit watcher reads it through the free function
// of the same name) and `tails` (only the tests call it: no later phase does).
#[allow(dead_code)]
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
                let spare = log.second_handle().map(Mutex::new);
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
    /// waits for the lock longer than `PANIC_PATIENCE`.
    pub(crate) fn panicked(&self, panic: &Panicked) -> Option<PathBuf> {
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
            Some(mut inner) => self.panicked_locked(&mut inner, panic),
            None => self.bare_report(panic),
        }
    }

    fn panicked_locked(&self, inner: &mut Inner, panic: &Panicked) -> Option<PathBuf> {
        if let Some((_, count)) = inner
            .panic_sites
            .iter_mut()
            .find(|(site, _)| *site == panic.place)
        {
            *count += 1;
            let text = format!("panic again at {} (x{count})", panic.place);
            let lines = inner.journal.record(self.uptime(), "incident", &text);
            Self::put(inner, lines);
            return None;
        }
        inner.panic_sites.push((panic.place.clone(), 1));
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
        self.report_locked(inner, IncidentKind::Panic, &summary, parts)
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
        if let Some(spare) = &self.spare
            && let Ok(mut file) = spare.try_lock()
        {
            let _ = file.write_all(line.as_bytes());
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

    pub(crate) fn uptime(&self) -> Duration {
        self.started.elapsed()
    }

    pub(crate) fn dir(&self) -> Option<&Path> {
        self.dir.as_deref()
    }

    /// The run log's first part, for the exit watcher (Phase 3).
    pub(crate) fn run_log_path(&self) -> Option<PathBuf> {
        self.lock().log.as_ref().map(run_log::RunLog::path)
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The only place a journal line reaches the file.
    fn put(inner: &mut Inner, lines: Vec<JournalLine>) {
        if let Some(log) = inner.log.as_mut() {
            for line in lines {
                log.line(&line.to_log_line());
            }
        }
    }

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

    pub(crate) fn report(
        &self,
        kind: IncidentKind,
        summary: &str,
        parts: ReportParts,
    ) -> Option<PathBuf> {
        busy(|| {
            let mut inner = self.lock();
            self.report_locked(&mut inner, kind, summary, parts)
        })
        .flatten()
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
            let text = compose_locked(inner, &incident, &parts);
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
        let inner = self.lock();
        compose_locked(&inner, &incident, parts)
    }

    /// Remove the runs and reports beyond what is kept. Nothing when
    /// there is no directory.
    pub(crate) fn prune(&self) {
        if let Some(dir) = &self.dir {
            let _ = retention::prune(dir);
        }
    }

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

    pub(crate) fn last_snapshot(&self) -> Option<Snapshot> {
        self.lock().snapshot.clone()
    }

    pub(crate) fn incidents(&self) -> Vec<Incident> {
        self.lock().incidents.clone()
    }

    /// The journal's last `JOURNAL_TAIL` lines and the log's last `LOG_TAIL`.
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
fn compose_locked(inner: &Inner, incident: &Incident, parts: &ReportParts) -> String {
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
        system_reports: &[],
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

/// Sets this thread's `BUSY` until dropped, and puts back what it was.
struct Mark(bool);

impl Mark {
    fn set() -> Mark {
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

pub(crate) fn journal(source: &str, text: impl AsRef<str>) {
    if let Some(r) = recorder() {
        r.journal(source, text.as_ref());
    }
}

pub(crate) fn count(source: &str, what: &str, last: impl AsRef<str>) {
    if let Some(r) = recorder() {
        r.count(source, what, last.as_ref());
    }
}

pub(crate) fn log_line(text: &str) {
    if let Some(r) = recorder() {
        r.log_line(text);
    }
}

/// An incident with no report: a journal line and a place in the run's
/// list. Without a recorder, the incident is built here at uptime zero.
// Phase 3: the stall watcher records its incidents through this.
#[allow(dead_code)]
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

/// The text a report would have now, with no file written (Phase 4's
/// "Copy report"). `None` only when no recorder was started.
// Phase 4: "Copy report" composes the text of a report without writing it.
#[allow(dead_code)]
pub(crate) fn compose(kind: IncidentKind, summary: &str, parts: &ReportParts) -> Option<String> {
    recorder().map(|r| r.compose(kind, summary, parts))
}

/// Keep the newest five runs and fifty reports and remove the rest.
/// Called by `run` on the line after `start` (Phase 3 writes up the
/// runs that died between the two).
pub(crate) fn prune() {
    if let Some(r) = recorder() {
        r.prune();
    }
}

pub(crate) fn publish(snapshot: Snapshot) {
    if let Some(r) = recorder() {
        r.publish(snapshot);
    }
}

pub(crate) fn last_snapshot() -> Option<Snapshot> {
    recorder().and_then(|r| r.last_snapshot())
}

/// The incidents of this run; empty without a recorder.
// Phase 4: the panel lists the run's incidents.
#[allow(dead_code)]
pub(crate) fn incidents() -> Vec<Incident> {
    recorder().map(|r| r.incidents()).unwrap_or_default()
}

/// Where reports are saved; `None` when they cannot be.
// Phase 3: the stall watcher and the exit watcher read the directory from it.
#[allow(dead_code)]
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

thread_local! {
    /// The time the phases that ended inside the current one took.
    static INSIDE: Cell<Duration> = const { Cell::new(Duration::ZERO) };
    /// The phase of this turn with the most time of its own.
    static LONGEST: Cell<(Duration, &'static str)> = const { Cell::new((Duration::ZERO, "idle")) };
}

/// A turn longer than this is journaled.
pub(crate) const SLOW_TURN: Duration = Duration::from_millis(250);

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
    inside_before: Duration,
}

/// The main thread is doing `phase` until the guard is dropped.
pub(crate) fn enter(phase: &'static str) -> PhaseGuard {
    PhaseGuard {
        phase,
        previous: set_phase(phase),
        entered: Instant::now(),
        inside_before: INSIDE.replace(Duration::ZERO),
    }
}

impl PhaseGuard {
    /// How long the phase took, and how much of that outside the phases
    /// entered within it. Leaves the accounts as the enclosing phase
    /// needs them.
    fn close(&self) -> (Duration, Duration) {
        let took = self.entered.elapsed();
        let own = took.saturating_sub(INSIDE.get());
        if own > LONGEST.get().0 {
            LONGEST.set((own, self.phase));
        }
        INSIDE.set(self.inside_before + took);
        (took, own)
    }
}

impl Drop for PhaseGuard {
    fn drop(&mut self) {
        self.close();
        set_phase(self.previous);
    }
}

/// One call of the event loop into the shell. Dropped at its end: a
/// turn that took longer than `SLOW_TURN` is journaled with the phase
/// it spent the most time in.
pub(crate) struct TurnGuard(Option<PhaseGuard>);

pub(crate) fn turn(phase: &'static str) -> TurnGuard {
    LONGEST.set((Duration::ZERO, phase));
    TurnGuard(Some(enter(phase)))
}

/// The journal's line for a turn, or nothing for one that was quick.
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
        let (took, _) = guard.close();
        set_phase("idle");
        std::mem::forget(guard);
        if let Some(text) = slow_turn_text(took, LONGEST.get()) {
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
        let turn = turn("window-event");
        {
            let _f = enter("frame");
            std::thread::sleep(Duration::from_millis(30));
            {
                let _m = enter("menu");
                std::thread::sleep(Duration::from_millis(80));
                assert_eq!(phase(), "menu");
            }
            assert_eq!(phase(), "frame");
        }
        assert_eq!(LONGEST.get().1, "menu");
        drop(turn);
        assert_eq!(phase(), "idle");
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

    #[test]
    fn a_panic_is_a_report_with_its_message_place_backtrace_and_phase() {
        let dir = tempfile::tempdir().unwrap();
        let r = recorder(dir.path());
        let path = r
            .panicked(&panic_of("index out of bounds", "src/a.rs:10:5"))
            .unwrap();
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
        assert!(r.panicked(&panic_of("boom", "src/a.rs:10:5")).is_some());
        assert!(r.panicked(&panic_of("boom", "src/a.rs:10:5")).is_none());
        assert!(r.panicked(&panic_of("boom", "src/a.rs:10:5")).is_none());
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
        assert!(r.panicked(&panic_of("one", "src/a.rs:1:1")).is_some());
        assert!(r.panicked(&panic_of("two", "src/b.rs:2:2")).is_some());
        assert_eq!(reports(dir.path()).len(), 2);
    }

    #[test]
    fn a_panic_while_the_lock_is_held_writes_a_bare_report_and_does_not_wait() {
        let dir = tempfile::tempdir().unwrap();
        let r = recorder(dir.path());
        let guard = r.inner.lock().unwrap();
        let started = Instant::now();
        let path = r.panicked(&panic_of("held", "src/c.rs:3:3")).unwrap();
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
        let path = r
            .panicked(&panic_of("after poison", "src/d.rs:4:4"))
            .unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("after poison"));
        assert!(!text.contains("The recorder was busy"));
        r.journal("shell", "a journal line after the poison");
        assert!(run_log_text(&r).contains("a journal line after the poison"));
    }
}
