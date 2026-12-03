//! What the system is asked about this process: its threads' stacks and
//! the reports the system wrote of it. macOS; nothing elsewhere.

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// The longest part of a sample a report quotes.
const SAMPLE_LINES: usize = 200;

/// The main thread's stack out of `sample`'s output: from the thread's
/// line under "Call graph:" to the next thread's, without the indent.
pub(crate) fn main_thread_part(sample: &str) -> Option<String> {
    let mut lines = sample
        .lines()
        .skip_while(|line| !line.starts_with("Call graph:"))
        .skip(1);
    let is_thread = |line: &str| {
        line.strip_prefix("    ")
            .and_then(|rest| rest.split_whitespace().nth(1))
            .is_some_and(|word| word.starts_with("Thread_"))
    };
    let first = lines.find(|line| is_thread(line) && line.contains("com.apple.main-thread"))?;
    let mut part = vec![first.trim_start().to_string()];
    for line in lines {
        if line.trim().is_empty() || is_thread(line) {
            break;
        }
        if part.len() == SAMPLE_LINES {
            part.push("…".to_string());
            break;
        }
        part.push(line.strip_prefix("    ").unwrap_or(line).to_string());
    }
    Some(part.join("\n"))
}

/// The reports under `dirs` that the system wrote of the process named
/// `executable` at or after `since_unix`, oldest first.
pub(crate) fn reports_in(dirs: &[PathBuf], executable: &str, since_unix: u64) -> Vec<PathBuf> {
    let since = UNIX_EPOCH + Duration::from_secs(since_unix);
    let mut found: Vec<(SystemTime, PathBuf)> = Vec::new();
    for dir in dirs {
        let Ok(entries) = std::fs::read_dir(dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().into_owned();
            let kind = path
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or_default();
            if !name.starts_with(executable) || !matches!(kind, "ips" | "hang" | "diag" | "crash") {
                continue;
            }
            let Ok(written) = entry.metadata().and_then(|m| m.modified()) else {
                continue;
            };
            if written >= since {
                found.push((written, path));
            }
        }
    }
    found.sort();
    found.into_iter().map(|(_, path)| path).collect()
}

/// Where the system keeps its reports of this user's processes.
pub(crate) fn report_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if cfg!(target_os = "macos") {
        if let Some(home) = std::env::var_os("HOME") {
            dirs.push(PathBuf::from(home).join("Library/Logs/DiagnosticReports"));
        }
        dirs.push(PathBuf::from("/Library/Logs/DiagnosticReports"));
    }
    dirs
}

/// The system's reports of `executable` since `since_unix`.
pub(crate) fn system_reports(executable: &str, since_unix: u64) -> Vec<PathBuf> {
    reports_in(&report_dirs(), executable, since_unix)
}

/// This process's name as the system's reports begin with it.
pub(crate) fn executable_name() -> String {
    std::env::current_exe()
        .ok()
        .and_then(|path| {
            path.file_stem()
                .map(|stem| stem.to_string_lossy().into_owned())
        })
        .unwrap_or_default()
}

/// Every thread's stack of process `pid`, sampled for `seconds` and
/// written to `into`; the main thread's part is returned. Blocks for the
/// sampling and the symbol lookup after it, so never call it on the main
/// thread or on the watchdog's.
#[cfg(target_os = "macos")]
pub(crate) fn sample(pid: u32, seconds: u32, into: &Path) -> Option<String> {
    use std::process::{Command, Stdio};
    use std::time::Instant;

    let mut child = Command::new("/usr/bin/sample")
        .arg(pid.to_string())
        .arg(seconds.to_string())
        .arg("-file")
        .arg(into)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    // The sampling, then symbols for a large process: a generous limit.
    let limit = Instant::now() + Duration::from_secs(u64::from(seconds) + 30);
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if Instant::now() < limit => std::thread::sleep(Duration::from_millis(100)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
    main_thread_part(&std::fs::read_to_string(into).ok()?)
}

/// Elsewhere no sample is taken, so there is no stack to return.
#[cfg(not(target_os = "macos"))]
pub(crate) fn sample(_pid: u32, _seconds: u32, _into: &Path) -> Option<String> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "Analysis of sampling browser (pid 64021) every 1 millisecond
Process:         browser [64021]
Report Version:  7

Call graph:
    879 Thread_1   DispatchQueue_1: com.apple.main-thread  (serial)
      879 start  (in dyld) + 6076  [0x187526b98]
        879 run_app  (in browser) + 96  [0x100002000]
    879 Thread_2: worker
      879 worker_loop  (in browser) + 12  [0x100003000]

Total number in stack (recursive counted multiple, when >=5):
";

    #[test]
    fn the_main_threads_stack_is_cut_out_of_a_sample() {
        let part = main_thread_part(SAMPLE).expect("the main thread's stack");
        assert!(
            part.starts_with("879 Thread_1   DispatchQueue_1: com.apple.main-thread  (serial)"),
            "{part}"
        );
        assert!(
            part.contains("  879 run_app  (in browser) + 96  [0x100002000]"),
            "{part}"
        );
        assert!(!part.contains("Thread_2"), "{part}");
        assert!(!part.contains("worker_loop"), "{part}");
        assert!(!part.contains("Total number"), "{part}");
    }

    #[test]
    fn a_sample_with_no_call_graph_gives_nothing() {
        assert_eq!(main_thread_part("sample: no such process"), None);
    }

    #[test]
    fn a_long_stack_is_cut_at_the_limit() {
        let mut sample = String::from(
            "Call graph:\n    879 Thread_1   DispatchQueue_1: com.apple.main-thread  (serial)\n",
        );
        for i in 0..500 {
            sample.push_str(&format!("      1 frame_{i}  (in browser) + 1\n"));
        }
        sample.push('\n');
        let part = main_thread_part(&sample).expect("the main thread's stack");
        let lines: Vec<&str> = part.lines().collect();
        assert_eq!(lines.len(), SAMPLE_LINES + 1);
        assert_eq!(lines.last(), Some(&"…"));
    }

    #[test]
    fn the_systems_reports_are_listed_by_name_kind_and_time() {
        let dir = tempfile::tempdir().unwrap();
        let write = |name: &str| std::fs::write(dir.path().join(name), "x").unwrap();
        write("Browser-2026-12-02-154011.ips");
        write("Browser_2026-12-02-154000_host.hang");
        write("Other-2026-12-02-154011.ips");
        write("Browser-notes.txt");
        let missing = dir.path().join("no-such-directory");
        let dirs = [dir.path().to_path_buf(), missing];

        let mut found: Vec<String> = reports_in(&dirs, "Browser", 0)
            .iter()
            .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        found.sort();
        assert_eq!(
            found,
            [
                "Browser-2026-12-02-154011.ips",
                "Browser_2026-12-02-154000_host.hang"
            ]
        );

        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs();
        assert!(reports_in(&dirs, "Browser", now + 3600).is_empty());
    }

    #[cfg(target_os = "macos")]
    #[test]
    #[ignore = "runs the system's sample tool on this process: macOS, by hand"]
    fn this_process_can_be_sampled() {
        let dir = tempfile::tempdir().unwrap();
        let into = dir.path().join("sample.txt");
        let main = sample(std::process::id(), 1, &into);
        assert!(into.exists(), "sample wrote its file");
        // The test harness's main thread is waiting for this test.
        let main = main.expect("the main thread's part");
        assert!(main.contains("com.apple.main-thread"), "{main}");
    }
}
