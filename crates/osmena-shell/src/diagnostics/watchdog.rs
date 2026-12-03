//! The watchdog: a thread that posts a beat to the event loop once a
//! second and judges how far the main thread has answered.
//!
//! The judging is [`Judge`], which knows no thread and no clock: it is
//! given the time, the beats sent and answered, and whether the main
//! thread is blocked on purpose.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use osmena_core::diagnostics::{IncidentKind, Stack};
use winit::event_loop::EventLoopProxy;

use super::{ReportParts, system};
use crate::app::AppEvent;

/// How often the watchdog looks.
pub(crate) const TICK: Duration = Duration::from_secs(1);
/// A beat unanswered this long begins a stall.
pub(crate) const STALL: Duration = Duration::from_secs(2);
/// A beat unanswered this long is a hang.
pub(crate) const HANG: Duration = Duration::from_secs(15);
/// A tick this much later than it was due means the whole process stood
/// still (the system slept, a debugger held it): nothing is concluded
/// from that time.
const LATE: Duration = Duration::from_secs(3);

/// What one look concluded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Verdict {
    /// Nothing to report: the beat is answered, or none is out.
    Fine,
    /// A beat has gone unanswered for [`STALL`].
    StallBegan,
    /// The stall has lasted [`HANG`].
    Hang,
    /// The main thread is answering again, or is blocked on purpose.
    Recovered {
        /// How long the stall lasted, from the beat that went unanswered.
        stalled: Duration,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    Fine,
    Stalled(Instant),
    Hung(Instant),
}

/// Decides stall, hang and recovery. One per process, owned by the
/// watchdog thread.
#[derive(Debug)]
pub(crate) struct Judge {
    last_tick: Option<Instant>,
    answered: u64,
    /// Since when the beat that is out has been waited for.
    waiting: Option<Instant>,
    state: State,
}

impl Default for Judge {
    fn default() -> Self {
        Judge {
            last_tick: None,
            answered: 0,
            waiting: None,
            state: State::Fine,
        }
    }
}

impl Judge {
    /// The watchdog's own work after a look ended at `at`. The next look
    /// measures its lateness from here, so the time a report took to write
    /// is not taken for a suspension of the process.
    pub(crate) fn worked_until(&mut self, at: Instant) {
        self.last_tick = Some(at);
    }

    /// One look. `sent` and `answered` are the numbers of the last beat
    /// posted and the last one the main thread answered; `modal` says
    /// the main thread is in a phase it is blocked in on purpose.
    pub(crate) fn tick(&mut self, now: Instant, sent: u64, answered: u64, modal: bool) -> Verdict {
        let previous = self.last_tick.replace(now);
        let progressed = answered > self.answered;
        self.answered = answered;
        // The watchdog itself was not running: neither was anything else.
        if let Some(previous) = previous
            && now.duration_since(previous) > TICK + LATE
        {
            self.waiting = None;
            self.state = State::Fine;
            return Verdict::Fine;
        }
        if answered >= sent || progressed || modal {
            self.waiting = None;
            return match std::mem::replace(&mut self.state, State::Fine) {
                State::Fine => Verdict::Fine,
                State::Stalled(since) | State::Hung(since) => Verdict::Recovered {
                    stalled: now.duration_since(since),
                },
            };
        }
        // The beat that is out was posted at the previous look.
        let since = *self.waiting.get_or_insert(previous.unwrap_or(now));
        let waited = now.duration_since(since);
        match self.state {
            State::Fine if waited >= STALL => {
                self.state = State::Stalled(since);
                Verdict::StallBegan
            }
            State::Stalled(since) if waited >= HANG => {
                self.state = State::Hung(since);
                Verdict::Hang
            }
            _ => Verdict::Fine,
        }
    }
}

/// How a stall's first sample stands. Shared by the stall, the thread that
/// takes the sample and the hang report that may wait for its stack; taken
/// under its own lock for an assignment or two, never across I/O.
#[derive(Debug, Default)]
struct FirstSample {
    /// How the sample ended: `None` while it runs, `Some(true)` when it gave
    /// a stack of the main thread, `Some(false)` when it gave none (it failed,
    /// or its file has no main thread in it).
    ended: Option<bool>,
    /// The hang report that waits for the sample's stack. Set only while the
    /// sample runs, and taken by the thread that ends it.
    report: Option<PathBuf>,
}

/// A stall's sample: the file it is written to, and how it stands.
#[derive(Clone)]
struct Sample {
    file: PathBuf,
    state: Arc<Mutex<FirstSample>>,
}

/// A stall that has begun and not yet been written up.
#[derive(Clone)]
struct Stall {
    /// Tells this stall from every other begun in the process.
    id: u64,
    began: Instant,
    phase: &'static str,
    /// The sample started for it; `None` when none was due.
    sample: Option<Sample>,
    /// The hang report, once the stall became one.
    report: Option<PathBuf>,
}

/// The beats sent to the event loop.
static SENT: AtomicU64 = AtomicU64::new(0);
/// The last beat the main thread answered.
static ANSWERED: AtomicU64 = AtomicU64::new(0);
static STARTED: AtomicBool = AtomicBool::new(false);
static STALL_NOW: Mutex<Option<Stall>> = Mutex::new(None);
/// The number the next stall takes.
static NEXT_STALL: AtomicU64 = AtomicU64::new(1);

fn stall_slot() -> MutexGuard<'static, Option<Stall>> {
    STALL_NOW.lock().unwrap_or_else(PoisonError::into_inner)
}

fn lock_state(state: &Mutex<FirstSample>) -> MutexGuard<'_, FirstSample> {
    state.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Whether a sample has ended, as far as it has got: `None` while it runs
/// or when there is none.
fn ended_of(sample: Option<&Sample>) -> Option<bool> {
    sample.and_then(|sample| lock_state(&sample.state).ended)
}

/// Start the watchdog. Once per process; a second call does nothing.
pub(crate) fn start(proxy: EventLoopProxy<AppEvent>) {
    if STARTED.swap(true, Ordering::SeqCst) {
        return;
    }
    let spawned = std::thread::Builder::new()
        .name("Watchdog".to_string())
        .spawn(move || run(&proxy));
    if let Err(e) = spawned {
        log::warn!("cannot start the watchdog: {e}");
    }
}

/// The main thread answers beat `n`. This is also where a stall that
/// has ended is written up: by the thread that stalled, once it is back.
pub(crate) fn answered(n: u64) {
    ANSWERED.fetch_max(n, Ordering::SeqCst);
    let ended = stall_slot().take();
    if let Some(stall) = ended {
        record(&stall, stall.began.elapsed());
    }
}

