//! The tee in front of the browser's logger: every record goes on to it
//! as before, and the records of the shell's and the engine's crates go
//! to the recorder too, whatever the browser's logger shows. The exception
//! is the repaint tally (`TALLY_TARGET`): it is recorded at info and debug
//! only when the browser's logger shows it, so `RUST_LOG` naming the target
//! is what turns it on (`on_request`).

use std::sync::{PoisonError, RwLock};

use log::{Level, LevelFilter, Log, Metadata, Record};
use osmena_core::diagnostics::PAGE_TEXT_TARGET;

use crate::repaint::TALLY_TARGET;

/// The target prefixes recorded at debug level. `run` adds the engine's
/// and the binary's crates (`record_targets`).
static TARGETS: RwLock<Vec<String>> = RwLock::new(Vec::new());

/// The crates whose records are recorded at debug level, as target
/// prefixes; the shell's own are always among them.
pub(crate) fn record_targets(prefixes: Vec<String>) {
    *TARGETS.write().unwrap_or_else(PoisonError::into_inner) = targets_to_record(prefixes);
}

/// The prefixes as they are stored. An empty one is dropped: it is a prefix
/// of every target, so it would record every crate's debug lines.
fn targets_to_record(prefixes: Vec<String>) -> Vec<String> {
    prefixes.into_iter().filter(|p| !p.is_empty()).collect()
}

/// The crate a type is defined in, as a log target starts: the first
/// segment of its path. `None` for a type with no path.
pub(crate) fn crate_of(type_name: &str) -> Option<String> {
    let first = type_name.trim_start_matches('<').split("::").next()?;
    (!first.is_empty() && first != type_name).then(|| first.to_string())
}

/// Whether a record of `target` at `level` is recorded by its prefixes.
/// Warn and error records are taken from any target, page text included.
/// Below warn, a record is taken when its target starts with `osmena_` or
/// with a non-empty prefix, except two kinds that are refused at info and
/// debug whatever the prefixes are: page text (`PAGE_TEXT_TARGET` and its
/// sub-targets, `PAGE_TEXT_TARGET::…`), and the repaint tally (`on_request`),
/// which the browser's logger must show before it is recorded (`Tee`). Trace
/// is never taken.
pub(crate) fn records(target: &str, level: Level, prefixes: &[String]) -> bool {
    if level <= Level::Warn {
        return true;
    }
    if level > Level::Debug || is_page_text(target) || on_request(target) {
        return false;
    }
    target.starts_with("osmena_")
        || prefixes
            .iter()
            .any(|p| !p.is_empty() && target.starts_with(p.as_str()))
}

/// Whether `target` is the page-text target or one of its sub-targets. A
/// target that only begins with its name (`web_page_text_other`) is not.
fn is_page_text(target: &str) -> bool {
    target
        .strip_prefix(PAGE_TEXT_TARGET)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with("::"))
}

/// Whether `target` is the repaint tally's target or one of its sub-targets,
/// which are recorded only when the browser's logger shows them (`Tee`). A
/// target that only begins with its name (`osmena_shell::repaints`) is not.
fn on_request(target: &str) -> bool {
    target
        .strip_prefix(TALLY_TARGET)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with("::"))
}

