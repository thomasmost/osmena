//! Files written off the main thread.
//!
//! A profile's session and history are written a moment after they
//! change, and a write that is safe against a crash syncs the file to
//! disk, which takes milliseconds the main thread does not have: it is
//! the engine's thread too. So the main thread makes the text (the model
//! cannot leave it) and a [`Saver`] writes it: one thread per profile,
//! the files in the order they were handed over, a text that is already
//! what the file holds not written again.
//!
//! What must be on disk before the profile goes on (its last session, at
//! the close) is handed over the same way and then waited for with
//! [`Saver::settle`]; dropping a `Saver` writes what is left.

use std::collections::HashMap;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Sender, channel};
use std::thread::JoinHandle;

/// How a file's text reaches the disk.
type Write = Box<dyn Fn(&Path, &str) -> io::Result<()> + Send>;

enum Job {
    Write {
        path: PathBuf,
        text: String,
    },
    /// Answered once everything handed over before it is written.
    Settled(Sender<()>),
}

/// What each file was last written with, so the same text is not written
/// twice.
#[derive(Default)]
struct Written(HashMap<PathBuf, String>);

impl Written {
    /// Write `text` to `path` unless the file holds it already. A failed
    /// write is forgotten, so the next save tries again.
    fn save(&mut self, path: PathBuf, text: String, write: &Write) {
        if self.0.get(&path).is_some_and(|last| *last == text) {
            return;
        }
        match write(&path, &text) {
            Ok(()) => {
                self.0.insert(path, text);
            }
            Err(e) => {
                log::error!("cannot save {}: {e}", path.display());
                self.0.remove(&path);
            }
        }
    }
}

/// One profile's writer.
pub(crate) struct Saver {
    /// `None` when the thread could not be started: the files are then
    /// written by whoever hands them over.
    jobs: Option<Sender<Job>>,
    thread: Option<JoinHandle<()>>,
    /// What the files hold, while there is no thread.
    inline: Written,
    write: Option<Write>,
}

impl Saver {
    /// A writer of files that survive a crash mid-write
    /// (`osmena_core::write_atomically`).
    pub(crate) fn new() -> Saver {
        Saver::with(|| Box::new(osmena_core::write_atomically))
    }

    /// A writer that writes through what `make` gives; it is asked once
    /// for the thread, and once more if there is none.
    fn with(make: impl Fn() -> Write) -> Saver {
        let (jobs, taken) = channel::<Job>();
        let write = make();
        let spawned = std::thread::Builder::new()
            .name("saver".into())
            .spawn(move || {
                let mut written = Written::default();
                for job in taken {
                    match job {
                        Job::Write { path, text } => written.save(path, text, &write),
                        Job::Settled(done) => {
                            let _ = done.send(());
                        }
                    }
                }
            });
        match spawned {
            Ok(thread) => Saver {
                jobs: Some(jobs),
                thread: Some(thread),
                inline: Written::default(),
                write: None,
            },
            Err(e) => {
                log::warn!("files are saved on the main thread: no thread for it: {e}");
                Saver {
                    jobs: None,
                    thread: None,
                    inline: Written::default(),
                    write: Some(make()),
                }
            }
        }
    }

    /// Write `text` to `path`, after everything handed over before it.
    pub(crate) fn save(&mut self, path: PathBuf, text: String) {
        let job = Job::Write { path, text };
        let job = match &self.jobs {
            Some(jobs) => match jobs.send(job) {
                Ok(()) => return,
                // The thread is gone (a write panicked): write here.
                Err(unsent) => unsent.0,
            },
            None => job,
        };
        if let Job::Write { path, text } = job {
            let write = self
                .write
                .get_or_insert_with(|| Box::new(osmena_core::write_atomically));
            self.inline.save(path, text, write);
        }
    }

    /// Wait until everything handed over so far is written.
    pub(crate) fn settle(&self) {
        let Some(jobs) = &self.jobs else {
            return;
        };
        let (done, settled) = channel();
        if jobs.send(Job::Settled(done)).is_ok() {
            let _ = settled.recv();
        }
    }
}

impl Drop for Saver {
    fn drop(&mut self) {
        // The thread ends when it has written what it was sent.
        self.jobs = None;
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    use super::*;

    type Log = Arc<Mutex<Vec<(PathBuf, String)>>>;

    /// A saver whose writes land in a list, each after `delay`, and fail
    /// for a text of "bad".
    fn recording(delay: Duration) -> (Saver, Log) {
        let log = Log::default();
        let seen = log.clone();
        let saver = Saver::with(move || {
            let seen = seen.clone();
            Box::new(move |path: &Path, text: &str| {
                std::thread::sleep(delay);
                if text == "bad" {
                    return Err(io::Error::other("refused"));
                }
                seen.lock()
                    .unwrap()
                    .push((path.to_owned(), text.to_owned()));
                Ok(())
            })
        });
        (saver, log)
    }

    fn texts(log: &Log) -> Vec<(String, String)> {
        log.lock()
            .unwrap()
            .iter()
            .map(|(path, text)| (path.display().to_string(), text.clone()))
            .collect()
    }

    fn pair(path: &str, text: &str) -> (String, String) {
        (path.to_string(), text.to_string())
    }

    #[test]
    fn files_are_written_in_the_order_they_were_handed_over() {
        let (mut saver, log) = recording(Duration::ZERO);
        saver.save("a".into(), "1".into());
        saver.save("b".into(), "2".into());
        saver.save("a".into(), "3".into());
        saver.settle();
        assert_eq!(
            texts(&log),
            [pair("a", "1"), pair("b", "2"), pair("a", "3")]
        );
    }

    #[test]
    fn a_text_the_file_already_holds_is_not_written_again() {
        let (mut saver, log) = recording(Duration::ZERO);
        saver.save("a".into(), "1".into());
        saver.save("a".into(), "1".into());
        saver.save("b".into(), "1".into());
        saver.save("a".into(), "2".into());
        saver.save("a".into(), "1".into());
        saver.settle();
        assert_eq!(
            texts(&log),
            [
                pair("a", "1"),
                pair("b", "1"),
                pair("a", "2"),
                pair("a", "1")
            ]
        );
    }

    #[test]
    fn a_write_that_failed_is_tried_again_with_the_same_text() {
        let (mut saver, log) = recording(Duration::ZERO);
        saver.save("a".into(), "1".into());
        saver.save("a".into(), "bad".into());
        // The file may hold anything now: "1" is written again.
        saver.save("a".into(), "1".into());
        saver.settle();
        assert_eq!(texts(&log), [pair("a", "1"), pair("a", "1")]);
    }

    #[test]
    fn settling_waits_for_a_slow_write() {
        let (mut saver, log) = recording(Duration::from_millis(50));
        saver.save("a".into(), "1".into());
        saver.settle();
        assert_eq!(texts(&log), [pair("a", "1")]);
    }

    #[test]
    fn dropping_the_saver_writes_what_is_left() {
        let (mut saver, log) = recording(Duration::from_millis(20));
        saver.save("a".into(), "1".into());
        saver.save("b".into(), "2".into());
        drop(saver);
        assert_eq!(texts(&log), [pair("a", "1"), pair("b", "2")]);
    }

    #[test]
    fn handing_a_file_over_does_not_wait_for_its_write() {
        let (mut saver, log) = recording(Duration::from_millis(200));
        let before = std::time::Instant::now();
        saver.save("a".into(), "1".into());
        assert!(before.elapsed() < Duration::from_millis(100));
        assert!(texts(&log).is_empty());
        saver.settle();
        assert_eq!(texts(&log), [pair("a", "1")]);
    }
}
