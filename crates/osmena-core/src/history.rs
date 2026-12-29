//! Browsing history: one entry per URL with its last title, how often it
//! was visited and when. The model records a visit when a page finishes
//! loading and updates the title when the page reports one; the chrome
//! asks for the entries matching what the user is typing, in the address
//! bar or the new-tab launcher. Saved as `history.toml` in the profile.

use std::io;
use std::path::Path;

use serde::{Deserialize, Serialize};
use url::Url;

use crate::settings::write_atomically;

/// How many URLs are remembered; the least recently visited go first.
pub const MAX_ENTRIES: usize = 5000;
/// How many matches [`History::matches`] returns.
pub const MAX_MATCHES: usize = 8;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HistoryEntry {
    pub url: Url,
    #[serde(default)]
    pub title: String,
    /// How many times a tab arrived at the page: a load that completes
    /// where the tab already was (a reload, a wake) is not another.
    pub visits: u32,
    /// The last visit, in seconds since the Unix epoch.
    pub last_visit: u64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct History {
    #[serde(default, rename = "entry")]
    entries: Vec<HistoryEntry>,
    /// Which change this history last saw ([`History::stamp`]); not part
    /// of what it holds.
    #[serde(skip)]
    stamp: u64,
}

impl PartialEq for History {
    fn eq(&self, other: &History) -> bool {
        self.entries == other.entries
    }
}

impl Eq for History {}

/// The next stamp: one count for every history of the process, so two
/// histories that changed never share one.
static NEXT_STAMP: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

#[derive(Debug)]
pub enum HistoryError {
    Io(io::Error),
    Parse(toml::de::Error),
    Serialize(toml::ser::Error),
}

impl std::fmt::Display for HistoryError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            HistoryError::Io(e) => write!(f, "cannot read or write the history: {e}"),
            HistoryError::Parse(e) => write!(f, "the history file is not valid: {e}"),
            HistoryError::Serialize(e) => write!(f, "cannot write the history: {e}"),
        }
    }
}

impl std::error::Error for HistoryError {}

impl History {
    /// A number that is another after every change (`record`, `revisit`, `retitle`),
    /// for whoever keeps something worked out from the entries. It is 0
    /// for a history not changed since it was made or read.
    pub fn stamp(&self) -> u64 {
        self.stamp
    }

    fn changed(&mut self) {
        self.stamp = NEXT_STAMP.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }

    pub fn entries(&self) -> &[HistoryEntry] {
        &self.entries
    }

