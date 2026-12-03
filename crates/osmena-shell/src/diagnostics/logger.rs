//! The tee in front of the browser's logger: every record goes on to it
//! as before, and the records of the shell's and the engine's crates go
//! to the recorder too, whatever the browser's logger shows.

use std::sync::{PoisonError, RwLock};

use log::{Level, LevelFilter, Log, Metadata, Record};

/// The target prefixes recorded at debug level. `run` adds the engine's
/// and the binary's crates (`record_targets`).
static TARGETS: RwLock<Vec<String>> = RwLock::new(Vec::new());

/// The crates whose records are recorded at debug level, as target
/// prefixes; the shell's own are always among them.
pub(crate) fn record_targets(prefixes: Vec<String>) {
    *TARGETS.write().unwrap_or_else(PoisonError::into_inner) = prefixes;
}

/// The crate a type is defined in, as a log target starts: the first
/// segment of its path. `None` for a type with no path.
pub(crate) fn crate_of(type_name: &str) -> Option<String> {
    let first = type_name.trim_start_matches('<').split("::").next()?;
    (!first.is_empty() && first != type_name).then(|| first.to_string())
}

/// Whether a record of `target` at `level` is recorded.
pub(crate) fn records(target: &str, level: Level, prefixes: &[String]) -> bool {
    level <= Level::Warn
        || (level <= Level::Debug
            && (target.starts_with("osmena_")
                || prefixes.iter().any(|p| target.starts_with(p.as_str()))))
}

/// `text` with every address in it reduced as `page_address` reduces one:
/// its user and password go (an `@` before the address's first `/`, `?`
/// or `#`), and so do its query and fragment. An `@` anywhere else in the
/// line is left alone.
///
/// Where an address ends, the rule is to cut more rather than less. An
/// address runs from its `://` to the first white space, quote, `<` or
/// `>`: a `)` or a `]` does not end it, because `]` closes a bracketed
/// IPv6 host and a `)` may sit in a path, and a query behind either would
/// otherwise survive. Within that run the query and fragment go from the
/// first `?` or `#`, so whatever follows them (a `)`, a `]`, more text)
/// goes too. A second `://` inside the run starts the next address, so it
/// is scrubbed on its own. A line end, an unclosed `[` or non-ASCII text
/// is no special case.
pub(crate) fn scrub(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find("://") {
        let (before, from) = rest.split_at(at);
        out.push_str(before);
        let run_end = from
            .find(|c: char| c.is_whitespace() || matches!(c, '"' | '\'' | '<' | '>'))
            .unwrap_or(from.len());
        let run = &from[..run_end];
        // `from` starts with "://"; a second "://" in the run begins the next
        // address, whose scheme (the letters just before it) is not this one's.
        let end = match run[3..].find("://") {
            Some(next) => run[..3 + next]
                .trim_end_matches(|c: char| {
                    c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.')
                })
                .len(),
            None => run_end,
        };
        let address = &from[..end];
        // `address` starts with "://"; what follows is the authority, then
        // the path, query and fragment.
        let body = &address[3..];
        let authority_end = body.find(['/', '?', '#']).unwrap_or(body.len());
        let kept = match body[..authority_end].rfind('@') {
            Some(at) => &body[at + 1..],
            None => body,
        };
        let cut = kept.find(['?', '#']).unwrap_or(kept.len());
        out.push_str("://");
        out.push_str(&kept[..cut]);
        rest = &from[end..];
    }
    out.push_str(rest);
    out
}

/// The logger the browser's `main` would have installed, behind the tee.
pub(crate) struct Tee {
    inner: Box<dyn Log>,
    /// The level `inner` itself wants.
    shown: LevelFilter,
    /// Where a recorded line goes: the recorder, or a test's list.
    sink: Box<dyn Fn(&str) + Send + Sync>,
}

impl Tee {
    /// A tee over `inner` that sends the recorded lines to `sink`.
    pub(crate) fn new(
        inner: Box<dyn Log>,
        shown: LevelFilter,
        sink: Box<dyn Fn(&str) + Send + Sync>,
    ) -> Tee {
        Tee { inner, shown, sink }
    }

    fn recorded(&self, metadata: &Metadata<'_>) -> bool {
        let prefixes = TARGETS.read().unwrap_or_else(PoisonError::into_inner);
        records(metadata.target(), metadata.level(), &prefixes)
    }
}

impl Log for Tee {
    fn enabled(&self, metadata: &Metadata<'_>) -> bool {
        (metadata.level() <= self.shown && self.inner.enabled(metadata)) || self.recorded(metadata)
    }

