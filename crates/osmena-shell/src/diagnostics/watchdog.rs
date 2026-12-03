//! The watchdog: a thread that posts a beat to the event loop once a
//! second and judges how far the main thread has answered.
//!
//! The judging is [`Judge`], which knows no thread and no clock: it is
//! given the time, the beats sent and answered, and whether the main
//! thread is blocked on purpose.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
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
    Fine,
    /// A beat has gone unanswered for [`STALL`].
    StallBegan,
    /// The stall has lasted [`HANG`].
    Hang,
    /// The main thread is answering again, or is blocked on purpose.
    Recovered {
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

/// A stall that has begun and not yet been written up.
struct Stall {
    began: Instant,
    phase: &'static str,
    /// The sample taken when it began, once it has finished.
    sample: Option<PathBuf>,
    /// The hang report, once the stall became one.
    report: Option<PathBuf>,
}

/// The beats sent to the event loop.
static SENT: AtomicU64 = AtomicU64::new(0);
/// The last beat the main thread answered.
static ANSWERED: AtomicU64 = AtomicU64::new(0);
static STARTED: AtomicBool = AtomicBool::new(false);
static STALL_NOW: Mutex<Option<Stall>> = Mutex::new(None);

fn stall_slot() -> MutexGuard<'static, Option<Stall>> {
    STALL_NOW.lock().unwrap_or_else(PoisonError::into_inner)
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
    loop {
        std::thread::sleep(TICK);
        let now = Instant::now();
        let sent = SENT.load(Ordering::SeqCst);
        let answered = ANSWERED.load(Ordering::SeqCst);
        match judge.tick(now, sent, answered, super::is_modal()) {
            Verdict::Fine => {}
            Verdict::StallBegan => stall_began(now, &mut sampled),
            Verdict::Hang => hang(),
            Verdict::Recovered { stalled } => {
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
    }
}

fn stall_began(now: Instant, sampled: &mut Option<Instant>) {
    *stall_slot() = Some(Stall {
        began: now.checked_sub(STALL).unwrap_or(now),
        phase: super::phase(),
        sample: None,
        report: None,
    });
    let Some(dir) = super::dir() else { return };
    if !cfg!(target_os = "macos") || !sample_due(*sampled, now) {
        return;
    }
    *sampled = Some(now);
    let into = dir.join(format!(
        "stall-{}-sample.txt",
        osmena_core::diagnostics::stamp(unix_now())
    ));
    spawn_sample(into, |into, main| {
        let report = {
            let mut slot = stall_slot();
            let Some(stall) = slot.as_mut() else { return };
            stall.sample = Some(into.to_path_buf());
            stall.report.clone()
        };
        // The stall became a hang while the sample was being made: the
        // report is on disk already, so its first sample is added to it.
        if let Some(report) = report {
            keep_first_sample(into, &report);
            if let Some(main) = main {
                append_stack(&report, FIRST_SAMPLE, &main);
            }
        }
    });
}

/// The title of a hang report's first stack.
const FIRST_SAMPLE: &str = "The main thread two seconds into the stall (sample 1)";

/// What a hang report says beyond its summary. `samples`: this system
/// can give the threads' stacks.
fn hang_detail(began_in: &str, now_in: &str, samples: bool) -> String {
    let mut detail = format!(
        "The main thread has answered no beat for {} s. It was in the phase `{began_in}` when the stall began and is in `{now_in}` now. The snapshot below is the last one it published before it stopped.",
        HANG.as_secs()
    );
    detail.push_str(if samples {
        " Every thread's stack is in two files beside this report, named after it: `-sample-1.txt`, taken two seconds into the stall (missing when a sample had been taken within the minute before), and `-sample-2.txt`, taken at the hang. The main thread's part of each is under Stacks; one that had not finished when this was written is added at the end."
    } else {
        " This system has no tool for the threads' stacks: the phase is all there is."
    });
    detail
}

/// Copy the stall's sample to `<report>-sample-1.txt`, so that a hang
/// report's files are all named after it. The stall's own file stays.
fn keep_first_sample(stall_sample: &Path, report: &Path) -> Option<PathBuf> {
    let first = sample_beside(report, 1);
    std::fs::copy(stall_sample, &first).ok().map(|_| first)
}

fn hang() {
    let now_in = super::phase();
    let (began_in, sample) = match stall_slot().as_ref() {
        Some(stall) => (stall.phase, stall.sample.clone()),
        None => (now_in, None),
    };
    // The stall's sample, when it has finished; when it has not, its
    // thread adds it to the report (see `stall_began`).
    let mut stacks = Vec::new();
    if let Some(main) = sample
        .as_deref()
        .and_then(|path| std::fs::read_to_string(path).ok())
        .as_deref()
        .and_then(system::main_thread_part)
    {
        stacks.push(Stack {
            title: FIRST_SAMPLE.to_string(),
            text: main,
        });
    }
    let report = super::report(
        IncidentKind::Hang,
        &format!(
            "hang: no beat answered for {} s in {now_in}",
            HANG.as_secs()
        ),
        ReportParts {
            detail: hang_detail(began_in, now_in, cfg!(target_os = "macos")),
            snapshot: super::last_snapshot(),
            pointer_test: None,
            stacks,
            healed: false,
            forced: false,
        },
    );
    let Some(report) = report else { return };
    // Set before the copy, under the lock the sample's thread takes: a
    // sample that finishes from here on finds the report and copies itself.
    let finished = {
        let mut slot = stall_slot();
        match slot.as_mut() {
            Some(stall) => {
                stall.report = Some(report.clone());
                stall.sample.clone()
            }
            None => sample.clone(),
        }
    };
    if let Some(stall_sample) = &finished {
        keep_first_sample(stall_sample, &report);
        // It finished while the report was being written: quoted now.
        if sample.is_none()
            && let Some(main) = std::fs::read_to_string(stall_sample)
                .ok()
                .as_deref()
                .and_then(system::main_thread_part)
        {
            append_stack(&report, FIRST_SAMPLE, &main);
        }
    }
    if cfg!(target_os = "macos") {
        let into = sample_beside(&report, 2);
        spawn_sample(into, move |_into, main| {
            if let Some(main) = main {
                append_stack(&report, "The main thread at the hang (sample 2)", &main);
            }
        });
    }
}

/// A stall that ended: an incident, or the end of a hang already reported.
fn record(stall: &Stall, stalled: Duration) {
    if stall.report.is_some() {
        super::journal(
            "shell",
            format!("the hang ended after {:.1} s", stalled.as_secs_f64()),
        );
    } else {
        super::incident(
            IncidentKind::Stall,
            &stall_summary(stalled, stall.phase, stall.sample.as_deref()),
            false,
        );
    }
}

fn stall_summary(stalled: Duration, phase: &str, sample: Option<&Path>) -> String {
    let mut text = format!("stall {:.1} s in {phase}", stalled.as_secs_f64());
    if let Some(sample) = sample {
        text.push_str(&format!(", sample {}", file_name(sample)));
    }
    text
}

fn sample_due(last: Option<Instant>, now: Instant) -> bool {
    last.is_none_or(|last| now.duration_since(last) >= Duration::from_secs(60))
}

/// Sample this process for two seconds on a thread of its own (the
/// watchdog must go on ticking) and hand `then` the file and the main
/// thread's part.
fn spawn_sample(into: PathBuf, then: impl FnOnce(&Path, Option<String>) + Send + 'static) {
    let spawned = std::thread::Builder::new()
        .name("DiagnosticsSample".to_string())
        .spawn(move || {
            let main = system::sample(std::process::id(), 2, &into);
            then(&into, main);
        });
    if let Err(e) = spawned {
        log::warn!("cannot sample this process: {e}");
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
                Some(Path::new("/d/stall-20261202-153127-sample.txt"))
            ),
            "stall 9.0 s in frame, sample stall-20261202-153127-sample.txt"
        );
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
        let mac = hang_detail("pump/engine.spin", "pump/engine.spin", true);
        assert!(mac.contains("no beat for 15 s"));
        assert!(mac.contains("`pump/engine.spin`"));
        assert!(mac.contains("-sample-1.txt") && mac.contains("-sample-2.txt"));
        let other = hang_detail("frame", "idle", false);
        assert!(other.contains("`frame`") && other.contains("`idle`"));
        assert!(!other.contains("-sample-"));
    }
}