fn run(proxy: &EventLoopProxy<AppEvent>) {
    let mut judge = Judge::default();
    let mut sampled: Option<Instant> = None;
    // The stall this thread is judging, kept here as well as in the slot:
    // the main thread may take the slot's stall away before a hang is written.
    let mut judged: Option<Stall> = None;
    loop {
        std::thread::sleep(TICK);
        let now = Instant::now();
        let sent = SENT.load(Ordering::SeqCst);
        let answered = ANSWERED.load(Ordering::SeqCst);
        match judge.tick(now, sent, answered, super::is_modal()) {
            Verdict::Fine => {}
            Verdict::StallBegan => judged = stall_began(now, &mut sampled),
            Verdict::Hang => hang(judged.as_ref()),
            Verdict::Recovered { stalled } => {
                judged = None;
                // The main thread writes it up when it answers; this is
                // for a stall that ran into a menu or a dialog.
                let ended = stall_slot().take();
                if let Some(stall) = ended {
                    record(&stall, stalled);
                }
            }
        }
        // One beat out at a time: a blocked main thread comes back to
        // one beat, not to one for every second it was away.
        if answered >= sent {
            SENT.store(sent + 1, Ordering::SeqCst);
            if proxy.send_event(AppEvent::Beat(sent + 1)).is_err() {
                // The event loop is gone: so is the browser.
                return;
            }
        }
        judge.worked_until(Instant::now());
    }
}

/// Begin a stall in `slot`, unless a stall is there and unanswered: that
/// one is kept with its report and its sample. Returns whether `stall`
/// was begun.
fn begin_stall(slot: &mut Option<Stall>, stall: Stall) -> bool {
    if slot.is_some() {
        return false;
    }
    *slot = Some(stall);
    true
}

/// The main thread's stall began at `now`. The stall is recorded in the
/// slot first, then its sample, if one is due, is started. Returns the
/// stall the slot holds after this: the new one, or the unanswered one that
/// kept its place.
fn stall_began(now: Instant, sampled: &mut Option<Instant>) -> Option<Stall> {
    let began = now.checked_sub(STALL).unwrap_or(now);
    let phase = super::phase();
    let id = NEXT_STALL.fetch_add(1, Ordering::SeqCst);
    // Before the slot's lock: the recorder's lock is never taken under it.
    let dir = super::dir();
    let mut slot = stall_slot();
    let sample = if slot.is_none() {
        plan_sample(dir, now, sampled).map(|file| Sample {
            file,
            state: Arc::default(),
        })
    } else {
        None
    };
    let begun = begin_stall(
        &mut slot,
        Stall {
            id,
            began,
            phase,
            sample,
            report: None,
        },
    );
    let current = slot.clone();
    drop(slot);
    if begun && let Some(sample) = current.as_ref().and_then(|stall| stall.sample.clone()) {
        start_sample(sample);
    }
    current
}

/// The file a stall's sample is written to, when one is due: on macOS
/// with a recorder's directory, and once the last one is a minute old or
/// more. A stall within that minute is not sampled and names no file.
fn plan_sample(
    dir: Option<PathBuf>,
    now: Instant,
    sampled: &mut Option<Instant>,
) -> Option<PathBuf> {
    let dir = dir.filter(|_| cfg!(target_os = "macos"))?;
    if !sample_due(*sampled, now) {
        return None;
    }
    *sampled = Some(now);
    Some(dir.join(format!(
        "stall-{}-sample.txt",
        osmena_core::diagnostics::stamp(unix_now())
    )))
}

/// Start a stall's sample into its file. A sample that cannot be started
/// has ended at once, without a file.
fn start_sample(sample: Sample) {
    let Sample { file, state } = sample;
    let failed = Arc::clone(&state);
    let started = spawn_sample(file, move |into, main| finish_sample(&state, into, main));
    if !started {
        lock_state(&failed).ended = Some(false);
    }
}

/// A stall's sample has ended. `main` is the main thread's stack when the
/// sample gave one, `None` when it failed or its file has no main thread in
/// it. A hang report that waits for the stack is taken out of the state
/// here, by this one place, and the stack goes into it.
fn finish_sample(state: &Mutex<FirstSample>, into: &Path, main: Option<String>) {
    let waiting = {
        let mut first = lock_state(state);
        first.ended = Some(main.is_some());
        first.report.take()
    };
    let Some(report) = waiting else { return };
    match main {
        Some(main) => {
            keep_first_sample(into, &report);
            append_stack(&report, FIRST_SAMPLE, &main);
        }
        None => append_stack(&report, FIRST_SAMPLE, &failed_text(into)),
    }
}

/// The title of a hang report's first stack.
const FIRST_SAMPLE: &str = "The main thread two seconds into the stall (sample 1)";

/// The sentence a hang report gives for a first sample that gave no stack of
/// the main thread.
const FIRST_FAILED: &str = "The first sample gave no stack of the main thread.";

/// The text of a hang report's first stack when its sample gave none. Names
/// the sample's file when it is there, so that a reader can open it.
fn failed_text(file: &Path) -> String {
    if file.exists() {
        format!(
            "{FIRST_FAILED} Its file, `{}`, is beside this report.",
            file_name(file)
        )
    } else {
        FIRST_FAILED.to_string()
    }
}

/// What a hang report says beyond its summary. `first`: the file of the
/// stall's sample, when one was started for it. `ended`: how that sample
/// stood when the report's stacks were taken, the reading they were built
/// from. `samples`: this system can give the threads' stacks.
fn hang_detail(
    began_in: &str,
    now_in: &str,
    first: Option<&str>,
    ended: Option<bool>,
    samples: bool,
) -> String {
    let mut detail = format!(
        "The main thread has answered no beat for {} s. It was in the phase `{began_in}` when the stall began and is in `{now_in}` now. The snapshot below is the last one it published before it stopped.",
        HANG.as_secs()
    );
    if !samples {
        detail.push_str(
            " This system has no tool for the threads' stacks: the phase is all there is.",
        );
        return detail;
    }
    match (first, ended) {
        (Some(file), Some(true)) => detail.push_str(&format!(
            " The first sample was taken two seconds into the stall as `{file}` and is copied to `-sample-1.txt` beside this report; its main thread's stack is under Stacks."
        )),
        (Some(file), Some(false)) => detail.push_str(&format!(
            " A first sample was started as `{file}` but gave no stack of the main thread; there is no `-sample-1.txt`."
        )),
        (Some(file), None) => detail.push_str(&format!(
            " The first sample was still being taken as `{file}` when this was written. When it ends, if it gives a stack of the main thread, its file is copied to `-sample-1.txt` and that stack is added at the end of this report; if it gives none, a line there says so."
        )),
        (None, _) => detail.push_str(
            " No first sample was taken for this stall, as one had been taken within the minute before, so there is no `-sample-1.txt`.",
        ),
    }
    detail.push_str(" The second sample, `-sample-2.txt`, was taken at the hang and is added at the end of this report when it finishes, if it gives a stack.");
    detail
}