    /// The `count` most recently visited pages, newest first, pages
    /// visited in the same second in the order they were first seen. One
    /// pass over the entries with `count` kept: the menu bar asks for ten
    /// of up to `MAX_ENTRIES`, and a sort of them all was a cost of every
    /// rebuilt menu.
    pub fn recent(&self, count: usize) -> Vec<&HistoryEntry> {
        // Bounded by the history's size, so an asked-for count the history
        // cannot reach (`usize::MAX`) neither allocates for it nor overflows.
        let mut recent: Vec<&HistoryEntry> = Vec::with_capacity(count.min(self.entries.len()) + 1);
        if count == 0 {
            return recent;
        }
        for entry in &self.entries {
            if recent.len() == count && recent[count - 1].last_visit >= entry.last_visit {
                continue;
            }
            let at = recent.partition_point(|kept| kept.last_visit >= entry.last_visit);
            recent.insert(at, entry);
            recent.truncate(count);
        }
        recent
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Whether a URL is worth remembering: pages with an address the user
    /// could type again. Blank pages, internal pages, and view-source
    /// views are not.
    pub fn remembers(url: &Url) -> bool {
        matches!(url.scheme(), "http" | "https" | "file")
    }

    /// A page at `url` finished loading at `now` with `title` (which may
    /// still be empty). Returns whether anything changed.
    pub fn record(&mut self, url: &Url, title: &str, now: u64) -> bool {
        if !History::remembers(url) {
            return false;
        }
        self.changed();
        match self.entries.iter_mut().find(|e| e.url == *url) {
            Some(entry) => {
                entry.visits = entry.visits.saturating_add(1);
                entry.last_visit = now;
                if !title.is_empty() {
                    entry.title = title.to_string();
                }
            }
            None => {
                self.entries.push(HistoryEntry {
                    url: url.clone(),
                    title: title.to_string(),
                    visits: 1,
                    last_visit: now,
                });
                if self.entries.len() > MAX_ENTRIES {
                    let oldest = self
                        .entries
                        .iter()
                        .enumerate()
                        .min_by_key(|(_, e)| e.last_visit)
                        .map(|(i, _)| i)
                        .expect("not empty");
                    self.entries.remove(oldest);
                }
            }
        }
        true
    }

    /// The page at `url` finished loading again in a tab that was already
    /// there (a reload, a wake, a restored tab): the same visit, still in
    /// use at `now`, so it stays recent and is not evicted as forgotten.
    /// A page the history does not hold is recorded: it never loaded
    /// before (a session kept a tab that had failed), or was evicted.
    /// Returns whether anything changed.
    pub fn revisit(&mut self, url: &Url, title: &str, now: u64) -> bool {
        match self.entries.iter_mut().find(|e| e.url == *url) {
            Some(entry) if entry.last_visit == now => false,
            Some(entry) => {
                entry.last_visit = now;
                self.changed();
                true
            }
            None => self.record(url, title, now),
        }
    }

    /// The page at `url` reported `title`. Returns whether anything
    /// changed: only a remembered page with a different title does.
    pub fn retitle(&mut self, url: &Url, title: &str) -> bool {
        if title.is_empty() {
            return false;
        }
        match self.entries.iter_mut().find(|e| e.url == *url) {
            Some(entry) if entry.title != title => {
                entry.title = title.to_string();
                self.changed();
                true
            }
            _ => false,
        }
    }

    /// The entries that match `query`, best first, at most
    /// [`MAX_MATCHES`]. Every word of the query must appear in the URL or
    /// the title, case-insensitively; an entry whose address starts with
    /// the query (with or without its scheme and `www.`) comes before one
    /// that merely contains it, and among equals the more visited and
    /// the more recent come first.
    pub fn matches(&self, query: &str) -> Vec<&HistoryEntry> {
        let query = query.trim().to_lowercase();
        if query.is_empty() {
            return Vec::new();
        }
        let words: Vec<&str> = query.split_whitespace().collect();
        let mut scored: Vec<(u64, &HistoryEntry)> = self
            .entries
            .iter()
            .filter_map(|entry| {
                let url = entry.url.as_str().to_lowercase();
                let title = entry.title.to_lowercase();
                if !words.iter().all(|w| url.contains(w) || title.contains(w)) {
                    return None;
                }
                let prefix = url.starts_with(&query) || bare(&url).starts_with(&query);
                let score = (u64::from(prefix) << 62)
                    | (u64::from(entry.visits.min(1 << 20)) << 40)
                    | (entry.last_visit & ((1 << 40) - 1));
                Some((score, entry))
            })
            .collect();
        scored.sort_by_key(|(score, _)| std::cmp::Reverse(*score));
        scored
            .into_iter()
            .map(|(_, entry)| entry)
            .take(MAX_MATCHES)
            .collect()
    }

    pub fn parse(text: &str) -> Result<History, HistoryError> {
        toml::from_str(text).map_err(HistoryError::Parse)
    }

    pub fn to_toml(&self) -> Result<String, HistoryError> {
        toml::to_string(self).map_err(HistoryError::Serialize)
    }

    /// Read the file; a missing file is an empty history.
    pub fn load(path: &Path) -> Result<History, HistoryError> {
        match std::fs::read_to_string(path) {
            Ok(text) => History::parse(&text),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(History::default()),
            Err(e) => Err(HistoryError::Io(e)),
        }
    }

    pub fn save(&self, path: &Path) -> Result<(), HistoryError> {
        let text = self.to_toml()?;
        write_atomically(path, &text).map_err(HistoryError::Io)
    }
}

/// `url` without its scheme and a leading `www.`: what a user types to
/// mean it.
fn bare(url: &str) -> &str {
    let rest = url.split_once("://").map_or(url, |(_, rest)| rest);
    rest.strip_prefix("www.").unwrap_or(rest)
}

/// Seconds since the Unix epoch, for a visit happening now.
pub fn unix_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn url(s: &str) -> Url {
        Url::parse(s).unwrap()
    }

