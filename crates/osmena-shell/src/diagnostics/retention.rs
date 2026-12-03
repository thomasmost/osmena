//! What stays in the diagnostics directory and what a start removes.

use std::path::Path;

/// Runs whose logs are kept, the new one among them.
pub(crate) const RUNS_KEPT: usize = 5;
/// Reports kept, post-mortems among them.
pub(crate) const REPORTS_KEPT: usize = 50;

/// The time a file's name carries, as it sorts: the stamp at its start,
/// or after `run-` or `stall-`. `None` for a name that is not ours.
fn stamp_of(name: &str) -> Option<&str> {
    let rest = name
        .strip_prefix("run-")
        .or_else(|| name.strip_prefix("stall-"))
        .unwrap_or(name);
    // "YYYYMMDD-HHMMSS": fifteen characters, digits around one hyphen.
    let stamp = rest.get(..15)?;
    let ok = stamp
        .char_indices()
        .all(|(i, c)| if i == 8 { c == '-' } else { c.is_ascii_digit() });
    ok.then_some(stamp)
}

/// The run a run log's name belongs to: "run-<stamp>-<pid>".
fn run_of(name: &str) -> Option<&str> {
    let stem = name.strip_suffix(".log")?;
    stamp_of(stem)?;
    Some(stem.strip_suffix("-2").unwrap_or(stem))
}

/// Of the names in the directory, the ones to remove: the logs of every
/// run beyond the newest `RUNS_KEPT`, every report beyond the newest
/// `REPORTS_KEPT`, and every sample whose report is not kept (a stall's
/// sample goes when it is older than the oldest report kept, once fifty
/// are). Names that are not ours are never touched.
pub(crate) fn to_remove(names: &[String]) -> Vec<String> {
    let mut runs: Vec<&str> = names.iter().filter_map(|n| run_of(n)).collect();
    runs.sort_unstable();
    runs.dedup();
    let dropped_runs: Vec<&str> = runs.iter().rev().skip(RUNS_KEPT).copied().collect();

    let mut reports: Vec<&String> = names
        .iter()
        .filter(|n| n.ends_with(".md") && n.as_str() != "README.md" && stamp_of(n).is_some())
        .collect();
    reports.sort_unstable_by_key(|n| std::cmp::Reverse(stamp_of(n).map(str::to_string)));
    let kept: Vec<&String> = reports.iter().take(REPORTS_KEPT).copied().collect();
    let oldest_kept = (reports.len() > REPORTS_KEPT)
        .then(|| kept.last().and_then(|n| stamp_of(n)))
        .flatten();

    let mut out = Vec::new();
    for name in names {
        let remove = if let Some(run) = run_of(name) {
            dropped_runs.contains(&run)
        } else if name.ends_with(".md") {
            name != "README.md" && stamp_of(name).is_some() && !kept.contains(&name)
        } else if name.ends_with(".txt") && stamp_of(name).is_some() {
            if name.starts_with("stall-") {
                oldest_kept.is_some_and(|oldest| stamp_of(name).is_some_and(|s| s < oldest))
            } else {
                // "<report stem>-sample-<n>.txt": goes with its report.
                !kept
                    .iter()
                    .any(|report| name.starts_with(report.trim_end_matches(".md")))
            }
        } else {
            false
        };
        if remove {
            out.push(name.clone());
        }
    }
    out
}

/// Make `dir` ready for a run: the directory itself, and the README
/// when it is missing. Removes nothing.
pub(crate) fn prepare(dir: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    let readme = dir.join("README.md");
    if !readme.exists() {
        std::fs::write(readme, osmena_core::diagnostics::README_TEXT)?;
    }
    Ok(())
}