/// `text` with every address in it reduced to the page it names: its user
/// and password go, and so do its query and its fragment.
///
/// First, a `data:` or `javascript:` address is cut to its scheme: the
/// token (either word in any case) at the start of the text or after a
/// character that is not a letter, a digit, `_`, `-` or `.`, and followed at
/// once by a character that is not white space, is kept with its colon, and
/// everything after the colon to the end of its line is replaced by `…`. A
/// `data:` address may hold spaces, quotes and brackets, so this is the one
/// rule that cuts by line rather than by address. `metadata: x` and
/// `data: 3 items` are left alone.
///
/// Then an address is found by these steps, applied from the start of the text
/// and resumed after each address:
///
/// 1. Find the next `://`. Everything before it is copied unchanged, the
///    scheme included.
/// 2. The address's run goes from that `://` to its end: the first white
///    space, `"`, `'`, `<` or `>` after it, or the end of the text. A `)`,
///    a `]` or a `,` does not end a run.
/// 3. Within the run, find the first `?` or `#`. What comes before it is
///    the kept part, and everything from it to the run's end is the cut
///    part. With no `?` or `#` the whole run is the kept part.
/// 4. If the kept part holds another `://` after its own leading one, the
///    run is split there instead: the first address ends just before the
///    scheme of the second (the maximal run of ASCII letters, digits, `+`,
///    `-` and `.` directly before that `://`), no query or fragment is cut
///    from the first (its user and password still go, by step 5), and
///    scanning resumes at the second address's scheme, so that it is
///    scrubbed by these same steps. A `://` in the cut part never starts an
///    address.
/// 5. In the kept part, the authority is what lies between the `://` and
///    the first `/` after it (or the kept part's end). If the authority
///    holds an `@`, everything in it up to and including its last `@` is
///    dropped.
/// 6. The cut part is dropped. Scanning resumes at the run's end, and the
///    character that ended the run (white space, a quote, `<` or `>`) is
///    copied unchanged.
///
/// So a `)` or a `]` in a path does not let a query through, and an
/// unencoded address inside a query is part of that query and goes with
/// it. An `@` outside an authority (in a path, or in text that is not an
/// address) is left alone. Where in doubt the rule cuts more, never less.
///
/// The function does not panic on any input. Its time grows no faster than
/// the text's length times its logarithm. The script pre-pass
/// (`cut_script_addresses`) is linear: it looks at each colon once, and its
/// search never goes back over text it has passed. The address steps are
/// n·log n: the run ends and the `?`/`#` marks are listed once, and each
/// `://` looks them up by binary search.
pub(crate) fn scrub(text: &str) -> String {
    scrub_addresses(&cut_script_addresses(text))
}

/// The address steps of [`scrub`], over text whose script addresses are cut.
fn scrub_addresses(text: &str) -> String {
    let stops: Vec<usize> = text
        .char_indices()
        .filter(|&(_, c)| is_run_end(c))
        .map(|(i, _)| i)
        .collect();
    let marks: Vec<usize> = text
        .char_indices()
        .filter(|&(_, c)| matches!(c, '?' | '#'))
        .map(|(i, _)| i)
        .collect();
    let mut out = String::with_capacity(text.len());
    // `copied` is where the text not yet written to `out` starts, and `from`
    // is where the search for the next `://` starts.
    let mut copied = 0;
    let mut from = 0;
    while let Some(found) = text[from..].find("://") {
        let colon = from + found;
        // The first run end and the first mark at or after `colon`. Neither
        // can be the `:` or `/` of this `://`, so the body (after the `://`)
        // is never longer than the kept part: `colon + 3 <= kept_end`.
        let stop = stops
            .get(stops.partition_point(|&i| i < colon))
            .copied()
            .unwrap_or(text.len());
        let mark = marks
            .get(marks.partition_point(|&i| i < colon))
            .copied()
            .filter(|&m| m < stop);
        let kept_end = mark.unwrap_or(stop);
        let body = colon + 3;
        out.push_str(&text[copied..colon]);
        match text[body..kept_end].find("://") {
            Some(next) => {
                let second = body + next;
                let head = &text[body..second];
                let scheme_len = head.len() - head.trim_end_matches(is_scheme_char).len();
                let end = second - scheme_len;
                out.push_str("://");
                out.push_str(without_user(&text[body..end]));
                copied = end;
                from = end;
            }
            None => {
                out.push_str("://");
                out.push_str(without_user(&text[body..kept_end]));
                copied = stop;
                from = stop;
            }
        }
    }
    out.push_str(&text[copied..]);
    out
}

/// `text` with each `data:` and `javascript:` address cut to its scheme
/// (see [`scrub`]). The cut runs to the end of the line, which is kept.
///
/// One pass over the colons: each colon is looked at once, and the search
/// for the next one starts where the last search ended, so the time is
/// linear in the text's length.
fn cut_script_addresses(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    // `copied` is where the text not yet written to `out` starts, and `from`
    // is where the search for the next colon starts.
    let mut copied = 0;
    let mut from = 0;
    while let Some(found) = text[from..].find(':') {
        let colon = from + found;
        let after = colon + 1;
        let starts_token = script_token_start(text, colon, from).is_some_and(|start| {
            text[..start]
                .chars()
                .next_back()
                .is_none_or(|c| !(c.is_alphanumeric() || matches!(c, '_' | '-' | '.')))
        });
        let followed = text[after..]
            .chars()
            .next()
            .is_some_and(|c| !c.is_whitespace());
        if starts_token && followed {
            let end = text[after..].find('\n').map_or(text.len(), |p| after + p);
            out.push_str(&text[copied..after]);
            out.push('…');
            copied = end;
            from = end;
        } else {
            from = after;
        }
    }
    out.push_str(&text[copied..]);
    out
}

