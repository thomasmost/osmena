//! What is left of a run that did not end cleanly: reading its run log
//! back, the system's crash file for its process, and the post-mortem
//! written from both, by the exit watcher or by the next start.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use osmena_core::diagnostics::JournalLine;

/// A run log, read back.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct RunLog {
    /// `<stamp>-<pid>`, from the first line.
    pub run: String,
    /// The second line: brand, build, engine, system, pid.
    pub header: String,
    /// The process id the header carries.
    pub pid: Option<u32>,
    /// The end mark is there.
    pub clean: bool,
    /// A start has written this run up already.
    pub noted: bool,
    /// The last line has no end: the process died in the write.
    pub cut_off: bool,
    /// Every recorded line, as written.
    pub lines: Vec<String>,
    /// The lines of source `incident`.
    pub incidents: Vec<String>,
    /// The last snapshot copied in: its time and its text.
    pub snapshot: Option<(String, String)>,
}

/// Reads a run log's text: its header, its end mark, its incidents, the
/// last snapshot copied in and every recorded line.
pub(crate) fn parse_run_log(text: &str) -> RunLog {
    let mut log = RunLog {
        cut_off: !text.is_empty() && !text.ends_with('\n'),
        ..RunLog::default()
    };
    let mut in_snapshot = false;
    for line in text.lines() {
        let Some(mark) = line.strip_prefix('#') else {
            in_snapshot = false;
            if line.split_whitespace().nth(1) == Some("incident") {
                log.incidents.push(line.to_string());
            }
            log.lines.push(line.to_string());
            continue;
        };
        let mark = mark.strip_prefix(' ').unwrap_or(mark);
        if in_snapshot && let Some(part) = mark.strip_prefix("  ") {
            if let Some((_, text)) = log.snapshot.as_mut() {
                if !text.is_empty() {
                    text.push('\n');
                }
                text.push_str(part);
            }
            continue;
        }
        in_snapshot = false;
        if let Some(run) = mark.strip_prefix("run ") {
            // The first part's first line names the run. The second
            // part's `# run <run> part 2` and its `# run log full` begin
            // the same way and must not rename it.
            if log.run.is_empty() {
                log.run = run.trim().to_string();
            }
        } else if let Some(at) = mark.strip_prefix("snapshot ") {
            log.snapshot = Some((at.trim().to_string(), String::new()));
            in_snapshot = true;
        } else if mark.trim() == "clean exit" {
            log.clean = true;
        } else if mark.starts_with("post-mortem") {
            log.noted = true;
        } else if mark.starts_with("brand ") {
            log.header = mark.to_string();
            log.pid = mark
                .rsplit('|')
                .next()
                .and_then(|last| last.trim().strip_prefix("pid "))
                .and_then(|pid| pid.trim().parse().ok());
        }
    }
    log
}

impl RunLog {
    /// The last `count` journal lines and the last `count` log lines.
    pub(crate) fn tail(&self, count: usize) -> (Vec<JournalLine>, Vec<JournalLine>) {
        let mut journal = Vec::new();
        let mut log = Vec::new();
        for line in &self.lines {
            let Some(parsed) = JournalLine::parse(line) else {
                continue;
            };
            if parsed.source == "log" {
                log.push(parsed);
            } else {
                journal.push(parsed);
            }
        }
        let last = |mut lines: Vec<JournalLine>| lines.split_off(lines.len().saturating_sub(count));
        (last(journal), last(log))
    }
}

/// The path of a run log's second part.
fn second_part(first: &Path) -> PathBuf {
    let stem = first.file_stem().unwrap_or_default().to_string_lossy();
    first.with_file_name(format!("{stem}-2.log"))
}

/// Read a run by its first part, its second part after it.
pub(crate) fn read_run_log(first: &Path) -> std::io::Result<RunLog> {
    let mut text = String::from_utf8_lossy(&std::fs::read(first)?).into_owned();
    if let Ok(more) = std::fs::read(second_part(first)) {
        text.push_str(&String::from_utf8_lossy(&more));
    }
    Ok(parse_run_log(&text))
}

/// The path of a run's last part: its second part when there is one.
fn last_part(first: &Path) -> PathBuf {
    let second = second_part(first);
    if second.exists() {
        second
    } else {
        first.to_path_buf()
    }
}

/// The most of a run's last part the cheap look reads. A run that ended
/// cleanly, or that a start has noted, has its mark in the last lines.
const TAIL_BYTES: u64 = 64 * 1024;

/// What a run's tail settles, so that the run is not read in full.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Settled {
    /// The end mark is there: the run ended cleanly.
    Clean,
    /// A start has written the run up already.
    Noted,
}

/// What the whole lines of `tail` settle, by the same marks
/// `parse_run_log` reads. Only a line that is one of them on its own
/// counts, so this never settles a run that the full reader would not.
pub(crate) fn settled_by(tail: &str) -> Option<Settled> {
    tail.lines().find_map(|line| {
        let mark = line.strip_prefix("# ")?;
        if mark == "clean exit" {
            Some(Settled::Clean)
        } else if mark.starts_with("post-mortem") {
            Some(Settled::Noted)
        } else {
            None
        }
    })
}

/// The whole lines of a run's last part that `bytes` hold, read from
/// `TAIL_BYTES` before its end. `starts_mid_part`: the bytes begin after
/// the part's first byte, so their first line may be a piece of a line.
pub(crate) fn tail_text(bytes: &[u8], starts_mid_part: bool) -> String {
    let text = String::from_utf8_lossy(bytes);
    if !starts_mid_part {
        return text.into_owned();
    }
    match text.find('\n') {
        Some(at) => text[at + 1..].to_string(),
        None => String::new(),
    }
}