    fn log(&self, record: &Record<'_>) {
        if record.level() <= self.shown {
            self.inner.log(record);
        }
        if self.recorded(record.metadata()) {
            (self.sink)(&scrub(&format!(
                "{} {} {}",
                record.level(),
                record.target(),
                record.args()
            )));
        }
    }

    fn flush(&self) {
        self.inner.flush();
    }
}

/// Install `inner` as the process logger behind the recorder's tee.
/// `shown` is the level `inner` itself wants (what the browser would
/// have passed to `log::set_max_level`). A browser calls this in `main`
/// in place of installing its logger; one that does not gets no log in
/// its run log, and everything else.
pub fn install_logger(inner: Box<dyn Log>, shown: LevelFilter) {
    let tee = Tee::new(inner, shown, Box::new(super::log_line));
    if log::set_boxed_logger(Box::new(tee)).is_ok() {
        log::set_max_level(shown.max(LevelFilter::Debug));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    #[derive(Default)]
    struct Kept(std::sync::Mutex<Vec<String>>);

    /// Shows what `filter` lets through, as a real logger would.
    struct Fake {
        filter: LevelFilter,
        seen: Arc<Kept>,
    }

    impl Log for Fake {
        fn enabled(&self, metadata: &Metadata<'_>) -> bool {
            metadata.level() <= self.filter
        }

        fn log(&self, record: &Record<'_>) {
            if self.enabled(record.metadata()) {
                self.seen.0.lock().unwrap().push(format!(
                    "{} {} {}",
                    record.level(),
                    record.target(),
                    record.args()
                ));
            }
        }

        fn flush(&self) {}
    }

    /// A tee over a fake logger that wants `filter`, with `shown` as the
    /// level the browser asked for; the fake's lines and the sink's.
    fn tee(shown: LevelFilter, filter: LevelFilter) -> (Tee, Arc<Kept>, Arc<Kept>) {
        let seen = Arc::new(Kept::default());
        let sank = Arc::new(Kept::default());
        let sink = sank.clone();
        let fake = Fake {
            filter,
            seen: seen.clone(),
        };
        let tee = Tee::new(
            Box::new(fake),
            shown,
            Box::new(move |line| sink.0.lock().unwrap().push(line.to_string())),
        );
        (tee, seen, sank)
    }

    fn record_of(tee: &Tee, level: Level, target: &str, text: &str) {
        tee.log(
            &Record::builder()
                .level(level)
                .target(target)
                .args(format_args!("{text}"))
                .build(),
        );
    }

    fn lines(kept: &Kept) -> Vec<String> {
        kept.0.lock().unwrap().clone()
    }

    #[test]
    fn every_record_the_browsers_logger_wanted_reaches_it_unchanged() {
        let (tee, seen, _) = tee(LevelFilter::Info, LevelFilter::Info);
        for (level, text) in [
            (Level::Error, "e"),
            (Level::Warn, "w"),
            (Level::Info, "i"),
            (Level::Debug, "d"),
        ] {
            record_of(&tee, level, "osmena_shell::app", text);
        }
        assert_eq!(
            lines(&seen),
            vec![
                "ERROR osmena_shell::app e",
                "WARN osmena_shell::app w",
                "INFO osmena_shell::app i",
            ]
        );
    }

    #[test]
    fn debug_lines_of_the_shell_are_recorded_whatever_is_shown() {
        let (tee, seen, sank) = tee(LevelFilter::Error, LevelFilter::Error);
        for (level, text) in [
            (Level::Error, "e"),
            (Level::Warn, "w"),
            (Level::Info, "i"),
            (Level::Debug, "d"),
        ] {
            record_of(&tee, level, "osmena_shell::app", text);
        }
        assert_eq!(lines(&sank).len(), 4);
        assert_eq!(lines(&seen), vec!["ERROR osmena_shell::app e"]);
    }

    #[test]
    fn a_dependencys_chatter_is_not_recorded_and_its_warnings_are() {
        let (tee, _, sank) = tee(LevelFilter::Error, LevelFilter::Error);
        record_of(&tee, Level::Debug, "some_dependency::io", "chatter");
        record_of(&tee, Level::Info, "some_dependency::io", "chatter");
        assert!(lines(&sank).is_empty());
        record_of(&tee, Level::Warn, "some_dependency::io", "trouble");
        assert_eq!(lines(&sank), vec!["WARN some_dependency::io trouble"]);
    }

    #[test]
    fn trace_is_never_recorded() {
        let (tee, _, sank) = tee(LevelFilter::Error, LevelFilter::Error);
        record_of(&tee, Level::Trace, "osmena_shell", "very quiet");
        assert!(lines(&sank).is_empty());
    }

    #[test]
    fn the_engines_and_the_binarys_crates_are_recorded_by_prefix() {
        assert!(records(
            "engine_crate::host",
            Level::Debug,
            &["engine_crate".into()]
        ));
        assert!(!records("engine_crate::host", Level::Debug, &[]));
        assert!(records("osmena_chrome::chrome", Level::Debug, &[]));
    }

    #[test]
    fn a_types_crate_is_the_first_segment_of_its_path() {
        assert_eq!(
            crate_of("engine_crate::engine::Engine"),
            Some("engine_crate".to_string())
        );
        assert_eq!(
            crate_of("<engine_crate::A as b::C>::D"),
            Some("engine_crate".to_string())
        );
        assert_eq!(crate_of("u32"), None);
    }

    #[test]
    fn an_address_in_a_line_loses_its_query_and_fragment() {
        assert_eq!(
            scrub("tab 7: loading https://a.example/path?q=secret#frag now"),
            "tab 7: loading https://a.example/path now"
        );
        assert_eq!(
            scrub("\"https://a.example/?x=1\" and about:blank#y"),
            "\"https://a.example/\" and about:blank#y"
        );
        assert_eq!(scrub("no address here"), "no address here");
        assert_eq!(
            scrub("https://a.example/?a=1 and https://b.example/#c"),
            "https://a.example/ and https://b.example/"
        );
    }

    #[test]
    fn an_address_loses_its_user_and_password_with_its_query_and_fragment() {
        assert_eq!(
            scrub("load started at https://user:secret@host/x"),
            "load started at https://host/x"
        );
        assert_eq!(scrub("https://user@host/x?y=1"), "https://host/x");
        assert_eq!(
            scrub("https://user:pass@host:8443/p#f"),
            "https://host:8443/p"
        );
        assert_eq!(scrub("https://user:pw@host"), "https://host");
        assert_eq!(scrub("https://host/@user/page"), "https://host/@user/page");
        assert_eq!(
            scrub("mail a@b.example about https://host/x"),
            "mail a@b.example about https://host/x"
        );
        assert_eq!(
            scrub("https://u:p@a.example/ and https://v@b.example/?q"),
            "https://a.example/ and https://b.example/"
        );
    }

    #[test]
    fn an_address_with_a_bracketed_ipv6_host_loses_its_query_and_fragment() {
        assert_eq!(
            scrub("http://[::1]:8080/x?token=secret#f"),
            "http://[::1]:8080/x"
        );
        assert_eq!(scrub("http://u:p@[::1]/x?t=1"), "http://[::1]/x");
        assert_eq!(scrub("http://[::1/x?q"), "http://[::1/x");
        assert_eq!(
            scrub("http://[::1]/a?x=1 and https://b.example/?y=2"),
            "http://[::1]/a and https://b.example/"
        );
    }

    #[test]
    fn a_closing_bracket_or_parenthesis_in_the_path_does_not_let_a_query_through() {
        assert_eq!(scrub("https://host/a)?q=1"), "https://host/a)");
        assert_eq!(scrub("https://host/a]?q=1"), "https://host/a]");
        assert_eq!(
            scrub("(https://a/x)https://u:p@b/y?z"),
            "(https://a/x)https://b/y"
        );
    }

    #[test]
    fn an_address_in_parentheses_keeps_the_text_after_it() {
        let out = scrub("(see https://host/p?q=1) and then");
        assert_eq!(out, "(see https://host/p and then");
        assert!(out.contains(" and then"));
        assert!(!out.contains("q=1"));
    }

    #[test]
    fn an_address_in_quotes_ends_at_the_quote() {
        assert_eq!(
            scrub("\"https://host/p?q=1\" loaded"),
            "\"https://host/p\" loaded"
        );
    }

    #[test]
    fn an_address_at_the_end_of_a_line_or_beside_non_ascii_text_does_not_panic() {
        assert_eq!(scrub("://"), "://");
        assert_eq!(scrub("see http://"), "see http://");
        assert_eq!(scrub("café https://h/p?q=é ok"), "café https://h/p ok");
    }

    #[test]
    fn a_recorded_line_is_scrubbed() {
        let (tee, seen, sank) = tee(LevelFilter::Debug, LevelFilter::Debug);
        record_of(
            &tee,
            Level::Debug,
            "osmena_shell",
            "fetch https://a.example/?token=abc",
        );
        assert!(!lines(&sank).join("\n").contains("token"));
        assert!(lines(&seen).join("\n").contains("token"));
    }
}