/// Where the `data:` or `javascript:` token ends at the colon at `colon`
/// starts, if it does and starts at or after `from`. The words match in
/// ASCII without regard to case, so the byte offsets are the text's.
fn script_token_start(text: &str, colon: usize, from: usize) -> Option<usize> {
    let before = &text.as_bytes()[..colon];
    ["data", "javascript"].into_iter().find_map(|word| {
        let start = colon.checked_sub(word.len())?;
        (start >= from && before[start..].eq_ignore_ascii_case(word.as_bytes())).then_some(start)
    })
}

/// The body of an address (the text after its `://`, with no query or
/// fragment) as it is kept: its authority without the user and password,
/// then the path. An `@` past the authority's first `/` belongs to the path.
fn without_user(body: &str) -> &str {
    let authority_end = body.find('/').unwrap_or(body.len());
    match body[..authority_end].rfind('@') {
        Some(at) => &body[at + 1..],
        None => body,
    }
}

/// Whether `c` ends an address's run.
fn is_run_end(c: char) -> bool {
    c.is_whitespace() || matches!(c, '"' | '\'' | '<' | '>')
}

/// Whether `c` can be part of a URL scheme.
fn is_scheme_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.')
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
        records(metadata.target(), metadata.level(), &prefixes) || self.shown_on_request(metadata)
    }

    /// Whether an on-request record (`on_request`) at info or debug is
    /// recorded: when, and only when, the browser's logger shows it, so
    /// that `RUST_LOG` naming the target is what turns it on. The record
    /// then goes to the logger and to the run log alike.
    fn shown_on_request(&self, metadata: &Metadata<'_>) -> bool {
        on_request(metadata.target())
            && matches!(metadata.level(), Level::Info | Level::Debug)
            && metadata.level() <= self.shown
            && self.inner.enabled(metadata)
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
    fn page_text_is_never_recorded_at_info_or_debug_whatever_the_prefixes() {
        use osmena_core::diagnostics::PAGE_TEXT_TARGET;
        // Sample prefixes an engine crate and a binary crate would add.
        let prefixes: Vec<String> = ["engine_crate", "binary_crate"]
            .iter()
            .map(|p| p.to_string())
            .collect();
        for level in [Level::Info, Level::Debug] {
            assert!(
                !records(PAGE_TEXT_TARGET, level, &prefixes),
                "{level} page text recorded under the sample prefixes"
            );
            assert!(
                !records(PAGE_TEXT_TARGET, level, &[]),
                "{level} page text recorded with no prefixes"
            );
        }
        assert!(
            !PAGE_TEXT_TARGET.starts_with("osmena_"),
            "{PAGE_TEXT_TARGET} is an osmena target"
        );
        // These sample prefixes are not a prefix of the page-text target;
        // `records` refuses page text whatever the prefixes are, as the
        // tests below show.
        for prefix in &prefixes {
            assert!(
                !PAGE_TEXT_TARGET.starts_with(prefix.as_str()),
                "{prefix} would take the page text"
            );
        }
    }

    #[test]
    fn page_text_is_refused_below_warn_whatever_the_prefixes_are() {
        use osmena_core::diagnostics::PAGE_TEXT_TARGET;
        let sub_target = format!("{PAGE_TEXT_TARGET}::sub");
        for prefixes in [
            vec!["web"],
            vec!["web_page_text"],
            vec!["web_page"],
            vec![""],
            vec!["some_engine", "some_browser"],
        ] {
            let prefixes: Vec<String> = prefixes.into_iter().map(String::from).collect();
            for target in [PAGE_TEXT_TARGET, sub_target.as_str()] {
                for level in [Level::Info, Level::Debug] {
                    assert!(
                        !records(target, level, &prefixes),
                        "{level} {target} recorded under {prefixes:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn page_text_is_taken_at_warn_and_error_whatever_the_prefixes_are() {
        use osmena_core::diagnostics::PAGE_TEXT_TARGET;
        for prefixes in [vec!["web"], vec![""], vec!["some_engine"]] {
            let prefixes: Vec<String> = prefixes.into_iter().map(String::from).collect();
            for level in [Level::Warn, Level::Error] {
                assert!(
                    records(PAGE_TEXT_TARGET, level, &prefixes),
                    "{level} page text refused under {prefixes:?}"
                );
            }
        }
    }

    #[test]
    fn the_tally_is_not_enabled_or_recorded_at_debug_when_the_browsers_logger_does_not_show_it() {
        let (tee, seen, sank) = tee(LevelFilter::Info, LevelFilter::Info);
        let debug = Metadata::builder()
            .level(Level::Debug)
            .target(TALLY_TARGET)
            .build();
        assert!(!tee.enabled(&debug));
        record_of(&tee, Level::Debug, TALLY_TARGET, "frame");
        assert!(lines(&seen).is_empty());
        assert!(lines(&sank).is_empty());
    }

    #[test]
    fn the_tally_is_enabled_shown_and_recorded_at_debug_when_the_browsers_logger_shows_it() {
        let (tee, seen, sank) = tee(LevelFilter::Debug, LevelFilter::Debug);
        let debug = Metadata::builder()
            .level(Level::Debug)
            .target(TALLY_TARGET)
            .build();
        assert!(tee.enabled(&debug));
        record_of(&tee, Level::Debug, TALLY_TARGET, "frame");
        assert_eq!(lines(&seen), vec![format!("DEBUG {TALLY_TARGET} frame")]);
        assert_eq!(lines(&sank), vec![format!("DEBUG {TALLY_TARGET} frame")]);
    }

    #[test]
    fn a_warning_under_the_tally_is_recorded_whether_or_not_the_browsers_logger_shows_it() {
        for shown in [LevelFilter::Error, LevelFilter::Info] {
            let (tee, _, sank) = tee(shown, shown);
            record_of(&tee, Level::Warn, TALLY_TARGET, "trouble");
            assert_eq!(
                lines(&sank),
                vec![format!("WARN {TALLY_TARGET} trouble")],
                "shown at {shown}"
            );
        }
    }

    #[test]
    fn another_shell_target_at_debug_is_recorded_whatever_the_browsers_logger_shows() {
        for shown in [LevelFilter::Error, LevelFilter::Info, LevelFilter::Debug] {
            let (tee, _, sank) = tee(shown, shown);
            record_of(&tee, Level::Debug, "osmena_shell::app", "d");
            assert_eq!(lines(&sank).len(), 1, "shown at {shown}");
        }
    }

    #[test]
    fn on_request_is_the_tally_target_and_its_sub_targets_and_not_a_look_alike() {
        assert!(on_request(TALLY_TARGET));
        assert!(on_request(&format!("{TALLY_TARGET}::inner")));
        assert!(!on_request("osmena_shell"));
        assert!(!on_request("osmena_shell::repaint_tally"));
        assert!(!on_request("osmena_shell::repaints"));
    }

    #[test]
    fn the_tally_is_refused_below_warn_whatever_the_prefixes_are() {
        let prefixes = vec!["osmena_".to_string(), "osmena_shell".to_string()];
        let sub_target = format!("{TALLY_TARGET}::sub");
        for target in [TALLY_TARGET, sub_target.as_str()] {
            for level in [Level::Info, Level::Debug] {
                assert!(!records(target, level, &prefixes), "{target} at {level}");
            }
        }
        assert!(records(TALLY_TARGET, Level::Warn, &[]));
        assert!(records("osmena_shell::repaints", Level::Debug, &[]));
    }

    #[test]
    fn a_target_that_only_begins_with_a_prefix_is_recorded_at_debug() {
        assert!(records("web_other", Level::Debug, &["web".into()]));
    }

    #[test]
    fn an_empty_prefix_records_no_crate_at_debug() {
        assert!(!records("some_crate", Level::Debug, &["".into()]));
        assert!(!records("some_crate::inner", Level::Debug, &["".into()]));
    }

    #[test]
    fn an_empty_prefix_is_dropped_from_the_targets_stored_for_debug() {
        assert_eq!(
            targets_to_record(vec!["".into(), "engine_crate".into(), "".into()]),
            vec!["engine_crate".to_string()]
        );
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

    #[test]
    fn a_recorded_line_never_holds_what_an_address_must_not_show() {
        let table: &[(&str, &str)] = &[
            (
                "load started at https://user:secret@host/x",
                "load started at https://host/x",
            ),
            ("https://user@host/p?q=1", "https://host/p"),
            ("https://user:pass@host:8443/p#f", "https://host:8443/p"),
            ("https://user:pw@host", "https://host"),
            ("https://host/@user/page", "https://host/@user/page"),
            (
                "mail a@b.example about https://host/x",
                "mail a@b.example about https://host/x",
            ),
            ("http://[::1]:8080/x?token=secret#f", "http://[::1]:8080/x"),
            ("http://u:p@[::1]/x?t=1", "http://[::1]/x"),
            ("http://[::1/x?q", "http://[::1/x"),
            ("https://host/a)?q=1", "https://host/a)"),
            ("https://host/a]?q=1", "https://host/a]"),
            ("(https://a/x)https://u:p@b/y?z", "(https://a/x)https://b/y"),
            ("https://h/a,https://u:p@i/b?c", "https://h/a,https://i/b"),
            (
                "(see https://host/p?q=1) and then",
                "(see https://host/p and then",
            ),
            ("\"https://host/p?q=1\" loaded", "\"https://host/p\" loaded"),
            (
                "loaded https://h/p?q=1, then https://i/r#f.",
                "loaded https://h/p then https://i/r",
            ),
            ("[https://h/p?q] next", "[https://h/p next"),
            ("[t](https://h/p?q=1) tail", "[t](https://h/p tail"),
            ("https://h/r?next=https://u:p@i/s?t=1", "https://h/r"),
            ("https://h/r?x=1&https://evil/a?b", "https://h/r"),
            ("https://h/p#x=https://i/q", "https://h/p"),
            ("https://h/r?next=https%3A%2F%2Fu:p@i/s", "https://h/r"),
            ("https://h/p?a=1 https://i/q?b=2", "https://h/p https://i/q"),
            ("view-source:https://u:p@h/p?q", "view-source:https://h/p"),
            ("ftp://u:p@h/f", "ftp://h/f"),
            ("file:///home/a@b/x?y", "file:///home/a@b/x"),
            ("https://h/?e=a@b.c", "https://h/"),
            ("host/p?q=1", "host/p?q=1"),
            ("://?q", "://"),
            ("://", "://"),
            ("see http://", "see http://"),
            ("café https://h/p?q=é ok", "café https://h/p ok"),
            ("   ", "   "),
            ("title \"data:text/html,<p>a b</p>\" at x", "title \"data:…"),
            (
                "tab 2 \"data:text/html,<p>m</p>\" at data:text/html,<p>m</p>",
                "tab 2 \"data:…",
            ),
            ("DATA:text/plain,a b", "DATA:…"),
            ("open javascript:alert(1) now", "open javascript:…"),
            ("a data:x\nnext https://h/?q=1", "a data:…\nnext https://h/"),
            (
                "https://a.example/?q=1 and data:text/html,x y",
                "https://a.example/ and data:…",
            ),
            ("metadata: x", "metadata: x"),
            ("the data: none", "the data: none"),
            ("data: 3 items", "data: 3 items"),
            ("javascript: off", "javascript: off"),
            ("mydata:x and x-data:y", "mydata:x and x-data:y"),
            ("see data:", "see data:"),
            (
                "no address here, just a question? and a #tag",
                "no address here, just a question? and a #tag",
            ),
        ];
        for (input, expected) in table {
            assert_eq!(scrub(input), *expected, "input {input:?}");
        }
    }

    #[test]
    fn a_data_address_with_spaces_quotes_brackets_and_commas_leaves_nothing_of_itself() {
        let line = "snapshot tab 2 \"data:text/html,<p>page-data-marker-7c2d</p> a b, c\" at data:text/html,<p>x y</p>";
        let out = scrub(line);
        assert_eq!(out, "snapshot tab 2 \"data:…");
        for word in ["page-data", "marker", "<p>", "a b", "c\"", "x y"] {
            assert!(!out.contains(word), "{out}");
        }
    }

    #[test]
    fn a_javascript_address_in_a_line_leaves_nothing_of_itself() {
        let out = scrub("tab 1 at javascript:alert('secret token') and more");
        assert_eq!(out, "tab 1 at javascript:…");
        assert!(!out.contains("secret"), "{out}");
    }

    /// About a megabyte of `unit`, repeated whole.
    fn megabyte_of(unit: &str) -> String {
        unit.repeat((1 << 20) / unit.len() + 1)
    }

    #[test]
    fn scrub_returns_within_a_second_on_long_repeats_and_runs() {
        let inputs = [
            "://".repeat(10_000),
            format!("https://{}", "a".repeat(10_000)),
            megabyte_of("xdata:"),
            megabyte_of("data: "),
            megabyte_of("data:x\n"),
            megabyte_of("javascript:"),
            megabyte_of(":"),
            format!("{} data:x", "a".repeat(1 << 20)),
        ];
        for input in &inputs {
            let started = std::time::Instant::now();
            let out = scrub(input);
            let took = started.elapsed();
            assert!(
                took < std::time::Duration::from_secs(1),
                "scrub took {took:?} on {} characters",
                input.len()
            );
            assert!(!out.is_empty());
        }
    }

    /// The script cut as it was first written, kept as the reference the
    /// linear pass must match: each `data:` or `javascript:` is found by
    /// searching the rest of the text from the end of the last cut.
    fn reference_cut_script_addresses(text: &str) -> String {
        let lower = text.to_ascii_lowercase();
        let mut out = String::with_capacity(text.len());
        let mut copied = 0;
        let mut from = 0;
        while let Some((at, token)) = reference_next_script_token(&lower, from) {
            let after = at + token.len();
            let starts_token = text[..at]
                .chars()
                .next_back()
                .is_none_or(|c| !(c.is_alphanumeric() || matches!(c, '_' | '-' | '.')));
            let followed = text[after..]
                .chars()
                .next()
                .is_some_and(|c| !c.is_whitespace());
            if starts_token && followed {
                let end = text[after..].find('\n').map_or(text.len(), |p| after + p);
                out.push_str(&text[copied..after]);
                out.push('…');
                copied = end;
                from = end;
            } else {
                from = after;
            }
        }
        out.push_str(&text[copied..]);
        out
    }

    /// The earliest `data:` or `javascript:` in `lower` at or after `from`.
    fn reference_next_script_token(lower: &str, from: usize) -> Option<(usize, &'static str)> {
        ["data:", "javascript:"]
            .into_iter()
            .filter_map(|token| lower[from..].find(token).map(|p| (from + p, token)))
            .min_by_key(|&(at, _)| at)
    }

    /// `count` strings joined from pieces the script rule reads, by a
    /// xorshift generator with a fixed seed, so the same strings come each run.
    fn script_strings(count: usize) -> Vec<String> {
        let pieces: &[&str] = &[
            "data:",
            "DATA:",
            "Data:",
            "javascript:",
            "JavaScript:",
            "data",
            "xdata:",
            "mydata:",
            "x-data:",
            "a.data:",
            "_data:",
            "data: ",
            "javascript: ",
            "\n",
            " ",
            "\"",
            "'",
            "<",
            "é",
            "…",
            ":",
            "a",
            "1",
            "x",
            "/",
            "?",
        ];
        let mut state: u64 = 0x9E37_79B9_7F4A_7C15;
        let mut pick = move |n: usize| -> usize {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state % n as u64) as usize
        };
        let mut out = Vec::with_capacity(count);
        for _ in 0..count {
            let len = pick(24);
            let mut text = String::new();
            for _ in 0..len {
                text.push_str(pieces[pick(pieces.len())]);
            }
            out.push(text);
        }
        out
    }

    #[test]
    fn the_linear_script_cut_matches_the_reference_on_generated_text() {
        for text in script_strings(400) {
            assert_eq!(
                cut_script_addresses(&text),
                reference_cut_script_addresses(&text),
                "input {text:?}"
            );
        }
    }
}