/// The last `TAIL_BYTES` of the file at `path`, as whole lines.
fn read_tail(path: &Path) -> std::io::Result<String> {
    use std::io::{Read, Seek, SeekFrom};

    let mut file = std::fs::File::open(path)?;
    let start = file.metadata()?.len().saturating_sub(TAIL_BYTES);
    file.seek(SeekFrom::Start(start))?;
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes)?;
    Ok(tail_text(&bytes, start > 0))
}

/// What the tail of the run's last part settles; `None` when it settles
/// nothing, or cannot be read, and the run must be read in full.
pub(crate) fn settled_by_tail(first: &Path) -> Option<Settled> {
    read_tail(&last_part(first))
        .ok()
        .and_then(|tail| settled_by(&tail))
}

/// Whether `name` is a run log's first part: `run-<date>-<time>-<pid>.log`.
pub(crate) fn is_first_part(name: &str) -> bool {
    name.strip_prefix("run-")
        .and_then(|rest| rest.strip_suffix(".log"))
        .is_some_and(|stem| {
            let parts: Vec<&str> = stem.split('-').collect();
            parts.len() == 3
                && parts
                    .iter()
                    .all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
        })
}

/// The most frames of a crashed thread a post-mortem quotes.
const FRAMES: usize = 60;

/// What the system's crash file says of a process's end.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Crash {
    /// The process id the file names.
    pub pid: u32,
    /// The process's name, as the file gives it.
    pub process: String,
    /// The exception: its type, its signal and its subtype.
    pub exception: String,
    /// Which thread crashed, with its name when it has one.
    pub thread: String,
    /// The crashed thread's frames, innermost first, by image and symbol.
    pub frames: Vec<String>,
}

/// Read an `.ips` file: a line of JSON about the file, then a JSON
/// object about the process.
pub(crate) fn read_ips(text: &str) -> Option<Crash> {
    use serde_json::Value;

    let (_, body) = text.split_once('\n')?;
    let body: Value = serde_json::from_str(body).ok()?;
    let pid = u32::try_from(body.get("pid")?.as_u64()?).ok()?;
    let text_of = |value: &Value, key: &str| {
        value
            .get(key)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string()
    };
    let exception = body.get("exception").map_or_else(String::new, |e| {
        let mut said = text_of(e, "type");
        let signal = text_of(e, "signal");
        if !signal.is_empty() {
            said.push_str(&format!(" ({signal})"));
        }
        let subtype = text_of(e, "subtype");
        if !subtype.is_empty() {
            said.push_str(&format!(": {subtype}"));
        }
        said
    });
    let images: Vec<String> = body
        .get("usedImages")
        .and_then(Value::as_array)
        .map(|images| images.iter().map(|image| text_of(image, "name")).collect())
        .unwrap_or_default();
    let crashed = body
        .get("faultingThread")
        .and_then(Value::as_u64)
        .and_then(|index| {
            let thread = body
                .get("threads")?
                .as_array()?
                .get(usize::try_from(index).ok()?)?;
            Some((index, thread))
        });
    let (thread, frames) = match crashed {
        None => ("no thread named".to_string(), Vec::new()),
        Some((index, thread)) => {
            let name = ["name", "queue"]
                .iter()
                .map(|key| text_of(thread, key))
                .find(|name| !name.is_empty());
            let title = match name {
                Some(name) => format!("thread {index} ({name})"),
                None => format!("thread {index}"),
            };
            let frames = thread
                .get("frames")
                .and_then(Value::as_array)
                .map(|frames| {
                    frames
                        .iter()
                        .take(FRAMES)
                        .map(|frame| {
                            let image = frame
                                .get("imageIndex")
                                .and_then(Value::as_u64)
                                .and_then(|i| images.get(usize::try_from(i).ok()?))
                                .map_or("?", String::as_str);
                            let offset = frame
                                .get("imageOffset")
                                .and_then(Value::as_u64)
                                .unwrap_or(0);
                            match frame.get("symbol").and_then(Value::as_str) {
                                Some(symbol) => {
                                    let at = frame
                                        .get("symbolLocation")
                                        .and_then(Value::as_u64)
                                        .unwrap_or(0);
                                    format!("{symbol} + {at} ({image})")
                                }
                                None => format!("{image} + {offset}"),
                            }
                        })
                        .collect()
                })
                .unwrap_or_default();
            (title, frames)
        }
    };
    Some(Crash {
        pid,
        process: text_of(&body, "procName"),
        exception,
        thread,
        frames,
    })
}

/// The crash file under `dirs` for process `pid`: the newest, should
/// the system have used the number twice.
pub(crate) fn find_ips(dirs: &[PathBuf], pid: u32) -> Option<PathBuf> {
    let mut found: Vec<(std::time::SystemTime, PathBuf)> = Vec::new();
    for dir in dirs {
        let Ok(entries) = std::fs::read_dir(dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("ips") {
                continue;
            }
            let Ok(text) = std::fs::read_to_string(&path) else {
                continue;
            };
            if read_ips(&text).is_some_and(|crash| crash.pid == pid) {
                let written = entry
                    .metadata()
                    .and_then(|m| m.modified())
                    .unwrap_or(std::time::UNIX_EPOCH);
                found.push((written, path));
            }
        }
    }
    found.sort();
    found.pop().map(|(_, path)| path)
}

/// The most of a dead run's journal and of its log a post-mortem quotes.
const TAIL: usize = 200;

/// How long the watcher waits for the system's crash file, which the
/// system writes some seconds after the process is gone. A process that
/// was killed gets none, so this is also how long a kill's post-mortem
/// takes: well inside the half minute it is promised in.
const CRASH_FILE_PATIENCE_SECS: u32 = 10;

/// What became of a post-mortem.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Written {
    /// This call wrote it.
    Now(PathBuf),
    /// It was there: the watcher, or an earlier start, came first.
    Already(PathBuf),
    /// The run ended cleanly.
    NotNeeded,
}