/// Copy the stall's sample to `<report>-sample-1.txt`, so that a hang
/// report's files are all named after it. The stall's own file stays.
fn keep_first_sample(stall_sample: &Path, report: &Path) -> Option<PathBuf> {
    let first = sample_beside(report, 1);
    std::fs::copy(stall_sample, &first).ok().map(|_| first)
}

/// The first sample's stacks as a hang report is written, for a sample that
/// has ended (`ended`) or not. A failed one is quoted as failed; a running
/// one has none yet.
fn first_stacks(ended: Option<bool>, file: &Path) -> Vec<Stack> {
    match ended {
        Some(true) => main_of(file)
            .map(|text| Stack {
                title: FIRST_SAMPLE.to_string(),
                text,
            })
            .into_iter()
            .collect(),
        Some(false) => vec![Stack {
            title: FIRST_SAMPLE.to_string(),
            text: failed_text(file),
        }],
        None => Vec::new(),
    }
}

/// The main thread's stack out of a sample's file, when it can be read.
fn main_of(file: &Path) -> Option<String> {
    std::fs::read_to_string(file)
        .ok()
        .as_deref()
        .and_then(system::main_thread_part)
}

/// A hang report has been written. A sample that was running then gets the
/// report: its thread adds the stack when it ends. A sample that ended after
/// the first look (`ended` was `None`) and ended before this, has no thread
/// left to add it, so it is added here. The lock decides which: the report
/// is set only while the sample runs, and the thread takes it only then.
fn settle_first_sample(sample: &Sample, ended: Option<bool>, report: &Path) {
    let late = {
        let mut first = lock_state(&sample.state);
        if first.ended.is_none() {
            first.report = Some(report.to_path_buf());
        }
        first.ended
    };
    match (ended, late) {
        // Ended before the report was written: its stack is already among
        // the report's stacks, and only the copy is left to make.
        (Some(ok), _) => keep_if_complete(sample, Some(ok), report),
        // Ended after the first look but before the report was attached: no
        // thread is left to add it, so the hang adds it here.
        (None, Some(ok)) => {
            keep_if_complete(sample, Some(ok), report);
            if ok {
                if let Some(main) = main_of(&sample.file) {
                    append_stack(report, FIRST_SAMPLE, &main);
                }
            } else {
                append_stack(report, FIRST_SAMPLE, &failed_text(&sample.file));
            }
        }
        // Still running: the thread that ends it adds the stack.
        (None, None) => {}
    }
}

/// Copies a stall's sample to the report when it ended well.
fn keep_if_complete(sample: &Sample, ended: Option<bool>, report: &Path) {
    if ended == Some(true) {
        keep_first_sample(&sample.file, report);
    }
}

/// The detail and the first stacks of a hang report, both built from `ended`:
/// the reading of the stall's sample that the caller took once. `samples`:
/// this system can give the threads' stacks.
fn hang_parts(
    stall: Option<&Stall>,
    now_in: &str,
    ended: Option<bool>,
    samples: bool,
) -> (String, Vec<Stack>) {
    let began_in = stall.map_or(now_in, |stall| stall.phase);
    let sample = stall.and_then(|stall| stall.sample.as_ref());
    let stacks = sample.map_or_else(Vec::new, |sample| first_stacks(ended, &sample.file));
    let first = sample.map(|sample| file_name(&sample.file));
    let detail = hang_detail(began_in, now_in, first.as_deref(), ended, samples);
    (detail, stacks)
}

/// What follows a hang report being written, if it was: the report is
/// attached to the stall, the stall's first sample is settled against
/// `ended`, the reading `hang_parts` was built from, and the second sample
/// is started through `second` when this system takes one. With no report
/// there is nothing to attach or settle, and no second sample is asked for.
fn after_written(
    stall: Option<&Stall>,
    ended: Option<bool>,
    report: Option<&Path>,
    samples: bool,
    second: impl FnOnce(&Path),
) {
    let Some(report) = report else { return };
    if let Some(stall) = stall {
        attach_report(stall.id, report);
    }
    if let Some(sample) = stall.and_then(|stall| stall.sample.as_ref()) {
        settle_first_sample(sample, ended, report);
    }
    if samples {
        second(report);
    }
}

fn hang(stall: Option<&Stall>) {
    let now_in = super::phase();
    // The sample's state as the report is written: its parts and what is
    // settled after the report both take this one reading.
    let ended = ended_of(stall.and_then(|stall| stall.sample.as_ref()));
    let samples = cfg!(target_os = "macos");
    let (detail, stacks) = hang_parts(stall, now_in, ended, samples);
    let report = super::report(
        IncidentKind::Hang,
        &format!(
            "hang: no beat answered for {} s in {now_in}",
            HANG.as_secs()
        ),
        ReportParts {
            detail,
            snapshot: super::last_snapshot(),
            pointer_test: None,
            stacks,
            healed: false,
            forced: false,
        },
    );
    after_written(stall, ended, report.as_deref(), samples, |report| {
        let into = sample_beside(report, 2);
        let report = report.to_path_buf();
        spawn_sample(into, move |_into, main| {
            if let Some(main) = main {
                append_stack(&report, "The main thread at the hang (sample 2)", &main);
            }
        });
    });
}

/// Records the hang report in the slot, when the stall is still the one
/// there. Taken as a statement of its own, so no lock is held across I/O.
fn attach_report(id: u64, report: &Path) {
    let mut slot = stall_slot();
    if let Some(stall) = slot.as_mut().filter(|stall| stall.id == id) {
        stall.report = Some(report.to_path_buf());
    }
}

/// A stall that ended: an incident, or the end of a hang already reported.
fn record(stall: &Stall, stalled: Duration) {
    if stall.report.is_some() {
        super::journal(
            "shell",
            format!(
                "the hang ended after {:.1} s{}",
                stalled.as_secs_f64(),
                sample_clause(sample_named(stall))
            ),
        );
    } else {
        super::incident(IncidentKind::Stall, &stall_text(stall, stalled), false);
    }
}

/// The stall's sample as a summary names it: its file, and whether it has
/// finished. `None` when none was started or it failed (it names no file).
fn sample_named(stall: &Stall) -> Option<(&Path, bool)> {
    let sample = stall.sample.as_ref()?;
    match ended_of(Some(sample)) {
        None => Some((sample.file.as_path(), false)),
        Some(true) => Some((sample.file.as_path(), true)),
        Some(false) => None,
    }
}

/// The summary of a stall that ended after `stalled`: its sample, when one
/// was started and did not fail, is named whether or not it has finished.
fn stall_text(stall: &Stall, stalled: Duration) -> String {
    stall_summary(stalled, stall.phase, sample_named(stall))
}