/// Remove from `dir` what `to_remove` says. Errors removing a file are
/// ignored (a file another browser of this brand still has open, on
/// Windows).
pub(crate) fn prune(dir: &Path) -> std::io::Result<()> {
    let names: Vec<String> = std::fs::read_dir(dir)?
        .filter_map(Result::ok)
        .filter_map(|entry| entry.file_name().into_string().ok())
        .collect();
    for name in to_remove(&names) {
        let _ = std::fs::remove_file(dir.join(name));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    fn sorted(mut list: Vec<String>) -> Vec<String> {
        list.sort();
        list
    }

    /// A stamp for the `n`th of a series of reports: a day and an hour apart.
    fn stamp(n: usize) -> String {
        format!("202612{:02}-{:02}0000", 1 + n / 24, n % 24)
    }

    fn reports_dir(count: usize) -> Vec<String> {
        (0..count)
            .map(|n| format!("{}-panic.md", stamp(n)))
            .collect()
    }

    #[test]
    fn the_logs_of_the_newest_five_runs_are_kept() {
        let mut list = Vec::new();
        for day in 1..=7 {
            list.push(format!("run-202612{day:02}-120000-100.log"));
        }
        list.push("run-20261202-120000-100-2.log".to_string());
        let removed = sorted(to_remove(&list));
        assert_eq!(
            removed,
            sorted(vec![
                "run-20261201-120000-100.log".to_string(),
                "run-20261202-120000-100.log".to_string(),
                "run-20261202-120000-100-2.log".to_string(),
            ])
        );
    }

    #[test]
    fn the_newest_fifty_reports_are_kept_with_their_samples() {
        let mut list = reports_dir(52);
        let oldest = stamp(0);
        let newest = stamp(51);
        list.push(format!("{oldest}-panic-sample-1.txt"));
        list.push(format!("{newest}-panic-sample-1.txt"));
        let removed = sorted(to_remove(&list));
        assert_eq!(
            removed,
            sorted(vec![
                format!("{}-panic.md", stamp(0)),
                format!("{}-panic.md", stamp(1)),
                format!("{oldest}-panic-sample-1.txt"),
            ])
        );
    }

    #[test]
    fn a_post_mortem_counts_among_the_reports() {
        let mut list = reports_dir(50);
        list.push("run-20261130-000000-9-post-mortem.md".to_string());
        assert_eq!(
            to_remove(&list),
            vec!["run-20261130-000000-9-post-mortem.md".to_string()]
        );

        let mut list = reports_dir(50);
        list.push("run-20261203-000000-9-post-mortem.md".to_string());
        assert_eq!(to_remove(&list), vec![format!("{}-panic.md", stamp(0))]);
    }

    #[test]
    fn a_stalls_sample_goes_when_it_is_older_than_every_report_kept() {
        let mut list = reports_dir(51);
        list.push(format!("stall-{}-sample.txt", stamp(0)));
        list.push(format!("stall-{}-sample.txt", stamp(50)));
        let removed = sorted(to_remove(&list));
        assert_eq!(
            removed,
            sorted(vec![
                format!("{}-panic.md", stamp(0)),
                format!("stall-{}-sample.txt", stamp(0)),
            ])
        );

        let mut few = reports_dir(3);
        few.push(format!("stall-{}-sample.txt", stamp(0)));
        assert!(to_remove(&few).is_empty());
    }

    #[test]
    fn what_is_not_ours_is_left_alone() {
        let mut list = reports_dir(52);
        list.extend(names(&[
            "README.md",
            "notes.txt",
            "run.log",
            "something.md",
            "2026-panic.md",
        ]));
        let removed = to_remove(&list);
        for kept in [
            "README.md",
            "notes.txt",
            "run.log",
            "something.md",
            "2026-panic.md",
        ] {
            assert!(!removed.iter().any(|n| n == kept), "{kept} was removed");
        }
        assert_eq!(removed.len(), 2, "only the two oldest reports go");
    }

    #[test]
    fn preparing_a_directory_writes_the_readme_once_and_removes_nothing() {
        let dir = tempfile::tempdir().unwrap();
        for day in 1..=7 {
            std::fs::write(
                dir.path()
                    .join(format!("run-202612{day:02}-120000-100.log")),
                "",
            )
            .unwrap();
        }
        prepare(dir.path()).unwrap();
        let readme = dir.path().join("README.md");
        assert_eq!(
            std::fs::read_to_string(&readme).unwrap(),
            osmena_core::diagnostics::README_TEXT
        );
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 8);

        std::fs::write(&readme, "mine").unwrap();
        prepare(dir.path()).unwrap();
        assert_eq!(std::fs::read_to_string(&readme).unwrap(), "mine");
    }

    #[test]
    fn pruning_a_directory_removes_the_old_runs_and_leaves_the_readme() {
        let dir = tempfile::tempdir().unwrap();
        for day in 1..=7 {
            std::fs::write(
                dir.path()
                    .join(format!("run-202612{day:02}-120000-100.log")),
                "",
            )
            .unwrap();
        }
        std::fs::write(dir.path().join("README.md"), "mine").unwrap();
        prune(dir.path()).unwrap();
        let mut left: Vec<String> = std::fs::read_dir(dir.path())
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        left.sort();
        assert_eq!(
            left,
            vec![
                "README.md".to_string(),
                "run-20261203-120000-100.log".to_string(),
                "run-20261204-120000-100.log".to_string(),
                "run-20261205-120000-100.log".to_string(),
                "run-20261206-120000-100.log".to_string(),
                "run-20261207-120000-100.log".to_string(),
            ]
        );
    }
}