/// `run-<…>-post-mortem.md`, beside the run log: named after the run, so
/// that the watcher and the next start cannot both write one.
pub(crate) fn post_mortem_path(first: &Path) -> PathBuf {
    let stem = first.file_stem().unwrap_or_default().to_string_lossy();
    first.with_file_name(format!("{stem}-post-mortem.md"))
}

/// The post-mortem's text: what the run was, the crashed thread when the
/// system wrote a crash file, the run's incidents, its journal and log
/// tails, and the last snapshot copied in.
pub(crate) fn compose(
    run: &RunLog,
    crash: Option<&Crash>,
    system_reports: &[PathBuf],
    crash_file: Option<&Path>,
) -> String {
    use osmena_core::diagnostics::{Incident, IncidentKind, Report, Stack, render};

    let pid = run
        .pid
        .map_or_else(|| "unknown".to_string(), |pid| pid.to_string());
    let mut detail = format!(
        "The run `{}` (pid {pid}) ended without a clean exit: its run log has no end mark.\n\n{}\n",
        run.run, run.header
    );
    match crash {
        Some(crash) => detail.push_str(&format!(
            "\nThe system wrote a crash file: {} in {}, {}.\n",
            crash.exception, crash.process, crash.thread
        )),
        None => detail.push_str(
            "\nNo crash file of the system's names this process: it was killed (a force quit, the system short of memory) or the file had not appeared when this was written.\n",
        ),
    }
    if run.incidents.is_empty() {
        detail.push_str("\nThe run recorded no incident.\n");
    } else {
        detail.push_str(
            "\nThe run's incidents, the last of them being what it was in when it ended:\n\n",
        );
        for line in &run.incidents {
            detail.push_str(&format!("- `{line}`\n"));
        }
    }
    if run.cut_off
        && let Some(last) = run.lines.last()
    {
        detail.push_str(&format!(
            "\nThe last line was cut off in the middle of its write: `{last}`\n"
        ));
    }
    let mut stacks = Vec::new();
    if let Some(crash) = crash {
        let file = crash_file.map_or_else(String::new, |path| format!(" ({})", path.display()));
        stacks.push(Stack {
            title: format!("The crashed thread, {}{file}", crash.thread),
            text: crash.frames.join("\n"),
        });
    }
    if let Some((at, text)) = &run.snapshot {
        stacks.push(Stack {
            title: format!("The last snapshot copied to the run log, at {at} ms"),
            text: text.clone(),
        });
    }
    let (journal, log) = run.tail(TAIL);
    let at = journal
        .last()
        .map_or(std::time::Duration::ZERO, |line| line.at);
    let incident = Incident {
        kind: IncidentKind::PostMortem,
        at_unix: super::unix_now(),
        uptime: at,
        summary: format!("the run {} ended without a clean exit", run.run),
        healed: false,
        report: None,
    };
    render(&Report {
        incident: &incident,
        detail: &detail,
        earlier: &[],
        snapshot: None,
        pointer_test: None,
        journal: &journal,
        log: &log,
        stacks: &stacks,
        system_reports,
    })
}

/// Write the post-mortem of the run whose first part is `first`, unless
/// the run ended cleanly or the file is there. `wait_for_crash_file`:
/// give the system time to write its crash file (the watcher does; a
/// later start need not).
pub(crate) fn write_post_mortem(
    first: &Path,
    report_dirs: &[PathBuf],
    wait_for_crash_file: bool,
) -> std::io::Result<Written> {
    use std::io::Write;

    let run = read_run_log(first)?;
    if run.clean {
        return Ok(Written::NotNeeded);
    }
    let path = post_mortem_path(first);
    if path.exists() {
        return Ok(Written::Already(path));
    }
    let crash_file = run.pid.and_then(|pid| {
        let mut found = find_ips(report_dirs, pid);
        let mut waited = 0;
        while found.is_none()
            && wait_for_crash_file
            && !report_dirs.is_empty()
            && waited < CRASH_FILE_PATIENCE_SECS
        {
            std::thread::sleep(std::time::Duration::from_secs(1));
            waited += 1;
            found = find_ips(report_dirs, pid);
        }
        found
    });
    let crash = crash_file
        .as_deref()
        .and_then(|path| std::fs::read_to_string(path).ok())
        .and_then(|text| read_ips(&text));
    let since = std::fs::metadata(first)
        .and_then(|m| m.created().or_else(|_| m.modified()))
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_secs());
    let system_reports =
        super::system::reports_in(report_dirs, &super::system::executable_name(), since);
    let text = compose(&run, crash.as_ref(), &system_reports, crash_file.as_deref());
    // Only one of the watcher and the next start gets to create it.
    match std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)
    {
        Ok(mut file) => {
            file.write_all(text.as_bytes())?;
            Ok(Written::Now(path))
        }
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => Ok(Written::Already(path)),
        Err(e) => Err(e),
    }
}

/// The dead runs under `dir` that no start has written up: each gets
/// its post-mortem (unless the watcher wrote it) and a mark in its run
/// log. Returns the post-mortems, written or found.
pub(crate) fn previous_runs_in(
    dir: &Path,
    report_dirs: &[PathBuf],
    alive: &dyn Fn(u32) -> bool,
) -> Vec<PathBuf> {
    use std::io::Write;

    let mut names: Vec<String> = std::fs::read_dir(dir)
        .map(|entries| {
            entries
                .flatten()
                .map(|entry| entry.file_name().to_string_lossy().into_owned())
                .filter(|name| is_first_part(name))
                .collect()
        })
        .unwrap_or_default();
    names.sort();
    let mut found = Vec::new();
    for name in names {
        let first = dir.join(name);
        // Most runs are settled by the end of their last part: only a run
        // that the tail does not settle is read in full.
        if settled_by_tail(&first).is_some() {
            continue;
        }
        let Ok(run) = read_run_log(&first) else {
            continue;
        };
        // A run still going (this one among them) is not a dead one.
        if run.clean || run.noted || run.pid.is_none_or(alive) {
            continue;
        }
        match write_post_mortem(&first, report_dirs, false) {
            Ok(Written::Now(path) | Written::Already(path)) => found.push(path),
            Ok(Written::NotNeeded) => continue,
            Err(e) => {
                log::warn!("cannot write the post-mortem of {}: {e}", first.display());
                continue;
            }
        }
        // So that the next start does not list it again.
        let last = last_part(&first);
        let noted = std::fs::OpenOptions::new()
            .append(true)
            .open(&last)
            .and_then(|mut file| file.write_all(b"\n# post-mortem noted\n"));
        if let Err(e) = noted {
            log::warn!("cannot mark {} as written up: {e}", last.display());
        }
    }
    found
}