    #[test]
    fn asking_for_more_pages_than_could_exist_gets_them_all_newest_first() {
        let mut h = History::default();
        h.record(&url("https://a.test/"), "", 1);
        h.record(&url("https://b.test/"), "", 3);
        h.record(&url("https://c.test/"), "", 2);
        let recent: Vec<u64> = h.recent(usize::MAX).iter().map(|e| e.last_visit).collect();
        assert_eq!(recent, vec![3, 2, 1]);
    }

    #[test]
    fn a_visit_is_recorded_once_per_url_and_counted() {
        let mut h = History::default();
        assert!(h.record(&url("https://a.test/"), "", 10));
        assert!(h.record(&url("https://a.test/"), "A", 20));
        assert!(h.record(&url("https://b.test/"), "B", 30));
        assert_eq!(h.entries().len(), 2);
        let a = &h.entries()[0];
        assert_eq!((a.visits, a.last_visit, a.title.as_str()), (2, 20, "A"));
        // A later load without a title keeps the title it had.
        h.record(&url("https://a.test/"), "", 40);
        assert_eq!(h.entries()[0].title, "A");
    }

    #[test]
    fn blank_and_internal_pages_are_not_remembered() {
        let mut h = History::default();
        assert!(!h.record(&url("about:blank"), "", 1));
        assert!(!h.record(&url("chrome://extensions"), "", 1));
        assert!(!h.record(&url("view-source:https://a.test/"), "", 1));
        assert!(h.is_empty());
    }

    #[test]
    fn a_title_report_updates_only_a_remembered_page() {
        let mut h = History::default();
        assert!(!h.retitle(&url("https://a.test/"), "A"));
        h.record(&url("https://a.test/"), "", 1);
        assert!(h.retitle(&url("https://a.test/"), "A"));
        assert!(!h.retitle(&url("https://a.test/"), "A"), "unchanged");
        assert!(!h.retitle(&url("https://a.test/"), ""), "empty is ignored");
        assert_eq!(h.entries()[0].title, "A");
    }

    #[test]
    fn the_least_recently_visited_entry_goes_when_the_history_is_full() {
        let mut h = History::default();
        for i in 0..MAX_ENTRIES {
            h.record(&url(&format!("https://{i}.test/")), "", 1000 + i as u64);
        }
        // Make the second entry the oldest visit, then overflow.
        h.record(&url("https://0.test/"), "", 99_999);
        h.record(&url("https://new.test/"), "", 99_999);
        assert_eq!(h.entries().len(), MAX_ENTRIES);
        assert!(
            h.entries()
                .iter()
                .all(|e| e.url.as_str() != "https://1.test/")
        );
        assert!(
            h.entries()
                .iter()
                .any(|e| e.url.as_str() == "https://0.test/")
        );
    }

    #[test]
    fn matches_need_every_word_and_rank_prefixes_visits_and_recency() {
        let mut h = History::default();
        h.record(&url("https://www.wikipedia.org/"), "Wikipedia", 100);
        h.record(
            &url("https://en.wikipedia.org/wiki/Rust"),
            "Rust - Wikipedia",
            200,
        );
        h.record(
            &url("https://en.wikipedia.org/wiki/Rust"),
            "Rust - Wikipedia",
            300,
        );
        h.record(
            &url("https://rust-lang.org/"),
            "Rust Programming Language",
            50,
        );
        h.record(&url("https://a.test/"), "Nothing here", 400);

        let urls =
            |q: &str| -> Vec<String> { h.matches(q).iter().map(|e| e.url.to_string()).collect() };
        // "wiki" is a prefix of wikipedia.org (without www.), so the front
        // page outranks the article even though the article has more
        // visits; both come before anything else.
        assert_eq!(
            urls("wiki"),
            [
                "https://www.wikipedia.org/",
                "https://en.wikipedia.org/wiki/Rust"
            ]
        );
        // Both words must match, in the URL or the title.
        assert_eq!(urls("rust wiki"), ["https://en.wikipedia.org/wiki/Rust"]);
        // "rust" is a prefix of rust-lang.org, so that page comes before
        // the more visited article that merely contains the word.
        assert_eq!(
            urls("rust"),
            [
                "https://rust-lang.org/",
                "https://en.wikipedia.org/wiki/Rust"
            ]
        );
        // Among plain matches, more visits win over recency.
        let mut h2 = h.clone();
        h2.record(&url("https://x.test/news"), "Zebra news", 900);
        h2.record(&url("https://y.test/facts"), "Zebra facts", 100);
        h2.record(&url("https://y.test/facts"), "Zebra facts", 101);
        let zebra: Vec<String> = h2
            .matches("zebra")
            .iter()
            .map(|e| e.url.to_string())
            .collect();
        assert_eq!(zebra, ["https://y.test/facts", "https://x.test/news"]);
        assert_eq!(urls("RUST PROGRAMMING"), ["https://rust-lang.org/"]);
        assert!(urls("").is_empty());
        assert!(urls("zzz").is_empty());
    }