/// `sample`: the file a sample was started into, and whether it has finished.
fn stall_summary(stalled: Duration, phase: &str, sample: Option<(&Path, bool)>) -> String {
    format!(
        "stall {:.1} s in {phase}{}",
        stalled.as_secs_f64(),
        sample_clause(sample)
    )
}

/// The clause that names a stall's sample, empty when there is none.
fn sample_clause(sample: Option<(&Path, bool)>) -> String {
    match sample {
        Some((file, true)) => format!(", sample: {}", file_name(file)),
        Some((file, false)) => format!(
            ", sample (being written when this was recorded): {}",
            file_name(file)
        ),
        None => String::new(),
    }
}

fn sample_due(last: Option<Instant>, now: Instant) -> bool {
    last.is_none_or(|last| now.duration_since(last) >= Duration::from_secs(60))
}

/// Sample this process for two seconds on a thread of its own (the
/// watchdog must go on ticking) and hand `then` the file and the main
/// thread's part.
/// Returns whether the thread was started.
fn spawn_sample(into: PathBuf, then: impl FnOnce(&Path, Option<String>) + Send + 'static) -> bool {
    let spawned = std::thread::Builder::new()
        .name("DiagnosticsSample".to_string())
        .spawn(move || {
            let main = system::sample(std::process::id(), 2, &into);
            then(&into, main);
        });
    match spawned {
        Ok(_) => true,
        Err(e) => {
            log::warn!("cannot sample this process: {e}");
            false
        }
    }
}

/// `<report>-sample-<n>.txt`, beside the report.
fn sample_beside(report: &Path, n: u32) -> PathBuf {
    let stem = report.file_stem().unwrap_or_default().to_string_lossy();
    report.with_file_name(format!("{stem}-sample-{n}.txt"))
}

/// The heading under which stacks are added to a report already on disk.
const ADDED_LATER: &str = "## Stacks added later";