/// At start, once the recorder runs: write up the runs that died and
/// list each as an incident of this run.
pub(crate) fn previous_runs(dir: &Path) {
    use osmena_core::diagnostics::IncidentKind;

    let report_dirs = super::system::report_dirs();
    for path in previous_runs_in(dir, &report_dirs, &crate::profiles::process_is_alive) {
        super::incident(
            IncidentKind::PostMortem,
            &format!(
                "an earlier run ended without a clean exit: {}",
                path.file_name().unwrap_or_default().to_string_lossy()
            ),
            false,
        );
    }
}

/// The flag that makes the browser's executable the exit watcher of the
/// run log named after it. Never one of the browser's own arguments:
/// `watch_if_asked` reads it before anything parses the command line.
const WATCHER_FLAG: &str = "--diagnostics-watcher";

/// What the browser writes to the watcher's pipe when it ends in order.
const CLEAN_WORD: &[u8] = b"clean\n";

/// The browser's `main` called `watch_if_asked`: so its executable knows
/// the watcher's role, and `run` may start one.
static CAN_WATCH: AtomicBool = AtomicBool::new(false);

/// The run log the command line asks the watcher to watch: the argument
/// after `--diagnostics-watcher` when it is the first argument.
fn watcher_argument(args: impl IntoIterator<Item = OsString>) -> Option<PathBuf> {
    let mut args = args.into_iter().skip(1);
    if args.next()? != WATCHER_FLAG {
        return None;
    }
    args.next().map(PathBuf::from)
}

/// The first line of a browser's `main`. `Some(code)` when this process
/// was started as the exit watcher and has finished: exit with it.
/// Calling it is also what lets `run` start a watcher.
pub fn watch_if_asked() -> Option<i32> {
    CAN_WATCH.store(true, Ordering::SeqCst);
    let log = watcher_argument(std::env::args_os())?;
    Some(watch(
        &log,
        std::io::stdin().lock(),
        &super::system::report_dirs(),
    ))
}

/// Whether the pipe's text ends with the clean word, as its last line.
fn ended_cleanly(said: &[u8]) -> bool {
    said == CLEAN_WORD || said.ends_with(b"\nclean\n")
}

/// The watcher's whole life: read the pipe until the browser's end of it
/// closes, and write the post-mortem unless the browser said `clean`.
fn watch(run_log: &Path, mut pipe: impl std::io::Read, report_dirs: &[PathBuf]) -> i32 {
    let mut said = Vec::new();
    // An error is the pipe breaking: the same as its end.
    let _ = pipe.read_to_end(&mut said);
    if ended_cleanly(&said) {
        return 0;
    }
    match write_post_mortem(run_log, report_dirs, true) {
        Ok(_) => 0,
        Err(_) => 1,
    }
}

/// The exit watcher of this run, and the pipe it reads.
pub(crate) struct Watcher {
    pipe: Option<std::process::ChildStdin>,
    // Never waited for: it outlives a browser that dies, which is its
    // purpose, and ends by itself when the pipe closes.
    _child: std::process::Child,
}

/// Start this executable as the exit watcher of `run_log`. Nothing when
/// the browser's `main` never called [`watch_if_asked`]: its executable
/// would then start as a second browser.
pub(crate) fn start_watcher(run_log: &Path) -> Option<Watcher> {
    use std::process::{Command, Stdio};

    if !CAN_WATCH.load(Ordering::SeqCst) {
        return None;
    }
    let exe = std::env::current_exe().ok()?;
    let mut command = Command::new(exe);
    command
        .arg(WATCHER_FLAG)
        .arg(run_log)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        use windows_sys::Win32::System::Threading::{CREATE_BREAKAWAY_FROM_JOB, CREATE_NO_WINDOW};
        // Outside the job object that ends this browser's children with
        // it (process.rs): the watcher must outlive the browser.
        command.creation_flags(CREATE_BREAKAWAY_FROM_JOB | CREATE_NO_WINDOW);
    }
    match command.spawn() {
        Ok(mut child) => Some(Watcher {
            pipe: child.stdin.take(),
            _child: child,
        }),
        Err(e) => {
            log::warn!("cannot start the exit watcher: {e}");
            None
        }
    }
}