    #[test]
    fn at_most_max_matches_come_back() {
        let mut h = History::default();
        for i in 0..20 {
            h.record(&url(&format!("https://site{i}.test/")), "", i);
        }
        assert_eq!(h.matches("site").len(), MAX_MATCHES);
    }

    #[test]
    fn history_round_trips_through_toml_and_a_missing_file_is_empty() {
        let mut h = History::default();
        h.record(&url("https://a.test/path?q=1"), "A \"quoted\" title", 1);
        h.record(&url("https://b.test/"), "", 2);
        let text = h.to_toml().unwrap();
        assert_eq!(History::parse(&text).unwrap(), h);

        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("history.toml");
        assert!(History::load(&path).unwrap().is_empty());
        h.save(&path).unwrap();
        assert_eq!(History::load(&path).unwrap(), h);
    }

    #[test]
    fn a_page_loaded_again_stays_recent_and_is_counted_once() {
        let mut history = History::default();
        let page = url("https://a.example/");
        // Not held yet: this is its first visit.
        assert!(history.revisit(&page, "A", 10));
        assert_eq!(history.entries()[0].visits, 1);
        let stamp = history.stamp();
        assert!(!history.revisit(&page, "A", 10));
        assert_eq!(history.stamp(), stamp);
        assert!(history.revisit(&page, "", 20));
        assert_ne!(history.stamp(), stamp);
        let entry = &history.entries()[0];
        assert_eq!((entry.visits, entry.last_visit), (1, 20));
        assert_eq!(entry.title, "A");
        assert!(!history.revisit(&url("about:blank"), "", 30));
    }

    #[test]
    fn the_recent_pages_are_the_latest_visited_newest_first() {
        let mut h = History::default();
        // Visited out of the order they were first seen in.
        for (n, at) in [(1, 50), (2, 10), (3, 90), (4, 30), (5, 70)] {
            h.record(&url(&format!("https://site{n}.example/")), "", at);
        }
        h.record(&url("https://site2.example/"), "", 100);
        let recent: Vec<u64> = h.recent(3).iter().map(|e| e.last_visit).collect();
        assert_eq!(recent, vec![100, 90, 70]);
    }

    #[test]
    fn the_recent_pages_agree_with_a_sort_of_the_whole_history() {
        let mut h = History::default();
        for n in 0..40u64 {
            // Plenty of ties: a stable order among them is part of the answer.
            h.record(&url(&format!("https://site{n}.example/")), "", (n * 7) % 5);
        }
        let mut sorted: Vec<&HistoryEntry> = h.entries().iter().collect();
        sorted.sort_by_key(|entry| std::cmp::Reverse(entry.last_visit));
        sorted.truncate(10);
        assert_eq!(h.recent(10), sorted);
    }

    #[test]
    fn fewer_pages_than_asked_for_are_all_of_them_and_none_is_none() {
        let mut h = History::default();
        h.record(&url("https://a.example/"), "", 1);
        assert_eq!(h.recent(10).len(), 1);
        assert!(h.recent(0).is_empty());
    }
}
