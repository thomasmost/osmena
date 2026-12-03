//! The run log: the durable file of one run. A header, then every
//! recorded line in one `write` each, with no buffer between the
//! recorder and the kernel: what the kernel has, a dead process cannot
//! take back. Its shape is read back by the exit watcher and by the next
//! start (`post_mortem.rs`), so it is fixed:
//!
//! ```text
//! # run 20261202-153127-64021
//! # brand <name> | build 97 | engine <name> <version> | system macos 15.5 aarch64 | pid 64021
//! 0000123 shell     profile "default" opened
//! # clean exit
//! ```

use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use osmena_core::diagnostics::run_log_name;

use super::RunHeader;

/// How large one part of a run log may grow. There are at most two.
pub(crate) const PART_CAP: u64 = 16 * 1024 * 1024;
/// The last line of a run that ended on purpose.
pub(crate) const END_MARK: &str = "# clean exit";
/// The last line of a second part that reached its cap.
pub(crate) const FULL_MARK: &str = "# run log full";

impl RunHeader {
    /// The run's name: "<stamp>-<pid>", as in the file's name.
    pub(crate) fn run(&self) -> String {
        run_log_name(self.start_unix, self.pid)
            .trim_start_matches("run-")
            .trim_end_matches(".log")
            .to_string()
    }

    fn lines(&self) -> String {
        format!(
            "# run {}\n# brand {} | build {} | engine {} | system {} | pid {}\n",
            self.run(),
            self.brand,
            self.build,
            self.engine,
            self.system,
            self.pid
        )
    }
}

/// One run's log file, written line by line; past its cap it continues in a
/// second part, and past that part's cap it stops (with a last line saying so).
pub(crate) struct RunLog {
    dir: PathBuf,
    header: RunHeader,
    /// The part being written.
    file: File,
    /// A handle on the same part, shared with the recorder for the panic
    /// hook. Its slot is empty when no copy could be taken, and it is
    /// emptied, not left pointing at a part, when the log stops writing.
    spare: Arc<Mutex<Option<File>>>,
    written: u64,
    part: u8,
    cap: u64,
    full: bool,
}

fn open_new(path: &Path) -> std::io::Result<File> {
    // Appending, so that the panic hook's second handle on the file
    // (`second_handle`) never writes over a line of ours.
    OpenOptions::new().create_new(true).append(true).open(path)
}

impl RunLog {
    /// Make the run's file in `dir` and write its header. Fails only when
    /// the file cannot be made or written. A spare handle that cannot be
    /// taken leaves the spare empty: the log itself is unaffected, and
    /// the bare reports lose only their line in the run log.
    pub(crate) fn create(dir: &Path, header: &RunHeader, cap: u64) -> std::io::Result<RunLog> {
        let path = dir.join(run_log_name(header.start_unix, header.pid));
        let mut file = open_new(&path)?;
        let head = header.lines();
        file.write_all(head.as_bytes())?;
        let spare = Arc::new(Mutex::new(file.try_clone().ok()));
        Ok(RunLog {
            dir: dir.to_path_buf(),
            header: header.clone(),
            file,
            spare,
            written: head.len() as u64,
            part: 1,
            cap,
            full: false,
        })
    }

    /// The first part's path: the run's name for the watcher and the
    /// post-mortem.
    pub(crate) fn path(&self) -> PathBuf {
        self.dir
            .join(run_log_name(self.header.start_unix, self.header.pid))
    }

    fn second_path(&self) -> PathBuf {
        self.dir.join(format!("run-{}-2.log", self.header.run()))
    }

    /// The shared handle on the part being written, for the one writer that
    /// cannot wait for the recorder's lock (the panic hook). It follows the
    /// log to its second part. Its slot is `None` when there is no handle to
    /// write through: the hook then writes its report and skips the run log's
    /// line, rather than write past a part's cap.
    pub(crate) fn spare(&self) -> Arc<Mutex<Option<File>>> {
        self.spare.clone()
    }

