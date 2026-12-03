//! The panic hook: a report written on the panicking thread, before the
//! process unwinds or aborts, and then the hook that was there before.

use std::backtrace::Backtrace;
use std::cell::Cell;
use std::panic::PanicHookInfo;
use std::sync::Arc;

use super::{Panicked, Recorder};

type Hook = Box<dyn Fn(&PanicHookInfo<'_>) + Sync + Send + 'static>;

thread_local! {
    /// This thread's panic is being handled by a hook of ours further
    /// out: the hook is installed more than once (at start, and again
    /// after the first engine, which may have put its own on top).
    static HANDLING: Cell<bool> = const { Cell::new(false) };
}

fn read(info: &PanicHookInfo<'_>) -> Panicked {
    let payload = info.payload();
    let message = payload
        .downcast_ref::<&str>()
        .map(|s| (*s).to_string())
        .or_else(|| payload.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "a panic with a payload that is not text".to_string());
    let place = info
        .location()
        .map(|l| format!("{}:{}:{}", l.file(), l.line(), l.column()))
        .unwrap_or_else(|| "an unknown place".to_string());
    let thread = std::thread::current()
        .name()
        .unwrap_or("unnamed")
        .to_string();
    Panicked {
        message,
        place,
        thread,
        backtrace: Backtrace::force_capture().to_string(),
        phase: super::phase(),
    }
}

/// A hook that reports a panic to the recorder `recorder` gives, once
/// per panic however many of these are stacked, and then calls
/// `beneath`. While the panic is handled on this thread, `BUSY` is set
/// (see `Mark`), so no record made from the panic's handling is recorded.
pub(crate) fn hook_over(
    beneath: Hook,
    recorder: impl Fn() -> Option<Arc<Recorder>> + Sync + Send + 'static,
) -> Hook {
    Box::new(move |info| {
        let first = !HANDLING.try_with(|h| h.replace(true)).unwrap_or(true);
        // Held across the beneath hook as well: the record that hook makes
        // (the engine's chaining hook may log the panic) is not recorded,
        // since this thread may hold the recorder's lock while it panics.
        let _busy = first.then(super::Mark::set);
        if first && let Some(recorder) = recorder() {
            // Left for the boundary that catches this panic on this thread,
            // which takes it before any teardown can panic.
            super::set_panic_note(recorder.panicked(&read(info)));
        }
        beneath(info);
        if first {
            let _ = HANDLING.try_with(|h| h.set(false));
        }
    })
}

/// Put the recorder's hook over whatever hook is there. Called by `run`
/// and again once the first engine has started: an engine may install a
/// hook of its own at start, over ours (which it must chain to, and one
/// engine's does) or in place of it.
pub(crate) fn install_panic_hook() {
    let beneath = std::panic::take_hook();
    std::panic::set_hook(hook_over(beneath, || super::recorder().cloned()));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diagnostics::run_log::PART_CAP;
    use crate::diagnostics::{IncidentKind, PanicNote, header, take_panic_note};
    use std::sync::{Mutex, PoisonError};

    /// The tests that install a panic hook for the whole process take this
    /// in turn, so that none of them restores or stacks over another's.
    static HOOK_TESTS: Mutex<()> = Mutex::new(());

    #[test]
    fn a_panic_on_a_spawned_thread_is_reported_once_however_many_hooks_are_stacked() {
        let _serial = HOOK_TESTS.lock().unwrap_or_else(PoisonError::into_inner);
        let dir = tempfile::tempdir().unwrap();
        let (recorder, _) = Recorder::open(dir.path(), header(), PART_CAP);
        let recorder = Arc::new(recorder);
        // Stacked twice, as `run` and the engine's start leave it. Only a
        // panic on the thread named "hook-test" is this test's: the hook is
        // the process's, and the other tests of the binary also panic.
        for _ in 0..2 {
            let r = recorder.clone();
            let beneath = std::panic::take_hook();
            std::panic::set_hook(hook_over(beneath, move || {
                (std::thread::current().name() == Some("hook-test")).then(|| r.clone())
            }));
        }
        let boom = || panic!("the diagnostics hook test's own panic");
        for _ in 0..2 {
            let _ = std::thread::Builder::new()
                .name("hook-test".into())
                .spawn(boom)
                .unwrap()
                .join();
        }

        let names: Vec<String> = std::fs::read_dir(dir.path())
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .filter(|n| n.ends_with("-panic.md"))
            .collect();
        assert_eq!(names.len(), 1);
        let text = std::fs::read_to_string(dir.path().join(&names[0])).unwrap();
        assert!(text.contains("the diagnostics hook test's own panic"));
        assert!(text.contains("hook-test"));
        assert!(text.contains("panic.rs:"));

        let log = std::fs::read_to_string(recorder.run_log_path().unwrap()).unwrap();
        let again: Vec<&str> = log
            .lines()
            .filter(|l| l.contains("panic again at"))
            .collect();
        assert_eq!(again.len(), 1);
        assert!(again[0].contains("panic.rs:"));
        assert!(again[0].contains("(x2)"));

        let panics: Vec<_> = recorder
            .incidents()
            .into_iter()
            .filter(|i| matches!(i.kind, IncidentKind::Panic))
            .collect();
        assert_eq!(panics.len(), 1);
        assert!(
            panics[0]
                .summary
                .contains("the diagnostics hook test's own panic")
        );
    }

    #[test]
    fn a_log_record_made_by_the_hook_beneath_is_not_recorded_and_the_hook_returns() {
        let _serial = HOOK_TESTS.lock().unwrap_or_else(PoisonError::into_inner);
        let dir = tempfile::tempdir().unwrap();
        let (recorder, _) = Recorder::open(dir.path(), header(), PART_CAP);
        let recorder = Arc::new(recorder);
        // The hook beneath logs on its own thread only; the process's
        // previous hook is chained to and put back when the test ends.
        let previous = Arc::new(std::panic::take_hook());
        let beneath_previous = previous.clone();
        let beneath_recorder = recorder.clone();
        let for_hook = recorder.clone();
        std::panic::set_hook(hook_over(
            Box::new(move |info| {
                if std::thread::current().name() == Some("hook-beneath-test") {
                    beneath_recorder.log_line("ERROR osmena_shell the hook beneath logs");
                }
                (beneath_previous.as_ref())(info);
            }),
            move || {
                (std::thread::current().name() == Some("hook-beneath-test"))
                    .then(|| for_hook.clone())
            },
        ));
        let boom = || panic!("the hook beneath test's own panic");
        let _ = std::thread::Builder::new()
            .name("hook-beneath-test".into())
            .spawn(boom)
            .unwrap()
            .join();
        let restored = previous.clone();
        std::panic::set_hook(Box::new(move |info| (restored.as_ref())(info)));

        let log = std::fs::read_to_string(recorder.run_log_path().unwrap()).unwrap();
        assert!(!log.contains("the hook beneath logs"));
        let panics: Vec<_> = recorder
            .incidents()
            .into_iter()
            .filter(|i| matches!(i.kind, IncidentKind::Panic))
            .collect();
        assert_eq!(panics.len(), 1);
    }

    /// A panic at one place, caught by the boundary on the same thread.
    /// The same source line on each call, so the second is at the same place.
    fn fault_here() -> Result<u32, crate::boundary::Caught> {
        crate::boundary::contain_noted(|| -> u32 { panic!("the hook's note test") })
    }

    #[test]
    fn the_boundary_takes_the_note_the_hook_left_for_its_own_panic() {
        let _serial = HOOK_TESTS.lock().unwrap_or_else(PoisonError::into_inner);
        let dir = tempfile::tempdir().unwrap();
        let (recorder, _) = Recorder::open(dir.path(), header(), PART_CAP);
        let recorder = Arc::new(recorder);
        // Installed as `run` installs it, over the process's own hook, which
        // is put back when the test ends.
        let previous = Arc::new(std::panic::take_hook());
        let beneath = previous.clone();
        let for_hook = recorder.clone();
        std::panic::set_hook(hook_over(
            Box::new(move |info| (beneath.as_ref())(info)),
            move || {
                (std::thread::current().name() == Some("hook-test")).then(|| for_hook.clone())
            },
        ));
        let notes = std::thread::Builder::new()
            .name("hook-test".into())
            .spawn(|| {
                let first = fault_here().expect_err("the panic is caught").note;
                let second = fault_here().expect_err("the panic is caught").note;
                // A call that does not panic leaves no note behind.
                assert!(boundary_quiet());
                let after = take_panic_note();
                (first, second, after)
            })
            .unwrap()
            .join()
            .unwrap();
        let restored = previous.clone();
        std::panic::set_hook(Box::new(move |info| (restored.as_ref())(info)));

        let (first, second, after) = notes;
        let PanicNote::Written(path) = first else {
            panic!("the first panic has its report: {first:?}");
        };
        assert!(path.exists(), "the report is on disk: {path:?}");
        assert!(path.starts_with(dir.path()));
        assert_eq!(second, PanicNote::Earlier(path));
        assert_eq!(after, PanicNote::Nothing);
    }

    /// A contained call that does not panic: true when it returned its value.
    fn boundary_quiet() -> bool {
        crate::boundary::contain_noted(|| 3_u32).is_ok_and(|value| value == 3)
    }
}
