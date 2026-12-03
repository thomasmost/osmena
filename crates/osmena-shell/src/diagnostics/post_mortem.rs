//! What is left of a run that did not end cleanly: reading its run log
//! back, the system's crash file for its process, and the post-mortem
//! written from both, by the exit watcher or by the next start.

use std::path::{Path, PathBuf};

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
}