    /// Point the spare at `file`, the part now being written. When no copy
    /// can be taken the slot is emptied rather than left on the old part,
    /// because a line written through the old part would land past its cap.
    /// The spare's lock is held for the swap alone; the hook only ever
    /// `try_lock`s it.
    fn replace_spare(&self, file: &File) {
        let copy = file.try_clone().ok();
        *self.spare.lock().unwrap_or_else(PoisonError::into_inner) = copy;
    }

    /// Empty the spare: the log writes nothing more, so nothing may write
    /// through the spare either.
    fn empty_spare(&self) {
        *self.spare.lock().unwrap_or_else(PoisonError::into_inner) = None;
    }

    /// Write `text` as one line, in one `write`. A line break inside it
    /// is written as `\n`, so a line stays a line for the reader. Past
    /// the cap the log goes on in a second part; past the second part's
    /// cap nothing more is written.
    pub(crate) fn line(&mut self, text: &str) {
        if self.full {
            return;
        }
        let mut bytes = text.replace('\r', "").replace('\n', "\\n");
        bytes.push('\n');
        if self.written + bytes.len() as u64 > self.cap {
            if self.part == 1 {
                let head = format!("# run {} part 2\n", self.header.run());
                let opened = open_new(&self.second_path()).and_then(|mut file| {
                    file.write_all(head.as_bytes())?;
                    Ok(file)
                });
                match opened {
                    Ok(file) => {
                        self.replace_spare(&file);
                        self.file = file;
                        self.part = 2;
                        self.written = head.len() as u64;
                    }
                    Err(_) => {
                        self.full = true;
                        self.empty_spare();
                        return;
                    }
                }
            } else {
                let _ = self.file.write_all(format!("{FULL_MARK}\n").as_bytes());
                self.full = true;
                self.empty_spare();
                return;
            }
        }
        if self.file.write_all(bytes.as_bytes()).is_ok() {
            self.written += bytes.len() as u64;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use osmena_core::diagnostics::{run_log_name, stamp};

    fn header() -> RunHeader {
        RunHeader {
            brand: "Test".into(),
            build: "local".into(),
            engine: "Engine 1".into(),
            system: "test".into(),
            pid: 4242,
            start_unix: 1_796_225_487,
        }
    }

    fn read(path: &Path) -> String {
        std::fs::read_to_string(path).unwrap()
    }

    fn stamp_of_header() -> String {
        stamp(header().start_unix)
    }

    #[test]
    fn the_header_names_the_run_and_what_ran_it() {
        let dir = tempfile::tempdir().unwrap();
        let log = RunLog::create(dir.path(), &header(), PART_CAP).unwrap();
        let path = dir.path().join(run_log_name(header().start_unix, 4242));
        assert!(path.exists());
        assert_eq!(log.path(), path);
        let text = read(&path);
        let mut lines = text.lines();
        assert_eq!(
            lines.next().unwrap(),
            format!("# run {}-4242", stamp_of_header())
        );
        assert_eq!(
            lines.next().unwrap(),
            "# brand Test | build local | engine Engine 1 | system test | pid 4242"
        );
    }

    #[test]
    fn a_line_is_on_disk_when_the_call_returns() {
        let dir = tempfile::tempdir().unwrap();
        let mut log = RunLog::create(dir.path(), &header(), PART_CAP).unwrap();
        log.line("0000001 shell     hello");
        let text = read(&log.path());
        assert!(text.ends_with("0000001 shell     hello\n"));
    }

    #[test]
    fn a_line_break_in_a_line_is_written_as_text() {
        let dir = tempfile::tempdir().unwrap();
        let mut log = RunLog::create(dir.path(), &header(), PART_CAP).unwrap();
        let before = read(&log.path()).lines().count();
        log.line("a\nb\r\nc");
        let text = read(&log.path());
        assert!(text.ends_with("a\\nb\\nc\n"));
        assert_eq!(text.lines().count(), before + 1);
    }

    #[test]
    fn past_the_cap_the_log_goes_on_in_a_second_part() {
        let dir = tempfile::tempdir().unwrap();
        let mut log = RunLog::create(dir.path(), &header(), 200).unwrap();
        // Two parts of 200 bytes hold six of these lines (the header takes
        // 97 bytes of the first, the second part's own header 34 of its).
        let lines: Vec<String> = (0..6).map(|n| format!("{n:0>39}x")).collect();
        assert_eq!(lines[0].len(), 40);
        for text in &lines {
            log.line(text);
        }
        let first = read(&log.path());
        assert!(first.len() <= 200);
        assert!(first.ends_with('\n'));
        let second_path = dir
            .path()
            .join(format!("run-{}-4242-2.log", stamp_of_header()));
        let second = read(&second_path);
        assert_eq!(
            second.lines().next().unwrap(),
            format!("# run {}-4242 part 2", stamp_of_header())
        );
        let written: Vec<&str> = first.lines().chain(second.lines().skip(1)).collect();
        let heads: Vec<&str> = written.iter().skip(2).copied().collect();
        let expected: Vec<&str> = lines.iter().map(String::as_str).collect();
        assert_eq!(heads, expected);
    }

    #[test]
    fn the_second_part_stops_at_its_cap() {
        let dir = tempfile::tempdir().unwrap();
        let mut log = RunLog::create(dir.path(), &header(), 200).unwrap();
        for n in 0..100 {
            log.line(&format!("{n:0>39}x"));
        }
        let second_path = dir
            .path()
            .join(format!("run-{}-4242-2.log", stamp_of_header()));
        let second = read(&second_path);
        assert!(second.len() as u64 <= 200 + FULL_MARK.len() as u64 + 1);
        assert_eq!(second.lines().last().unwrap(), FULL_MARK);
        let files = std::fs::read_dir(dir.path()).unwrap().count();
        assert_eq!(files, 2);
    }

    #[test]
    fn a_spare_handle_appends_after_what_is_there() {
        let dir = tempfile::tempdir().unwrap();
        let mut log = RunLog::create(dir.path(), &header(), PART_CAP).unwrap();
        log.line("one");
        let spare = log.spare();
        let mut other = spare.lock().unwrap();
        other.as_mut().unwrap().write_all(b"two\n").unwrap();
        drop(other);
        log.line("three");
        let text = read(&log.path());
        let body: Vec<&str> = text.lines().skip(2).collect();
        assert_eq!(body, vec!["one", "two", "three"]);
    }

    #[test]
    fn the_spare_is_empty_once_the_log_stops_writing() {
        let dir = tempfile::tempdir().unwrap();
        let mut log = RunLog::create(dir.path(), &header(), 200).unwrap();
        for n in 0..100 {
            log.line(&format!("{n:0>39}x"));
        }
        let spare = log.spare();
        assert!(
            spare.lock().unwrap().is_none(),
            "a full log must not leave a handle that writes past its cap"
        );
    }

    #[test]
    fn the_spare_is_empty_when_the_second_part_cannot_be_made() {
        let dir = tempfile::tempdir().unwrap();
        let mut log = RunLog::create(dir.path(), &header(), 200).unwrap();
        let second_path = dir
            .path()
            .join(format!("run-{}-4242-2.log", stamp_of_header()));
        // `open_new` uses `create_new`, so a file already there makes the
        // roll-over fail.
        std::fs::write(&second_path, "keep").unwrap();
        assert!(
            log.spare().lock().unwrap().is_some(),
            "the spare starts as a handle on part one"
        );
        for n in 0..10 {
            log.line(&format!("{n:0>39}x"));
        }
        let spare = log.spare();
        assert!(
            spare.lock().unwrap().is_none(),
            "a log whose second part failed to open must leave no handle on part one"
        );
        let first_len = read(&log.path()).len();
        for n in 10..20 {
            log.line(&format!("{n:0>39}x"));
        }
        assert_eq!(
            read(&log.path()).len(),
            first_len,
            "nothing more may reach part one after its cap"
        );
        assert_eq!(read(&second_path), "keep", "the pre-made file is untouched");
    }
}