impl Watcher {
    /// The browser ends in order: say so, and let the pipe go.
    pub(crate) fn clean(mut self) {
        use std::io::Write;
        if let Some(mut pipe) = self.pipe.take() {
            let _ = pipe.write_all(CLEAN_WORD);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CLEAN: &str = "\
# run 20261202-153127-64021
# brand Browser | build 97 | engine Engine 1 | system macOS 15.5 | pid 64021
0000123 shell     profile \"default\" opened
0004567 window:1  press Left (412, 388) -> page tab 7
0004570 log       DEBUG engine::host tab 7: focus = true
0031002 incident  stall 2.4 s in pump/engine.spin
# snapshot 0060000
#   uptime 60 s
#   window 1: focused
0061000 shell     quit
# clean exit
";

    #[test]
    fn a_clean_run_log_is_read_with_its_header_its_incidents_and_its_end_mark() {
        let log = parse_run_log(CLEAN);
        assert_eq!(log.run, "20261202-153127-64021");
        assert_eq!(log.pid, Some(64021));
        assert_eq!(
            log.header,
            "brand Browser | build 97 | engine Engine 1 | system macOS 15.5 | pid 64021"
        );
        assert!(log.clean);
        assert!(!log.noted);
        assert!(!log.cut_off);
        assert_eq!(
            log.incidents,
            ["0031002 incident  stall 2.4 s in pump/engine.spin"]
        );
        assert_eq!(log.lines.len(), 5);
        assert_eq!(
            log.snapshot,
            Some((
                "0060000".to_string(),
                "uptime 60 s\nwindow 1: focused".to_string()
            ))
        );
    }

    #[test]
    fn a_run_log_without_its_end_mark_is_a_run_that_died() {
        let text = CLEAN.strip_suffix("# clean exit\n").unwrap();
        let log = parse_run_log(text);
        assert!(!log.clean);
        assert_eq!(log.run, "20261202-153127-64021");
        assert_eq!(log.pid, Some(64021));
        assert_eq!(log.lines.len(), 5);
        assert_eq!(
            log.incidents,
            ["0031002 incident  stall 2.4 s in pump/engine.spin"]
        );
    }

    #[test]
    fn a_line_cut_off_in_the_middle_is_kept_and_said_to_be_cut() {
        let text = CLEAN
            .strip_suffix("0061000 shell     quit\n# clean exit\n")
            .unwrap();
        let text = format!("{text}0061000 she");
        let log = parse_run_log(&text);
        assert!(!log.clean);
        assert!(log.cut_off);
        assert_eq!(log.lines.last().unwrap(), "0061000 she");
    }

    #[test]
    fn a_run_log_that_was_written_up_says_so() {
        let text = format!(
            "{}# post-mortem noted\n",
            CLEAN.strip_suffix("# clean exit\n").unwrap()
        );
        let log = parse_run_log(&text);
        assert!(log.noted);
        assert!(!log.clean);
    }

    #[test]
    fn the_tail_is_the_last_lines_of_each_kind() {
        let mut text = String::from("# run 20261202-153127-64021\n");
        for n in 1..=500 {
            text.push_str(&format!("{:07} shell     journal {n}\n", n * 10));
            text.push_str(&format!("{:07} log       DEBUG line {n}\n", n * 10 + 5));
        }
        let log = parse_run_log(&text);
        let (journal, logs) = log.tail(100);
        assert_eq!(journal.len(), 100);
        assert_eq!(logs.len(), 100);
        assert_eq!(journal.last().unwrap().text, "journal 500");
        assert!(journal.iter().all(|line| line.source != "log"));
        assert_eq!(logs.last().unwrap().text, "DEBUG line 500");
    }

    #[test]
    fn a_second_part_is_read_after_the_first() {
        let dir = tempfile::tempdir().unwrap();
        let first = dir.path().join("run-20261202-153127-64021.log");
        std::fs::write(
            &first,
            "# run 20261202-153127-64021\n\
             # brand Browser | build 97 | engine Engine 1 | system macOS 15.5 | pid 64021\n\
             0000001 shell     one\n\
             0000002 shell     two\n",
        )
        .unwrap();
        std::fs::write(
            dir.path().join("run-20261202-153127-64021-2.log"),
            "# run 20261202-153127-64021 part 2\n\
             0000003 shell     three\n\
             0000004 shell     four\n\
             # run log full\n\
             # clean exit\n",
        )
        .unwrap();
        let log = read_run_log(&first).unwrap();
        assert_eq!(log.lines.len(), 4);
        assert!(log.clean);
        assert_eq!(log.pid, Some(64021));
        assert_eq!(log.run, "20261202-153127-64021");
    }

    #[test]
    fn a_full_second_part_without_its_end_mark_is_still_a_dead_run() {
        let dir = tempfile::tempdir().unwrap();
        let first = dir.path().join("run-20261202-153127-64021.log");
        std::fs::write(
            &first,
            "# run 20261202-153127-64021\n\
             # brand Browser | build 97 | engine Engine 1 | system macOS 15.5 | pid 64021\n\
             0000001 shell     one\n",
        )
        .unwrap();
        std::fs::write(
            dir.path().join("run-20261202-153127-64021-2.log"),
            "# run 20261202-153127-64021 part 2\n\
             0000002 shell     two\n\
             # run log full\n",
        )
        .unwrap();
        let log = read_run_log(&first).unwrap();
        assert!(!log.clean);
        assert_eq!(log.run, "20261202-153127-64021");
    }

    #[test]
    fn only_a_first_part_names_a_run() {
        assert!(is_first_part("run-20261202-153127-64021.log"));
        assert!(!is_first_part("run-20261202-153127-64021-2.log"));
        assert!(!is_first_part("run-20261202-153127-64021-post-mortem.md"));
        assert!(!is_first_part("20261202-153127-hang.md"));
        assert!(!is_first_part("README.md"));
    }

    #[test]
    fn text_that_is_not_a_run_log_reads_as_an_empty_dead_run() {
        let log = parse_run_log("");
        assert_eq!(log.pid, None);
        assert!(!log.clean);
        assert!(log.lines.is_empty());
    }

    const IPS: &str = include_str!("fixtures/Browser-2026-12-02-154011.ips");

    #[test]
    fn a_crash_file_gives_the_exception_and_the_crashed_threads_frames() {
        let crash = read_ips(IPS).expect("a crash file");
        assert_eq!(crash.pid, 64021);
        assert_eq!(crash.process, "Browser");
        assert_eq!(
            crash.exception,
            "EXC_BAD_ACCESS (SIGSEGV): KERN_INVALID_ADDRESS at 0x0000000000000010"
        );
        assert_eq!(crash.thread, "thread 1 (Worker)");
        assert_eq!(
            crash.frames,
            [
                "_platform_strlen + 4 (libsystem_kernel.dylib)",
                "engine::host::paint + 32 (Browser)",
                "Browser + 4096",
            ]
        );
    }

    #[test]
    fn a_crash_file_printed_over_many_lines_reads_the_same() {
        let (header, body) = IPS.split_once('\n').unwrap();
        let value: serde_json::Value = serde_json::from_str(body).unwrap();
        let printed = format!(
            "{header}\n{}\n",
            serde_json::to_string_pretty(&value).unwrap()
        );
        assert!(read_ips(&printed).is_some());
        assert_eq!(read_ips(&printed), read_ips(IPS));
    }

    #[test]
    fn a_file_that_is_not_a_crash_file_gives_nothing() {
        assert_eq!(read_ips(""), None);
        assert_eq!(read_ips("{}\n"), None);
        assert_eq!(read_ips("not json\n{}"), None);
        let no_thread = "{}\n{\"pid\":7,\"procName\":\"Browser\"}\n";
        let crash = read_ips(no_thread).expect("a crash file without a thread");
        assert_eq!(crash.thread, "no thread named");
        assert!(crash.frames.is_empty());
    }

    #[test]
    fn the_crash_file_of_a_pid_is_found_among_others() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("Browser-2026-12-02-154011.ips"), IPS).unwrap();
        let other = IPS.replace("\"pid\":64021", "\"pid\":7");
        std::fs::write(dir.path().join("Browser-2026-12-02-154012.ips"), other).unwrap();
        std::fs::write(dir.path().join("Browser_2026-12-02-154000_host.diag"), "x").unwrap();
        let dirs = [dir.path().to_path_buf()];
        assert_eq!(
            find_ips(&dirs, 64021),
            Some(dir.path().join("Browser-2026-12-02-154011.ips"))
        );
        assert_eq!(find_ips(&dirs, 99), None);
    }