/// Add a stack to a report that is already written, in the shape core's
/// `render` gives one (`### <title>`, the text in a four-backtick `text`
/// fence), under a heading of its own written the first time.
fn append_stack(report: &Path, title: &str, text: &str) {
    use std::io::Write;
    let headed = std::fs::read_to_string(report).is_ok_and(|before| before.contains(ADDED_LATER));
    let heading = if headed {
        String::new()
    } else {
        format!("\n{ADDED_LATER}\n")
    };
    let section = format!("{heading}\n### {title}\n\n````text\n{text}\n````\n");
    let written = std::fs::OpenOptions::new()
        .append(true)
        .open(report)
        .and_then(|mut file| file.write_all(section.as_bytes()));
    if let Err(e) = written {
        log::warn!("cannot add to {}: {e}", report.display());
    }
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

fn unix_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A judge and the verdicts of `seconds` looks a second apart, the
    /// main thread answering nothing after beat 1, starting at `start`.
    fn silent(
        judge: &mut Judge,
        start: Instant,
        from: u64,
        seconds: u64,
        modal: bool,
    ) -> Vec<Verdict> {
        (from..from + seconds)
            .map(|s| judge.tick(start + Duration::from_secs(s), 2, 1, modal))
            .collect()
    }

    #[test]
    fn a_main_thread_that_answers_every_beat_is_fine() {
        let mut judge = Judge::default();
        let start = Instant::now();
        for s in 0..120u64 {
            let verdict = judge.tick(start + Duration::from_secs(s), s, s, false);
            assert_eq!(verdict, Verdict::Fine, "at {s} s");
        }
    }

    #[test]
    fn two_seconds_unanswered_begin_a_stall_and_the_answer_ends_it() {
        let mut judge = Judge::default();
        let start = Instant::now();
        assert_eq!(judge.tick(start, 1, 1, false), Verdict::Fine);
        // Beat 2 was posted at 0 s and is never answered.
        assert_eq!(
            silent(&mut judge, start, 1, 4, false),
            [
                Verdict::Fine,
                Verdict::StallBegan,
                Verdict::Fine,
                Verdict::Fine
            ]
        );
        // Answered at 5 s: stalled since the beat was posted.
        assert_eq!(
            judge.tick(start + Duration::from_secs(5), 2, 2, false),
            Verdict::Recovered {
                stalled: Duration::from_secs(5)
            }
        );
        assert_eq!(
            judge.tick(start + Duration::from_secs(6), 3, 3, false),
            Verdict::Fine
        );
    }

    #[test]
    fn fifteen_seconds_unanswered_are_a_hang_reported_once() {
        let mut judge = Judge::default();
        let start = Instant::now();
        judge.tick(start, 1, 1, false);
        let verdicts = silent(&mut judge, start, 1, 30, false);
        assert_eq!(verdicts[1], Verdict::StallBegan);
        assert_eq!(verdicts[14], Verdict::Hang, "at 15 s");
        let hangs = verdicts.iter().filter(|v| **v == Verdict::Hang).count();
        let stalls = verdicts
            .iter()
            .filter(|v| **v == Verdict::StallBegan)
            .count();
        assert_eq!((stalls, hangs), (1, 1));
        // The answer after a hang is a recovery too, with the whole time.
        assert_eq!(
            judge.tick(start + Duration::from_secs(31), 2, 2, false),
            Verdict::Recovered {
                stalled: Duration::from_secs(31)
            }
        );
    }

    #[test]
    fn a_modal_phase_of_a_minute_is_neither_a_stall_nor_a_hang() {
        let mut judge = Judge::default();
        let start = Instant::now();
        judge.tick(start, 1, 1, false);
        let verdicts = silent(&mut judge, start, 1, 60, true);
        assert!(verdicts.iter().all(|v| *v == Verdict::Fine), "{verdicts:?}");
    }

    #[test]
    fn a_block_after_a_modal_phase_is_counted_from_the_phases_end() {
        let mut judge = Judge::default();
        let start = Instant::now();
        judge.tick(start, 1, 1, false);
        // A menu open for a minute, then the main thread blocks without
        // having answered the beat that was out.
        silent(&mut judge, start, 1, 60, true);
        let verdicts = silent(&mut judge, start, 61, 16, false);
        // Counted from 60 s, the last look that saw the menu.
        assert_eq!(verdicts[0], Verdict::Fine, "61 s: one second");
        assert_eq!(verdicts[1], Verdict::StallBegan, "62 s: two seconds");
        assert_eq!(verdicts[14], Verdict::Hang, "75 s: fifteen seconds");
    }

    #[test]
    fn a_stall_that_runs_into_a_modal_phase_ends_there() {
        let mut judge = Judge::default();
        let start = Instant::now();
        judge.tick(start, 1, 1, false);
        // A slow frame (3 s), then the menu it opens.
        assert_eq!(
            silent(&mut judge, start, 1, 3, false),
            [Verdict::Fine, Verdict::StallBegan, Verdict::Fine]
        );
        assert_eq!(
            judge.tick(start + Duration::from_secs(4), 2, 1, true),
            Verdict::Recovered {
                stalled: Duration::from_secs(4)
            }
        );
        let later = silent(&mut judge, start, 5, 60, true);
        assert!(later.iter().all(|v| *v == Verdict::Fine));
    }

    #[test]
    fn a_tick_that_comes_late_starts_the_count_again() {
        let mut judge = Judge::default();
        let start = Instant::now();
        judge.tick(start, 1, 1, false);
        assert_eq!(
            judge.tick(start + Duration::from_secs(1), 2, 1, false),
            Verdict::Fine
        );
        // The process slept for a minute with a beat out.
        assert_eq!(
            judge.tick(start + Duration::from_secs(61), 2, 1, false),
            Verdict::Fine
        );
        // Still unanswered: a stall two seconds after the late look, not at once.
        assert_eq!(
            judge.tick(start + Duration::from_secs(62), 2, 1, false),
            Verdict::Fine
        );
        assert_eq!(
            judge.tick(start + Duration::from_secs(63), 2, 1, false),
            Verdict::StallBegan
        );
    }

    #[test]
    fn a_stall_forgotten_by_a_late_tick_is_not_reported_as_recovered() {
        let mut judge = Judge::default();
        let start = Instant::now();
        judge.tick(start, 1, 1, false);
        silent(&mut judge, start, 1, 3, false);
        judge.tick(start + Duration::from_secs(64), 2, 1, false);
        assert_eq!(
            judge.tick(start + Duration::from_secs(65), 2, 2, false),
            Verdict::Fine
        );
    }

    #[test]
    fn a_stall_reads_with_its_length_its_phase_and_its_sample() {
        assert_eq!(
            stall_summary(Duration::from_millis(2400), "pump/engine.spin", None),
            "stall 2.4 s in pump/engine.spin"
        );
        assert_eq!(
            stall_summary(
                Duration::from_secs(9),
                "frame",
                Some((Path::new("/d/stall-20261202-153127-sample.txt"), true))
            ),
            "stall 9.0 s in frame, sample: stall-20261202-153127-sample.txt"
        );
    }

    /// A sample planned into `file` whose state has `ended`.
    fn sample_at(file: &Path, ended: Option<bool>) -> Sample {
        Sample {
            file: file.to_path_buf(),
            state: Arc::new(Mutex::new(FirstSample {
                ended,
                report: None,
            })),
        }
    }

    /// A stall begun in `frame` with `sample` as its sample, or none.
    fn stall_with(sample: Option<Sample>) -> Stall {
        Stall {
            id: 1,
            began: Instant::now(),
            phase: "frame",
            sample,
            report: None,
        }
    }

    /// A sample of a stall that is a real main thread's stack in a complete
    /// file, as `sample` writes one (the main thread's part is `879 start`).
    const SAMPLE_FILE: &str = "Call graph:\n    879 Thread_237812803   DispatchQueue_1: com.apple.main-thread  (serial)\n      879 start\n\nTotal number in stack (recursive counted multiple, when >=5):\n";

    #[test]
    fn a_look_whose_own_work_took_five_seconds_is_not_a_suspension() {
        let mut judge = Judge::default();
        let start = Instant::now();
        judge.tick(start, 1, 1, false);
        // The look posted beat 2 and then spent five seconds on its work.
        judge.worked_until(start + Duration::from_secs(5));
        assert_eq!(
            judge.tick(start + Duration::from_secs(6), 2, 1, false),
            Verdict::Fine
        );
        // The beat was out from the end of that work: two seconds make a stall.
        assert_eq!(
            judge.tick(start + Duration::from_secs(7), 2, 1, false),
            Verdict::StallBegan
        );
    }

    #[test]
    fn a_gap_of_a_minute_after_the_work_is_still_a_suspension() {
        let mut judge = Judge::default();
        let start = Instant::now();
        judge.tick(start, 1, 1, false);
        judge.worked_until(start + Duration::from_secs(1));
        assert_eq!(
            judge.tick(start + Duration::from_secs(61), 2, 1, false),
            Verdict::Fine
        );
        assert_eq!(
            judge.tick(start + Duration::from_secs(62), 2, 1, false),
            Verdict::Fine
        );
        assert_eq!(
            judge.tick(start + Duration::from_secs(63), 2, 1, false),
            Verdict::StallBegan
        );
    }

    #[test]
    fn a_stall_that_ends_before_its_sample_finishes_names_the_planned_file() {
        let stall = stall_with(Some(sample_at(
            Path::new("/d/stall-20261202-153127-sample.txt"),
            None,
        )));
        assert_eq!(
            stall_text(&stall, Duration::from_millis(2600)),
            "stall 2.6 s in frame, sample (being written when this was recorded): stall-20261202-153127-sample.txt"
        );
    }

    #[test]
    fn a_stall_that_ends_after_its_sample_finishes_names_the_file_as_finished() {
        let stall = stall_with(Some(sample_at(
            Path::new("/d/stall-20261202-153127-sample.txt"),
            Some(true),
        )));
        assert_eq!(
            stall_text(&stall, Duration::from_millis(2600)),
            "stall 2.6 s in frame, sample: stall-20261202-153127-sample.txt"
        );
    }

    #[test]
    fn a_stall_for_which_no_sample_was_started_names_none() {
        let stall = stall_with(None);
        assert_eq!(
            stall_text(&stall, Duration::from_millis(2600)),
            "stall 2.6 s in frame"
        );
    }

    #[test]
    fn a_failed_sample_names_no_file() {
        let stall = stall_with(Some(sample_at(
            Path::new("/d/stall-20261202-153127-sample.txt"),
            Some(false),
        )));
        assert_eq!(
            stall_text(&stall, Duration::from_millis(2600)),
            "stall 2.6 s in frame"
        );
    }

    #[test]
    fn a_stall_begun_while_one_is_unanswered_keeps_that_stall_and_its_report() {
        let mut slot = None;
        let mut first = stall_with(Some(sample_at(Path::new("/d/first.txt"), Some(true))));
        first.report = Some(PathBuf::from("/d/hang.md"));
        assert!(begin_stall(&mut slot, first));
        assert!(!begin_stall(
            &mut slot,
            Stall {
                id: 2,
                ..stall_with(None)
            }
        ));
        let kept = slot.as_ref().expect("stall 1 is kept");
        assert_eq!(kept.id, 1);
        assert_eq!(kept.report, Some(PathBuf::from("/d/hang.md")));
    }

    #[test]
    fn a_stall_within_a_minute_of_the_last_planned_sample_plans_no_file() {
        let start = Instant::now();
        let later = start + Duration::from_secs(5);
        let mut sampled = Some(start);
        let planned = plan_sample(Some(PathBuf::from("/d")), later, &mut sampled);
        assert_eq!(planned, None);
        assert_eq!(sampled, Some(start), "the minute is still the one before");
    }

    #[test]
    fn a_stall_with_a_directory_plans_one_sample_file_and_no_second_within_the_minute() {
        let dir = tempfile::tempdir().unwrap();
        let start = Instant::now();
        let mut sampled = None;
        let planned = plan_sample(Some(dir.path().to_path_buf()), start, &mut sampled);
        if !cfg!(target_os = "macos") {
            // Elsewhere no sample is ever planned, so there is none to name.
            assert_eq!(planned, None);
            assert_eq!(sampled, None);
            return;
        }
        let file = planned.expect("a sample is planned on macOS");
        assert_eq!(file.parent(), Some(dir.path()));
        let name = file_name(&file);
        let stamp = name
            .strip_prefix("stall-")
            .and_then(|rest| rest.strip_suffix("-sample.txt"))
            .expect("the name is stall-<stamp>-sample.txt");
        // The stamp is YYYYMMDD-HHMMSS, as the report names are.
        assert_eq!(stamp.len(), 15, "{stamp}");
        assert!(
            stamp.bytes().enumerate().all(|(i, b)| if i == 8 {
                b == b'-'
            } else {
                b.is_ascii_digit()
            }),
            "{stamp}"
        );
        assert_eq!(sampled, Some(start));
        // A stall within the minute plans nothing and moves the minute on nothing.
        let within = start + Duration::from_secs(59);
        let dir_path = dir.path().to_path_buf();
        assert_eq!(
            plan_sample(Some(dir_path.clone()), within, &mut sampled),
            None
        );
        assert_eq!(sampled, Some(start));
        // A minute on, the next stall is planned again.
        let minute = start + Duration::from_secs(60);
        assert!(plan_sample(Some(dir_path), minute, &mut sampled).is_some());
        assert_eq!(sampled, Some(minute));
    }

    #[test]
    fn a_sample_is_taken_at_most_once_a_minute() {
        let start = Instant::now();
        assert!(sample_due(None, start));
        assert!(!sample_due(Some(start), start + Duration::from_secs(59)));
        assert!(sample_due(Some(start), start + Duration::from_secs(60)));
    }

    #[test]
    fn a_stack_is_added_to_a_report_that_is_already_on_disk() {
        let dir = tempfile::tempdir().unwrap();
        let report = dir.path().join("20261202-153127-hang.md");
        std::fs::write(&report, "# Hang\n\nbody\n").unwrap();
        append_stack(&report, "A second sample", "879 Thread_1\n  879 start");
        let text = std::fs::read_to_string(&report).unwrap();
        assert!(text.starts_with("# Hang\n\nbody\n"));
        // The shape core's `render` gives a stack, under a heading of its own.
        assert!(text.ends_with(
            "\n## Stacks added later\n\n### A second sample\n\n````text\n879 Thread_1\n  879 start\n````\n"
        ));
        // A second one goes under the same heading, which is written once.
        append_stack(&report, "A third", "x");
        let text = std::fs::read_to_string(&report).unwrap();
        assert_eq!(text.matches("## Stacks added later").count(), 1);
        assert!(text.ends_with("\n### A third\n\n````text\nx\n````\n"));
    }

    #[test]
    fn the_files_of_a_hang_are_named_after_its_report() {
        let report = Path::new("/d/20261202-153127-hang.md");
        assert_eq!(
            sample_beside(report, 1),
            PathBuf::from("/d/20261202-153127-hang-sample-1.txt")
        );
        assert_eq!(
            sample_beside(report, 2),
            PathBuf::from("/d/20261202-153127-hang-sample-2.txt")
        );
    }

    #[test]
    fn the_stalls_sample_becomes_the_hang_reports_first() {
        let dir = tempfile::tempdir().unwrap();
        let report = dir.path().join("20261202-153127-hang.md");
        let stall = dir.path().join("stall-20261202-153114-sample.txt");
        std::fs::write(&stall, "Call graph:\n").unwrap();
        let first = keep_first_sample(&stall, &report).expect("copied");
        assert_eq!(first, dir.path().join("20261202-153127-hang-sample-1.txt"));
        assert_eq!(std::fs::read_to_string(&first).unwrap(), "Call graph:\n");
        // The stall's own file stays: a stall incident may name it.
        assert!(stall.exists());
        // A sample that was never written copies nothing.
        assert_eq!(
            keep_first_sample(&dir.path().join("none.txt"), &report),
            None
        );
    }

    #[test]
    fn a_hang_says_where_its_samples_are() {
        let mac = hang_detail(
            "pump/engine.spin",
            "pump/engine.spin",
            Some("stall-20261202-153114-sample.txt"),
            Some(true),
            true,
        );
        assert!(mac.contains("no beat for 15 s"));
        assert!(mac.contains("`pump/engine.spin`"));
        assert!(mac.contains("-sample-1.txt") && mac.contains("-sample-2.txt"));
        let other = hang_detail("frame", "idle", None, None, false);
        assert!(other.contains("`frame`") && other.contains("`idle`"));
        assert!(!other.contains("-sample-"));
    }

    #[test]
    fn the_hang_detail_says_what_the_first_sample_is_in_each_case() {
        let file = "stall-20261202-153114-sample.txt";
        // Complete when the report was written: copied, and its stack is under Stacks.
        let complete = hang_detail("frame", "frame", Some(file), Some(true), true);
        assert!(complete.contains(
            "The first sample was taken two seconds into the stall as `stall-20261202-153114-sample.txt` and is copied to `-sample-1.txt` beside this report; its main thread's stack is under Stacks."
        ));
        assert!(!complete.contains("gave no stack"));
        assert!(!complete.contains("still being taken"));
        assert!(!complete.contains("No first sample was taken"));
        // Failed: started, no stack, no file, and nothing copied.
        let failed = hang_detail("frame", "frame", Some(file), Some(false), true);
        assert!(failed.contains(
            "A first sample was started as `stall-20261202-153114-sample.txt` but gave no stack of the main thread; there is no `-sample-1.txt`."
        ));
        assert!(!failed.contains("is copied"));
        assert!(!failed.contains("under Stacks"));
        assert!(!failed.contains("still being taken"));
        // Still being taken: copied only if it ends with a stack, and it is not under Stacks.
        let running = hang_detail("frame", "frame", Some(file), None, true);
        assert!(running.contains(
            "The first sample was still being taken as `stall-20261202-153114-sample.txt` when this was written."
        ));
        assert!(running.contains(
            "if it gives a stack of the main thread, its file is copied to `-sample-1.txt` and that stack is added at the end of this report; if it gives none, a line there says so."
        ));
        assert!(!running.contains("under Stacks"));
        assert!(!running.contains("gave no stack of the main thread"));
        assert!(!running.contains("No first sample was taken"));
        // None started, one having been taken within the minute: said so.
        let unstarted = hang_detail("frame", "frame", None, None, true);
        assert!(unstarted.contains("No first sample was taken"));
        assert!(unstarted.contains("taken within the minute before"));
        assert!(!unstarted.contains("is copied"));
        assert!(!unstarted.contains("under Stacks"));
    }

    #[test]
    fn the_second_sample_is_added_only_if_it_gives_a_stack() {
        let detail = hang_detail("frame", "frame", None, None, true);
        assert!(detail.contains(
            "The second sample, `-sample-2.txt`, was taken at the hang and is added at the end of this report when it finishes, if it gives a stack."
        ));
    }

    #[test]
    fn a_sample_that_ends_after_its_hang_is_written_adds_its_stack_to_the_report() {
        let dir = tempfile::tempdir().unwrap();
        let report = dir.path().join("20261202-153127-hang.md");
        std::fs::write(&report, "# Hang\n").unwrap();
        let sample = sample_at(&dir.path().join("stall-20261202-153114-sample.txt"), None);
        // The report is written while the sample runs: it waits for the stack.
        let before = first_stacks(None, &sample.file);
        assert!(before.is_empty());
        settle_first_sample(&sample, None, &report);
        // The sample ends: its thread finds the report and adds the stack.
        std::fs::write(&sample.file, SAMPLE_FILE).unwrap();
        finish_sample(&sample.state, &sample.file, main_of(&sample.file));
        let text = std::fs::read_to_string(&report).unwrap();
        assert_eq!(text.matches(FIRST_SAMPLE).count(), 1);
        assert!(text.contains("879 start"));
        assert!(sample_beside(&report, 1).exists());
        assert_eq!(lock_state(&sample.state).report, None, "taken once");
    }

    #[test]
    fn a_sample_that_ends_before_its_hang_is_written_is_quoted_once() {
        let dir = tempfile::tempdir().unwrap();
        let report = dir.path().join("20261202-153127-hang.md");
        std::fs::write(&report, "# Hang\n").unwrap();
        let sample = sample_at(&dir.path().join("stall-20261202-153114-sample.txt"), None);
        std::fs::write(&sample.file, SAMPLE_FILE).unwrap();
        finish_sample(&sample.state, &sample.file, main_of(&sample.file));
        // Written after the end: the stack is in the report's own stacks.
        let quoted = first_stacks(Some(true), &sample.file);
        assert_eq!(quoted.len(), 1);
        assert!(quoted[0].text.contains("879 start"));
        let before = std::fs::read_to_string(&report).unwrap();
        settle_first_sample(&sample, Some(true), &report);
        assert_eq!(std::fs::read_to_string(&report).unwrap(), before);
        assert!(sample_beside(&report, 1).exists());
    }

    #[test]
    fn a_sample_that_ends_just_as_its_hang_is_written_is_added_by_the_hang_once() {
        let dir = tempfile::tempdir().unwrap();
        let report = dir.path().join("20261202-153127-hang.md");
        std::fs::write(&report, "# Hang\n").unwrap();
        let sample = sample_at(&dir.path().join("stall-20261202-153114-sample.txt"), None);
        std::fs::write(&sample.file, SAMPLE_FILE).unwrap();
        // The sample ends first, while no report is attached: its thread
        // has nothing to add to. The hang was written reading it as running,
        // so when it attaches the report, the hang adds the stack itself.
        finish_sample(&sample.state, &sample.file, main_of(&sample.file));
        settle_first_sample(&sample, None, &report);
        let text = std::fs::read_to_string(&report).unwrap();
        assert_eq!(text.matches(FIRST_SAMPLE).count(), 1);
        assert!(text.contains("879 start"));
        assert!(sample_beside(&report, 1).exists());
        assert_eq!(lock_state(&sample.state).report, None);
    }

    #[test]
    fn a_stall_that_never_became_a_hang_touches_no_report() {
        let dir = tempfile::tempdir().unwrap();
        let sample = sample_at(&dir.path().join("stall-20261202-153114-sample.txt"), None);
        std::fs::write(&sample.file, SAMPLE_FILE).unwrap();
        finish_sample(&sample.state, &sample.file, main_of(&sample.file));
        // No hang report was ever attached: nothing was added and no
        // first-sample file was made beside any report.
        assert_eq!(lock_state(&sample.state).ended, Some(true));
        let names: Vec<_> = std::fs::read_dir(dir.path())
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(names.len(), 1, "{names:?}");
    }

    #[test]
    fn a_failed_sample_touches_a_waiting_report_by_one_line_and_copies_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let report = dir.path().join("20261202-153127-hang.md");
        std::fs::write(&report, "# Hang\n").unwrap();
        let sample = sample_at(&dir.path().join("stall-20261202-153114-sample.txt"), None);
        settle_first_sample(&sample, None, &report);
        finish_sample(&sample.state, &sample.file, None);
        let text = std::fs::read_to_string(&report).unwrap();
        assert_eq!(text.matches(FIRST_FAILED).count(), 1);
        assert!(text.contains("The first sample gave no stack of the main thread."));
        assert!(!text.contains("could not be taken"));
        assert!(!sample_beside(&report, 1).exists());
        assert_eq!(lock_state(&sample.state).ended, Some(false));
    }

    #[test]
    fn a_failed_sample_quoted_by_a_hang_copies_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let report = dir.path().join("20261202-153127-hang.md");
        std::fs::write(&report, "# Hang\n").unwrap();
        let sample = sample_at(
            &dir.path().join("stall-20261202-153114-sample.txt"),
            Some(false),
        );
        let quoted = first_stacks(Some(false), &sample.file);
        assert_eq!(quoted.len(), 1);
        assert_eq!(quoted[0].text, failed_text(&sample.file));
        settle_first_sample(&sample, Some(false), &report);
        assert_eq!(std::fs::read_to_string(&report).unwrap(), "# Hang\n");
        assert!(!sample_beside(&report, 1).exists());
    }

    #[test]
    fn a_failed_sample_that_ends_just_as_its_hang_is_written_adds_one_line() {
        let dir = tempfile::tempdir().unwrap();
        let report = dir.path().join("20261202-153127-hang.md");
        std::fs::write(&report, "# Hang\n").unwrap();
        let sample = sample_at(&dir.path().join("stall-20261202-153114-sample.txt"), None);
        // The sample gives no stack while no report is attached, as it can
        // between the hang's reading of its state and the settling.
        finish_sample(&sample.state, &sample.file, None);
        settle_first_sample(&sample, None, &report);
        let text = std::fs::read_to_string(&report).unwrap();
        assert_eq!(text.matches(FIRST_FAILED).count(), 1, "{text}");
        assert!(!sample_beside(&report, 1).exists());
        assert_eq!(lock_state(&sample.state).report, None);
    }

    #[test]
    fn the_parts_of_a_hang_say_what_its_first_sample_stood_at_in_each_case() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("stall-20261202-153114-sample.txt");
        // Each snapshot with the file it was read from: complete, failed
        // (a file with no main thread in it), and still being taken.
        let cases: [(Option<bool>, Option<&str>); 3] = [
            (Some(true), Some(SAMPLE_FILE)),
            (Some(false), Some("Call graph:\n")),
            (None, None),
        ];
        for (ended, contents) in cases {
            if let Some(contents) = contents {
                std::fs::write(&file, contents).unwrap();
            }
            let stall = stall_with(Some(sample_at(&file, None)));
            let (detail, stacks) = hang_parts(Some(&stall), "frame", ended, true);
            match ended {
                Some(true) => {
                    assert_eq!(stacks.len(), 1, "{ended:?}");
                    assert_eq!(stacks[0].title, FIRST_SAMPLE);
                    assert!(stacks[0].text.contains("879 start"));
                    assert!(detail.contains("under Stacks"), "{detail}");
                    assert!(!detail.contains("gave no stack"));
                }
                Some(false) => {
                    assert_eq!(stacks.len(), 1, "{ended:?}");
                    assert_eq!(stacks[0].text, failed_text(&file));
                    assert!(
                        detail.contains("gave no stack of the main thread"),
                        "{detail}"
                    );
                    assert!(!detail.contains("under Stacks"), "{detail}");
                }
                None => {
                    assert!(stacks.is_empty(), "{stacks:?}");
                    assert!(detail.contains("still being taken"), "{detail}");
                    assert!(!detail.contains("under Stacks"), "{detail}");
                }
            }
        }
    }

    #[test]
    fn a_hang_whose_first_sample_ends_after_its_report_is_written_adds_one_stack() {
        let dir = tempfile::tempdir().unwrap();
        let report = dir.path().join("20261202-153127-hang.md");
        std::fs::write(&report, "# Hang\n").unwrap();
        let file = dir.path().join("stall-20261202-153114-sample.txt");
        let stall = stall_with(Some(sample_at(&file, None)));
        let (_detail, stacks) = hang_parts(Some(&stall), "frame", None, true);
        assert!(stacks.is_empty());
        let mut asked = false;
        after_written(Some(&stall), None, Some(&report), true, |_| asked = true);
        assert!(asked, "the second sample is asked for");
        // The first sample ends after the report is written: its thread adds
        // the one stack.
        std::fs::write(&file, SAMPLE_FILE).unwrap();
        let sample = stall.sample.as_ref().unwrap();
        finish_sample(&sample.state, &file, main_of(&file));
        let text = std::fs::read_to_string(&report).unwrap();
        assert_eq!(text.matches(FIRST_SAMPLE).count(), 1, "{text}");
        assert!(text.contains("879 start"));
        assert!(sample_beside(&report, 1).exists());
    }

    #[test]
    fn a_hang_whose_first_sample_ends_between_its_reading_and_its_settling_adds_one_stack() {
        let dir = tempfile::tempdir().unwrap();
        let report = dir.path().join("20261202-153127-hang.md");
        std::fs::write(&report, "# Hang\n").unwrap();
        let file = dir.path().join("stall-20261202-153114-sample.txt");
        let stall = stall_with(Some(sample_at(&file, None)));
        // The hang reads the sample as still being taken, and says so.
        let (detail, stacks) = hang_parts(Some(&stall), "frame", None, true);
        assert!(stacks.is_empty());
        assert!(detail.contains("still being taken"), "{detail}");
        // The sample ends before the settling, with no report waiting for it,
        // so its own thread adds nothing.
        std::fs::write(&file, SAMPLE_FILE).unwrap();
        let sample = stall.sample.as_ref().unwrap();
        finish_sample(&sample.state, &file, main_of(&file));
        assert_eq!(std::fs::read_to_string(&report).unwrap(), "# Hang\n");
        // The settling goes by the hang's reading, not by the sample's state
        // now: the report said the stack would be added, so it is.
        after_written(Some(&stall), None, Some(&report), true, |_| ());
        let text = std::fs::read_to_string(&report).unwrap();
        assert_eq!(text.matches(FIRST_SAMPLE).count(), 1, "{text}");
        assert!(text.contains("879 start"), "{text}");
        assert!(sample_beside(&report, 1).exists());
    }

    #[test]
    fn a_hang_whose_first_sample_fails_between_its_reading_and_its_settling_adds_one_line() {
        let dir = tempfile::tempdir().unwrap();
        let report = dir.path().join("20261202-153127-hang.md");
        std::fs::write(&report, "# Hang\n").unwrap();
        let file = dir.path().join("stall-20261202-153114-sample.txt");
        let stall = stall_with(Some(sample_at(&file, None)));
        let (_detail, stacks) = hang_parts(Some(&stall), "frame", None, true);
        assert!(stacks.is_empty());
        let sample = stall.sample.as_ref().unwrap();
        finish_sample(&sample.state, &file, None);
        assert_eq!(std::fs::read_to_string(&report).unwrap(), "# Hang\n");
        after_written(Some(&stall), None, Some(&report), true, |_| ());
        let text = std::fs::read_to_string(&report).unwrap();
        assert_eq!(text.matches(FIRST_FAILED).count(), 1, "{text}");
        assert!(!sample_beside(&report, 1).exists());
    }

    #[test]
    fn a_hang_without_a_report_attaches_nothing_and_asks_for_no_second_sample() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("stall-20261202-153114-sample.txt");
        // Stall 9001 is in the slot, so an attach would show in the slot.
        let stall = Stall {
            id: 9001,
            ..stall_with(Some(sample_at(&file, None)))
        };
        *stall_slot() = Some(stall.clone());
        let mut asked = false;
        after_written(Some(&stall), None, None, true, |_| asked = true);
        assert!(!asked, "no second sample without a report");
        let kept = stall_slot().take().expect("stall 9001 is still there");
        assert_eq!(kept.report, None, "nothing attached");
        let sample = stall.sample.as_ref().unwrap();
        assert_eq!(lock_state(&sample.state).ended, None);
        assert_eq!(lock_state(&sample.state).report, None, "nothing settled");
    }

    #[test]
    fn a_failed_sample_names_its_file_only_when_the_file_is_there() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("stall-20261202-153114-sample.txt");
        assert_eq!(failed_text(&file), FIRST_FAILED);
        std::fs::write(&file, "Call graph:\n").unwrap();
        let text = failed_text(&file);
        assert!(text.starts_with(FIRST_FAILED));
        assert!(
            text.contains("Its file, `stall-20261202-153114-sample.txt`, is beside this report.")
        );
    }
}
