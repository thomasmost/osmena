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
/// `beneath`.
pub(crate) fn hook_over(
    beneath: Hook,
    recorder: impl Fn() -> Option<Arc<Recorder>> + Sync + Send + 'static,
) -> Hook {
    Box::new(move |info| {
        let first = !HANDLING.try_with(|h| h.replace(true)).unwrap_or(true);
        if first && let Some(recorder) = recorder() {
            recorder.panicked(&read(info));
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
#[allow(dead_code)]
pub(crate) fn install_panic_hook() {
    let beneath = std::panic::take_hook();
    std::panic::set_hook(hook_over(beneath, || super::recorder().cloned()));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diagnostics::run_log::PART_CAP;
    use crate::diagnostics::{IncidentKind, header};

    #[test]
    fn a_panic_on_a_spawned_thread_is_reported_once_however_many_hooks_are_stacked() {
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
}