    /// `CLEAN` for process `pid`, its first part padded with ordinary lines
    /// to about `megabytes` before the end mark, in `dir`.
    fn padded_clean_log(dir: &Path, pid: u32, megabytes: usize) -> PathBuf {
        let mut text = CLEAN
            .strip_suffix("# clean exit\n")
            .unwrap()
            .replace("64021", &pid.to_string());
        let filler = "0000100 log       DEBUG filler that holds the first part's size\n";
        while text.len() < megabytes * 1_000_000 {
            text.push_str(filler);
        }
        text.push_str("# clean exit\n");
        let path = dir.join(format!("run-20261202-153127-{pid}.log"));
        std::fs::write(&path, text).unwrap();
        path
    }

    #[test]
    fn a_clean_run_with_a_large_first_part_is_settled_by_the_end_of_its_tail() {
        let dir = tempfile::tempdir().unwrap();
        let path = padded_clean_log(dir.path(), GONE, 4);
        let tail = read_tail(&path).unwrap();
        assert!(tail.len() as u64 <= TAIL_BYTES, "{} bytes", tail.len());
        assert_eq!(settled_by(&tail), Some(Settled::Clean));
        assert_eq!(settled_by_tail(&path), Some(Settled::Clean));
    }

    #[test]
    fn a_clean_run_with_a_large_first_part_gets_no_post_mortem_and_no_mark() {
        let dir = tempfile::tempdir().unwrap();
        let path = padded_clean_log(dir.path(), GONE, 4);
        let before = std::fs::read_to_string(&path).unwrap();
        let alive = |_: u32| false;
        assert!(previous_runs_in(dir.path(), &[], &alive).is_empty());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), before);
        assert!(md_files(dir.path()).is_empty());
    }

    #[test]
    fn a_dead_run_is_not_settled_by_its_tail_and_gets_its_post_mortem() {
        let dir = tempfile::tempdir().unwrap();
        let path = dead_log(dir.path(), GONE);
        assert_eq!(settled_by_tail(&path), None);
        let alive = |_: u32| false;
        assert_eq!(
            previous_runs_in(dir.path(), &[], &alive),
            vec![
                dir.path()
                    .join(format!("run-20261202-153127-{GONE}-post-mortem.md"))
            ]
        );
    }

    #[test]
    fn a_run_a_start_has_noted_is_settled_as_noted_and_gets_nothing_more() {
        let dir = tempfile::tempdir().unwrap();
        let path = dead_log(dir.path(), GONE);
        let noted = std::fs::read_to_string(&path).unwrap() + "# post-mortem noted\n";
        std::fs::write(&path, &noted).unwrap();
        assert_eq!(settled_by(&noted), Some(Settled::Noted));
        let alive = |_: u32| false;
        assert!(previous_runs_in(dir.path(), &[], &alive).is_empty());
        assert!(md_files(dir.path()).is_empty());
    }

    #[test]
    fn a_clean_exit_inside_an_ordinary_line_settles_nothing() {
        assert_eq!(
            settled_by("0001234 log       something # clean exit\n"),
            None
        );
        assert_eq!(
            settled_by("0001234 log       something # post-mortem noted\n"),
            None
        );
    }

    #[test]
    fn a_tail_that_begins_mid_line_is_not_misread_as_a_mark() {
        // The cut landed inside `0000001 log xxx# clean exit`, leaving the
        // words of the mark as a line of their own: not a mark.
        assert_eq!(tail_text(b"# clean exit\n", true), "");
        assert_eq!(settled_by(&tail_text(b"# clean exit\n", true)), None);
        // Whole lines of the tail are kept, the first one cut or not.
        assert_eq!(tail_text(b"x\n# clean exit\n", true), "# clean exit\n");
        assert_eq!(tail_text(b"# clean exit\n", false), "# clean exit\n");
    }

    #[test]
    fn a_mark_in_the_second_part_settles_the_run_from_the_second_parts_tail() {
        let dir = tempfile::tempdir().unwrap();
        let first = dead_log(dir.path(), GONE);
        std::fs::write(
            dir.path().join(format!("run-20261202-153127-{GONE}-2.log")),
            format!("# run 20261202-153127-{GONE} part 2\n0000002 shell     two\n# clean exit\n"),
        )
        .unwrap();
        assert_eq!(settled_by_tail(&first), Some(Settled::Clean));
        let alive = |_: u32| false;
        assert!(previous_runs_in(dir.path(), &[], &alive).is_empty());
        assert!(md_files(dir.path()).is_empty());
    }

    #[test]
    fn the_tail_read_is_bounded_whatever_the_size_of_the_part() {
        let dir = tempfile::tempdir().unwrap();
        let path = padded_clean_log(dir.path(), GONE, 2);
        assert!(read_tail(&path).unwrap().len() as u64 <= TAIL_BYTES);
    }

    /// A process id no system gives a process: `process_is_alive` says no.
    const GONE: u32 = 99_999_999;

    /// `CLEAN` without its end mark, for process `pid`, in `dir`.
    fn dead_log(dir: &Path, pid: u32) -> PathBuf {
        let text = CLEAN
            .strip_suffix("# clean exit\n")
            .unwrap()
            .replace("64021", &pid.to_string());
        let path = dir.join(format!("run-20261202-153127-{pid}.log"));
        std::fs::write(&path, text).unwrap();
        path
    }

    /// `CLEAN` for process `pid`, in `dir`.
    fn clean_log(dir: &Path, pid: u32) -> PathBuf {
        let path = dir.join(format!("run-20261202-153127-{pid}.log"));
        std::fs::write(&path, CLEAN.replace("64021", &pid.to_string())).unwrap();
        path
    }

    /// Each of `parts` is found in `text` after the one before it.
    fn in_order(text: &str, parts: &[&str]) {
        let mut from = 0;
        for part in parts {
            match text[from..].find(part) {
                Some(at) => from += at + part.len(),
                None => panic!("`{part}` is missing, or out of order, in:\n{text}"),
            }
        }
    }

    fn md_files(dir: &Path) -> Vec<String> {
        std::fs::read_dir(dir)
            .unwrap()
            .filter_map(Result::ok)
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .filter(|name| name.ends_with(".md"))
            .collect()
    }

    #[test]
    fn a_post_mortem_has_the_runs_header_incidents_and_tail() {
        let run = parse_run_log(CLEAN.strip_suffix("# clean exit\n").unwrap());
        let text = compose(&run, None, &[], None);
        assert!(text.lines().next().unwrap().starts_with("# "));
        in_order(
            &text,
            &[
                "ended without a clean exit",
                "brand Browser | build 97 | engine Engine 1 | system macOS 15.5 | pid 64021",
                "No crash file",
                "stall 2.4 s in pump/engine.spin",
                "press Left (412, 388) -> page tab 7",
                "DEBUG engine::host tab 7: focus = true",
            ],
        );
        let log_at = text.find("DEBUG engine::host tab 7").unwrap();
        assert!(text[log_at..].contains("window 1: focused"));
    }

    #[test]
    fn a_post_mortem_quotes_the_crashed_thread_and_names_the_file() {
        let run = parse_run_log(CLEAN.strip_suffix("# clean exit\n").unwrap());
        let crash = read_ips(IPS).unwrap();
        let file = Path::new("/r/Browser-2026-12-02-154011.ips");
        let text = compose(&run, Some(&crash), &[], Some(file));
        for part in [
            "EXC_BAD_ACCESS (SIGSEGV)",
            "thread 1 (Worker)",
            "engine::host::paint + 32 (Browser)",
            "/r/Browser-2026-12-02-154011.ips",
        ] {
            assert!(text.contains(part), "missing `{part}` in:\n{text}");
        }
        assert!(!text.contains("No crash file"));
    }

    #[test]
    fn a_cut_off_last_line_is_quoted_as_cut() {
        let cut = format!(
            "{}0061000 she",
            CLEAN
                .strip_suffix("0061000 shell     quit\n# clean exit\n")
                .unwrap()
        );
        let run = parse_run_log(&cut);
        assert!(run.cut_off);
        let text = compose(&run, None, &[], None);
        assert!(text.contains("0061000 she"));
        assert!(text.contains("cut off"));
    }

    #[test]
    fn a_post_mortem_is_written_once_by_whoever_comes_first() {
        let dir = tempfile::tempdir().unwrap();
        let log = dead_log(dir.path(), GONE);
        let path = dir
            .path()
            .join(format!("run-20261202-153127-{GONE}-post-mortem.md"));
        assert_eq!(
            write_post_mortem(&log, &[], false).unwrap(),
            Written::Now(path.clone())
        );
        let before = std::fs::read(&path).unwrap();
        assert_eq!(
            write_post_mortem(&log, &[], false).unwrap(),
            Written::Already(path.clone())
        );
        assert_eq!(std::fs::read(&path).unwrap(), before);
    }

    #[test]
    fn a_clean_run_gets_no_post_mortem() {
        let dir = tempfile::tempdir().unwrap();
        let log = clean_log(dir.path(), GONE);
        assert_eq!(
            write_post_mortem(&log, &[], false).unwrap(),
            Written::NotNeeded
        );
        assert!(md_files(dir.path()).is_empty());
    }

    #[test]
    fn the_next_start_writes_up_a_dead_run_once_and_leaves_live_and_clean_ones() {
        let dir = tempfile::tempdir().unwrap();
        let dead = dead_log(dir.path(), GONE);
        clean_log(dir.path(), GONE - 1);
        dead_log(dir.path(), std::process::id());
        std::fs::write(dir.path().join("README.md"), "readme").unwrap();
        let alive = &crate::profiles::process_is_alive;
        assert_eq!(
            previous_runs_in(dir.path(), &[], alive),
            vec![
                dir.path()
                    .join(format!("run-20261202-153127-{GONE}-post-mortem.md"))
            ]
        );
        assert!(
            std::fs::read_to_string(&dead)
                .unwrap()
                .ends_with("# post-mortem noted\n")
        );
        assert!(previous_runs_in(dir.path(), &[], alive).is_empty());
        let mut md = md_files(dir.path());
        md.retain(|name| name != "README.md");
        md.sort();
        assert_eq!(md, [format!("run-20261202-153127-{GONE}-post-mortem.md")]);
    }

    #[test]
    fn the_next_start_notes_a_post_mortem_the_watcher_wrote_and_writes_no_second() {
        let dir = tempfile::tempdir().unwrap();
        let log = dead_log(dir.path(), GONE);
        let path = match write_post_mortem(&log, &[], false).unwrap() {
            Written::Now(path) => path,
            other => panic!("the watcher should have written it: {other:?}"),
        };
        let before = std::fs::read(&path).unwrap();
        let alive = &crate::profiles::process_is_alive;
        assert_eq!(previous_runs_in(dir.path(), &[], alive), vec![path.clone()]);
        assert_eq!(std::fs::read(&path).unwrap(), before);
        assert!(previous_runs_in(dir.path(), &[], alive).is_empty());
    }

    /// Waits at most `within` for `child`. One that does not end is killed
    /// and the test fails here, rather than hanging the run.
    fn wait_for_child(
        child: &mut std::process::Child,
        within: std::time::Duration,
    ) -> std::process::ExitStatus {
        let limit = std::time::Instant::now() + within;
        loop {
            match child.try_wait().unwrap() {
                Some(status) => return status,
                None if std::time::Instant::now() < limit => {
                    std::thread::sleep(std::time::Duration::from_millis(10));
                }
                None => {
                    let _ = child.kill();
                    let _ = child.wait();
                    panic!("the watcher child did not end within {within:?}");
                }
            }
        }
    }

    /// Not a test of its own: under `OSMENA_TEST_WATCHER_LOG` this process
    /// is the child of one of the two tests below and acts as the exit
    /// watcher. Run by its exact name; passes at once otherwise.
    #[test]
    fn acts_as_the_watcher_when_asked() {
        let Some(log) = std::env::var_os("OSMENA_TEST_WATCHER_LOG") else {
            return;
        };
        let code = watch(Path::new(&log), std::io::stdin().lock(), &[]);
        std::process::exit(code);
    }

    /// Start this test binary as the watcher of `log`; the pipe it reads.
    fn watcher_child(log: &Path) -> std::process::Child {
        std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "diagnostics::post_mortem::tests::acts_as_the_watcher_when_asked",
                "--nocapture",
                "--test-threads=1",
            ])
            .env("OSMENA_TEST_WATCHER_LOG", log)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .unwrap()
    }

    #[test]
    fn a_pipe_that_closes_without_the_word_is_a_death_and_gets_its_post_mortem() {
        use std::io::Write;
        let dir = tempfile::tempdir().unwrap();
        let log = dead_log(dir.path(), GONE);
        let mut child = watcher_child(&log);
        let mut pipe = child.stdin.take().unwrap();
        pipe.write_all(b"still here\n").unwrap();
        // The browser dies: its end of the pipe goes with it.
        drop(pipe);
        assert!(wait_for_child(&mut child, std::time::Duration::from_secs(10)).success());
        let text = std::fs::read_to_string(post_mortem_path(&log)).unwrap();
        assert!(text.contains("ended without a clean exit"));
        assert!(text.contains("stall 2.4 s in pump/engine.spin"));
    }

    #[test]
    fn a_pipe_that_closes_after_the_word_is_a_clean_exit_and_leaves_nothing() {
        use std::io::Write;
        let dir = tempfile::tempdir().unwrap();
        // The log has no end mark: the word alone must be enough.
        let log = dead_log(dir.path(), GONE);
        let mut child = watcher_child(&log);
        let mut pipe = child.stdin.take().unwrap();
        pipe.write_all(b"clean\n").unwrap();
        drop(pipe);
        assert!(wait_for_child(&mut child, std::time::Duration::from_secs(10)).success());
        assert!(!post_mortem_path(&log).exists());
    }

    #[test]
    fn the_word_must_be_the_last_thing_said() {
        assert!(ended_cleanly(b"clean\n"));
        assert!(ended_cleanly(b"x\nclean\n"));
        assert!(!ended_cleanly(b""));
        assert!(!ended_cleanly(b"clean"));
        assert!(!ended_cleanly(b"clean\nmore\n"));
        assert!(!ended_cleanly(b"unclean\n"));
    }

    #[test]
    fn a_run_log_with_its_end_mark_gets_no_post_mortem_whatever_the_pipe_said() {
        let dir = tempfile::tempdir().unwrap();
        let log = clean_log(dir.path(), GONE);
        assert_eq!(watch(&log, &b""[..], &[]), 0);
        assert!(md_files(dir.path()).is_empty());
    }

    #[test]
    fn the_watchers_flag_is_read_off_the_command_line_by_hand() {
        assert_eq!(
            watcher_argument(
                ["browser", "--diagnostics-watcher", "/d/run.log"].map(OsString::from)
            ),
            Some(PathBuf::from("/d/run.log"))
        );
        assert_eq!(watcher_argument(["browser"].map(OsString::from)), None);
        assert_eq!(
            watcher_argument(["browser", "--profile", "work"].map(OsString::from)),
            None
        );
        assert_eq!(
            watcher_argument(["browser", "--diagnostics-watcher"].map(OsString::from)),
            None
        );
        assert_eq!(
            watcher_argument(
                [
                    "browser",
                    "https://a.example/",
                    "--diagnostics-watcher",
                    "/d/run.log"
                ]
                .map(OsString::from)
            ),
            None
        );
    }

    #[test]
    fn no_watcher_is_started_unless_main_asked_for_one() {
        assert!(start_watcher(Path::new("/nonexistent/run.log")).is_none());
    }
}
