//! What the address bar and the new-tab launcher offer for what the
//! user types: the history's matches and the bookmarks', ranked
//! together. A page that is both is one row, a bookmark. The launcher
//! also fills the field in ahead of the typist ([`completion`]): the
//! most visited page of the most visited site whose address starts
//! with what was typed, until the first space makes the text a search.

use std::cmp::Reverse;
use std::collections::HashMap;

use url::Url;

use crate::bookmarks::Bookmarks;
use crate::history::{History, MAX_MATCHES};

/// Where a suggestion came from; a bookmark is drawn with a star.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SuggestionSource {
    History,
    Bookmark,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Suggestion {
    pub url: Url,
    /// The bookmark's title for a bookmark, the page's last title
    /// otherwise; may be empty.
    pub title: String,
    pub source: SuggestionSource,
}

/// The suggestions last worked out, kept for as long as the query, the
/// history and the bookmarks stay what they were. A field that shows
/// suggestions asks for them every frame it is drawn, and working them out
/// reads every remembered page.
#[derive(Default)]
pub struct SuggestionCache {
    /// The query, [`History::stamp`] and [`Bookmarks::fingerprint`] the
    /// matches were worked out from.
    from: Option<(String, u64, u64)>,
    matches: Vec<Suggestion>,
    /// How often the matches were worked out, for the tests.
    #[cfg(test)]
    worked_out: usize,
}

impl SuggestionCache {
    /// [`suggestions`] for `query`, worked out only when something they
    /// are made from changed since the last call.
    pub fn suggestions(
        &mut self,
        history: &History,
        bookmarks: &Bookmarks,
        query: &str,
    ) -> &[Suggestion] {
        let (stamp, fingerprint) = (history.stamp(), bookmarks.fingerprint());
        let fresh = self
            .from
            .as_ref()
            .is_some_and(|(q, h, b)| q == query && *h == stamp && *b == fingerprint);
        if !fresh {
            self.matches = suggestions(history, bookmarks, query);
            self.from = Some((query.to_string(), stamp, fingerprint));
            #[cfg(test)]
            {
                self.worked_out += 1;
            }
        }
        &self.matches
    }
}

impl Suggestion {
    /// The title, or the address for an untitled page.
    pub fn display_title(&self) -> &str {
        if self.title.is_empty() {
            self.url.as_str()
        } else {
            &self.title
        }
    }
}

/// The suggestions for `query`, best first, at most [`MAX_MATCHES`].
/// Every word of the query must appear in the address or the title. A
/// page whose address starts with the query (with or without its scheme
/// and `www.`) comes before one that merely contains it; within a tier
/// bookmarks come before history, then the more visited and the more
/// recent.
pub fn suggestions(history: &History, bookmarks: &Bookmarks, query: &str) -> Vec<Suggestion> {
    let query = query.trim().to_lowercase();
    if query.is_empty() {
        return Vec::new();
    }
    let words: Vec<&str> = query.split_whitespace().collect();
    let mut scored: Vec<(u64, Suggestion)> = Vec::new();
    for entry in history.entries() {
        let bookmark = bookmarks.find(&entry.url).map(|(_, b)| b);
        let title = bookmark
            .filter(|b| !b.title.is_empty())
            .map(|b| b.title.as_str())
            .unwrap_or(&entry.title);
        let Some(score) = score(
            &entry.url,
            title,
            &words,
            &query,
            bookmark.is_some(),
            entry.visits,
            entry.last_visit,
        ) else {
            continue;
        };
        scored.push((
            score,
            Suggestion {
                url: entry.url.clone(),
                title: title.to_string(),
                source: if bookmark.is_some() {
                    SuggestionSource::Bookmark
                } else {
                    SuggestionSource::History
                },
            },
        ));
    }
    for bookmark in bookmarks.all() {
        if History::remembers(&bookmark.url)
            && history.entries().iter().any(|e| e.url == bookmark.url)
        {
            continue;
        }
        if scored.iter().any(|(_, s)| s.url == bookmark.url) {
            continue;
        }
        let Some(score) = score(&bookmark.url, &bookmark.title, &words, &query, true, 0, 0) else {
            continue;
        };
        scored.push((
            score,
            Suggestion {
                url: bookmark.url.clone(),
                title: bookmark.title.clone(),
                source: SuggestionSource::Bookmark,
            },
        ));
    }
    scored.sort_by(|(a, sa), (b, sb)| b.cmp(a).then_with(|| sa.url.as_str().cmp(sb.url.as_str())));
    scored
        .into_iter()
        .map(|(_, s)| s)
        .take(MAX_MATCHES)
        .collect()
}

/// The rank of a page for `words` (all of which must appear in the
/// address or title), or `None` when it does not match.
fn score(
    url: &Url,
    title: &str,
    words: &[&str],
    query: &str,
    bookmarked: bool,
    visits: u32,
    last_visit: u64,
) -> Option<u64> {
    let address = url.as_str().to_lowercase();
    let title = title.to_lowercase();
    if !words
        .iter()
        .all(|w| address.contains(w) || title.contains(w))
    {
        return None;
    }
    let prefix = address.starts_with(query) || bare(&address).starts_with(query);
    Some(
        (u64::from(prefix) << 63)
            | (u64::from(bookmarked) << 62)
            | (u64::from(visits.min((1 << 20) - 1)) << 40)
            | (last_visit & ((1 << 40) - 1)),
    )
}

/// `url` without its scheme and a leading `www.`.
fn bare(url: &str) -> &str {
    let rest = url.split_once("://").map(|(_, rest)| rest).unwrap_or(url);
    rest.strip_prefix("www.").unwrap_or(rest)
}

/// The page the launcher's field fills in ahead of the typist, and the
/// text the field shows for it: what was typed, as the user spelt it,
/// with the rest of the page's address after it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Completion {
    pub suggestion: Suggestion,
    pub text: String,
}

/// The page to complete `typed` to, before the first space. Of the
/// pages whose address starts with `typed` (ignoring case), the site
/// visited most comes first, its pages' visits together ([`site_of`]):
/// a site visited under many addresses (a calendar whose every week is
/// a page) is not beaten by one page of a site visited less. Within
/// the site it is the most visited page, then the one with the
/// shortest address (so a site's front page beats a page deep inside
/// it), then the most recent; but when that page holds fewer than half
/// the site's visits, the site's front page stands for them all, the
/// one known (on either spelling of the host, with `www.` or without)
/// before one made up, wherever it still completes the typing. A
/// bookmark never visited counts as a page with no visits. The address is
/// matched without its scheme and `www.`, as it is typed, or with
/// `www.` when the user typed that, or in full once the user has typed
/// the scheme and its colon (so `h` never completes to `https://…`).
/// A site's front page is shown without its trailing slash. What is
/// completed is a page, never a state of one: an address's query and
/// fragment are left off ([`page_of`]), the addresses that differ only
/// there count as one page with their visits together, and the title
/// is the page's own when the bare page was visited or bookmarked.
/// `None` when nothing matches, when `typed` is empty, or once it holds a
/// space: a phrase is a search.
///
/// `typed_is_address` says the typing already reads as an address of
/// its own (`docs.rs`, `https://example.com/a`). Such a typing is where
/// the user means to go, so the completion never carries it deeper: it
/// is the very page typed, or it finishes the host still being typed
/// (`github.co` on its way to `github.com`), and never adds a path, a
/// port, a query or a fragment to it ([`stays_on_address`]).
pub fn completion(
    history: &History,
    bookmarks: &Bookmarks,
    typed: &str,
    typed_is_address: bool,
) -> Option<Completion> {
    if typed.is_empty() || typed.chars().any(char::is_whitespace) {
        return None;
    }
    let query = typed.to_lowercase();
    // The pages that complete the typing, each standing for every
    // address that differs from it only past the path.
    let mut pages: HashMap<Url, Page> = HashMap::new();
    let mut consider = |url: &Url, title: &str, visits: u32, last_visit: u64| {
        let page = page_of(url);
        let Some(form) = completing_form(&page, typed, &query) else {
            return;
        };
        if typed_is_address && !stays_on_address(&form, typed) {
            return;
        }
        let exact = page == *url;
        let found = pages.entry(page).or_insert_with(|| Page {
            form,
            title: String::new(),
            visits: 0,
            last_visit: 0,
        });
        found.visits = found.visits.saturating_add(visits);
        found.last_visit = found.last_visit.max(last_visit);
        if exact && !title.is_empty() {
            found.title = title.to_string();
        }
    };
    for entry in history.entries() {
        consider(&entry.url, &entry.title, entry.visits, entry.last_visit);
    }
    for bookmark in bookmarks.all() {
        consider(&bookmark.url, "", 0, 0);
    }
    // A site's visits are those of all its pages that complete the typing.
    let mut sites: HashMap<String, u64> = HashMap::new();
    for (url, page) in &pages {
        *sites.entry(site_of(url)).or_default() += u64::from(page.visits);
    }
    let (url, page) = pages.iter().max_by(|(a_url, a), (b_url, b)| {
        let rank = |url: &Url, page: &Page| -> CompletionRank {
            (
                sites[&site_of(url)],
                page.visits,
                Reverse(page.form.chars().count()),
                page.last_visit,
                Reverse(url.to_string()),
            )
        };
        rank(a_url, a).cmp(&rank(b_url, b))
    })?;
    // The site's best page holds fewer than half its visits: the visits
    // are scattered, and the site's front stands for them.
    let scattered = u64::from(page.visits) * 2 < sites[&site_of(url)];
    let front = scattered
        .then(|| front_of(url))
        .flatten()
        .and_then(|made_up| {
            let site = site_of(url);
            let known = pages
                .iter()
                .filter(|(url, _)| url.path() == "/" && site_of(url) == site)
                .max_by_key(|(url, page)| (page.visits, page.last_visit, Reverse(url.as_str())));
            if let Some((front, page)) = known {
                return Some((front.clone(), page.form.clone(), page.title.clone()));
            }
            let form = completing_form(&made_up, typed, &query)?;
            (!typed_is_address || stays_on_address(&form, typed)).then_some((
                made_up,
                form,
                String::new(),
            ))
        });
    let (url, form, title) =
        front.unwrap_or_else(|| (url.clone(), page.form.clone(), page.title.clone()));
    // A bookmark of the page itself gives it its star and its title.
    let bookmark = bookmarks.find(&url).map(|(_, b)| b);
    let title = bookmark
        .filter(|b| !b.title.is_empty())
        .map_or(title, |b| b.title.clone());
    let rest: String = form.chars().skip(typed.chars().count()).collect();
    Some(Completion {
        suggestion: Suggestion {
            url,
            title,
            source: if bookmark.is_some() {
                SuggestionSource::Bookmark
            } else {
                SuggestionSource::History
            },
        },
        text: format!("{typed}{rest}"),
    })
}

/// A page that completes the typing: how it is spelt for the field,
/// its title when the page itself (and not only an address under it)
/// is known, and the visits of every address that is this page.
struct Page {
    form: String,
    title: String,
    visits: u32,
    last_visit: u64,
}

/// The page an address is of: the address without its query and its
/// fragment. Those name a state of a page (a search's words, a place
/// in a document, a session's tokens), which is not what a few typed
/// letters of the address ask for, and they are what makes a
/// remembered address long and stale.
fn page_of(url: &Url) -> Url {
    let mut page = url.clone();
    page.set_query(None);
    page.set_fragment(None);
    page
}

/// Whether completing `typed`, an address already, to `form` keeps the
/// user where they said: `form` is the typing itself (a closing slash
/// apart), or the typing has not left the host yet and `form` goes on
/// with more of the host. `docs.rs` is never carried to `docs.rs/regex`
/// or `localhost` to `localhost:3000`, and `docs.rs/re` only ever
/// stands for itself.
fn stays_on_address(form: &str, typed: &str) -> bool {
    let rest: String = form.chars().skip(typed.chars().count()).collect();
    if rest.is_empty() || rest == "/" {
        return true;
    }
    const BEYOND_HOST: [char; 4] = ['/', ':', '?', '#'];
    let after_scheme = typed.split_once("://").map_or(typed, |(_, rest)| rest);
    !after_scheme.contains(BEYOND_HOST) && !rest.starts_with(BEYOND_HOST)
}

/// How a candidate ranks: its site's visits, then its own, then the
/// shorter address, then the later visit, then the address itself so
/// the pick is settled.
type CompletionRank = (u64, u32, Reverse<usize>, u64, Reverse<String>);

/// The site a page belongs to, for adding visits up: its host without a
/// leading `www.`, and its port. A page with no host (a file) is a site
/// of its own.
fn site_of(url: &Url) -> String {
    match url.host_str() {
        Some(host) => format!(
            "{}:{}",
            host.strip_prefix("www.").unwrap_or(host),
            url.port_or_known_default().unwrap_or(0)
        ),
        None => url.to_string(),
    }
}

/// The front page of a web page's site, when the page is not it.
fn front_of(page: &Url) -> Option<Url> {
    if !matches!(page.scheme(), "http" | "https") || page.path() == "/" {
        return None;
    }
    let mut front = page.clone();
    front.set_path("/");
    Some(front)
}

/// The spelling of `url` that starts with `typed` (`query` is its
/// lower case): the address without its scheme and `www.`, without its
/// scheme only, or in full when the user has typed the scheme and its
/// colon. A front page loses its trailing slash.
fn completing_form(url: &Url, typed: &str, query: &str) -> Option<String> {
    let full = url.as_str();
    let without_scheme = full.split_once("://").map(|(_, rest)| rest).unwrap_or(full);
    let forms = [
        (bare(full), true),
        (without_scheme, true),
        (full, typed.starts_with(&format!("{}:", url.scheme()))),
    ];
    let form = forms
        .into_iter()
        .filter(|(_, allowed)| *allowed)
        .map(|(form, _)| form)
        .find(|form| form.to_lowercase().starts_with(query))?;
    // A front page loses its slash, unless the user typed it.
    let front_page = url.path() == "/" && url.query().is_none() && url.fragment().is_none();
    let form = match form.strip_suffix('/') {
        Some(shorter) if front_page && shorter.to_lowercase().starts_with(query) => shorter,
        _ => form,
    };
    Some(form.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bookmarks::Bookmark;

    fn url(s: &str) -> Url {
        Url::parse(s).unwrap()
    }

    fn urls(suggestions: &[Suggestion]) -> Vec<&str> {
        suggestions.iter().map(|s| s.url.as_str()).collect()
    }

    #[test]
    fn kept_suggestions_are_worked_out_again_only_when_something_changed() {
        let mut history = History::default();
        history.record(&url("https://example.com/a"), "Alpha", 10);
        let mut bookmarks = Bookmarks::default();
        let mut cache = SuggestionCache::default();
        let first = cache.suggestions(&history, &bookmarks, "exa").to_vec();
        assert_eq!(urls(&first), ["https://example.com/a"]);
        // The same question again: the same answer, not worked out.
        assert_eq!(cache.suggestions(&history, &bookmarks, "exa"), first);
        assert_eq!(cache.worked_out, 1);
        // Another query.
        assert!(cache.suggestions(&history, &bookmarks, "zzz").is_empty());
        assert_eq!(cache.worked_out, 2);
        // A page visited meanwhile.
        history.record(&url("https://example.com/b"), "Bravo", 11);
        history.record(&url("https://zzz.example/"), "Zed", 12);
        assert_eq!(
            urls(cache.suggestions(&history, &bookmarks, "zzz")),
            ["https://zzz.example/"]
        );
        assert_eq!(cache.worked_out, 3);
        // A title that arrived, of the same length as the one it replaces.
        history.retitle(&url("https://zzz.example/"), "Zap");
        assert_eq!(
            cache.suggestions(&history, &bookmarks, "zzz")[0].title,
            "Zap"
        );
        assert_eq!(cache.worked_out, 4);
        // A retitle that changes nothing changes no stamp.
        history.retitle(&url("https://zzz.example/"), "Zap");
        cache.suggestions(&history, &bookmarks, "zzz");
        assert_eq!(cache.worked_out, 4);
        // A bookmark made of the page: it is a bookmark's row now.
        bookmarks.add(
            "Bookmarks",
            vec![Bookmark {
                title: "Zed's".to_string(),
                url: url("https://zzz.example/"),
            }],
        );
        let now = cache.suggestions(&history, &bookmarks, "zzz");
        assert_eq!(now[0].source, SuggestionSource::Bookmark);
        assert_eq!(now[0].title, "Zed's");
        assert_eq!(cache.worked_out, 5);
        // A bookmark retitled in place, through the public groups.
        bookmarks.groups[0].bookmarks[0].title = "Zee's".to_string();
        assert_eq!(
            cache.suggestions(&history, &bookmarks, "zzz")[0].title,
            "Zee's"
        );
        assert_eq!(cache.worked_out, 6);
    }

    #[test]
    fn two_histories_that_changed_never_share_a_stamp() {
        let mut one = History::default();
        let mut other = History::default();
        assert_eq!(one.stamp(), 0);
        one.record(&url("https://example.com/"), "", 1);
        other.record(&url("https://example.org/"), "", 1);
        assert_ne!(one.stamp(), 0);
        assert_ne!(one.stamp(), other.stamp());
        // What a history holds is what makes two equal, not their stamps.
        let mut same = History::default();
        same.record(&url("https://example.com/"), "", 1);
        assert_eq!(one, same);
    }

    #[test]
    fn bookmarks_rank_above_history_within_a_tier_and_merge_with_it() {
        let mut history = History::default();
        history.record(&url("https://google.com/"), "Google", 100);
        history.record(&url("https://google.com/"), "Google", 200);
        history.record(&url("https://gitlab.com/"), "GitLab", 150);
        let mut bookmarks = Bookmarks::default();
        bookmarks.add(
            Bookmarks::BAR,
            vec![
                Bookmark {
                    title: "GitHub".to_string(),
                    url: url("https://github.com/"),
                },
                Bookmark {
                    title: "My GitLab".to_string(),
                    url: url("https://gitlab.com/"),
                },
            ],
        );
        let found = suggestions(&history, &bookmarks, "g");
        assert_eq!(
            urls(&found),
            vec![
                "https://gitlab.com/",
                "https://github.com/",
                "https://google.com/"
            ]
        );
        // The visited bookmark is one row, with the bookmark's title.
        assert_eq!(found[0].source, SuggestionSource::Bookmark);
        assert_eq!(found[0].title, "My GitLab");
        assert_eq!(found[1].source, SuggestionSource::Bookmark);
        assert_eq!(found[2].source, SuggestionSource::History);
        assert_eq!(found[2].display_title(), "Google");
    }

    #[test]
    fn a_title_word_finds_a_bookmark_never_visited_and_prefixes_come_first() {
        let mut history = History::default();
        history.record(&url("https://docs.rs/egui"), "egui - Rust", 10);
        let mut bookmarks = Bookmarks::default();
        bookmarks.add(
            "Work",
            vec![Bookmark {
                title: "The egui book".to_string(),
                url: url("https://example.org/book"),
            }],
        );
        let found = suggestions(&history, &bookmarks, "egui book");
        assert_eq!(urls(&found), vec!["https://example.org/book"]);
        let found = suggestions(&history, &bookmarks, "docs.rs");
        // A prefix match on the address beats a bookmark that only
        // contains the words.
        assert_eq!(urls(&found), vec!["https://docs.rs/egui"]);
        assert!(suggestions(&history, &bookmarks, "   ").is_empty());
        assert!(suggestions(&history, &bookmarks, "zzz").is_empty());
    }

    fn completes_to(
        history: &History,
        bookmarks: &Bookmarks,
        typed: &str,
    ) -> Option<(String, String)> {
        completion(history, bookmarks, typed, false).map(|c| (c.text, c.suggestion.url.to_string()))
    }

    #[test]
    fn a_completion_leaves_off_the_query_and_the_fragment() {
        let mut history = History::default();
        // One page under three addresses, and a rival visited twice.
        history.record(
            &url("https://shop.example/list?page=2&sid=abc"),
            "Page 2",
            10,
        );
        history.record(&url("https://shop.example/list#reviews"), "Reviews", 20);
        history.record(&url("https://shop.example/list?page=3"), "Page 3", 30);
        history.record(&url("https://shop.example/about"), "About", 40);
        history.record(&url("https://shop.example/about"), "About", 50);
        let bookmarks = Bookmarks::default();
        // Three visits between them beat two, and the page is opened
        // bare; no title, since the bare page was never seen.
        let found = completion(&history, &bookmarks, "sho", false).unwrap();
        assert_eq!(found.text, "shop.example/list");
        assert_eq!(found.suggestion.url.as_str(), "https://shop.example/list");
        assert_eq!(found.suggestion.title, "");
        // Once the bare page is known, its own title is the row's.
        history.record(&url("https://shop.example/list"), "The list", 60);
        let found = completion(&history, &bookmarks, "sho", false).unwrap();
        assert_eq!(found.suggestion.title, "The list");
        // A query alone on a front page leaves the site.
        let mut history = History::default();
        history.record(
            &url("https://find.example/?q=rust+egui#top"),
            "rust egui",
            10,
        );
        assert_eq!(
            completes_to(&history, &bookmarks, "fin"),
            Some(("find.example".into(), "https://find.example/".into()))
        );
        // A typed query is the user's own: nothing completes it.
        assert_eq!(completes_to(&history, &bookmarks, "find.example/?q"), None);
    }

    #[test]
    fn a_typed_address_is_never_completed_deeper() {
        let mut history = History::default();
        for t in 0..9 {
            history.record(
                &url("https://docs.rs/regex/latest/regex/"),
                "regex",
                100 + t,
            );
        }
        history.record(&url("https://docs.rs/regex"), "regex - Rust", 50);
        for t in 0..4 {
            history.record(&url("http://localhost:3000/app"), "App", 300 + t);
        }
        let bookmarks = Bookmarks::default();
        let address = |typed: &str| {
            completion(&history, &bookmarks, typed, true)
                .map(|c| (c.text, c.suggestion.url.to_string()))
        };
        // The site was typed whole: its most visited page, deep inside
        // it, is not where the user said to go.
        assert_eq!(address("docs.rs"), None);
        assert_eq!(address("https://docs.rs"), None);
        assert_eq!(address("docs.rs/"), None);
        assert_eq!(address("localhost"), None);
        // A typed page stands for itself when it is known (and so gets
        // its title), never for a page under it.
        assert_eq!(
            address("docs.rs/regex"),
            Some(("docs.rs/regex".into(), "https://docs.rs/regex".into()))
        );
        assert_eq!(address("docs.rs/regex/latest"), None);
        assert_eq!(
            address("docs.rs/regex/latest/regex"),
            Some((
                "docs.rs/regex/latest/regex/".into(),
                "https://docs.rs/regex/latest/regex/".into()
            ))
        );
        // A host still being typed is finished, as before.
        assert_eq!(
            address("docs.r").map(|c| c.0),
            Some("docs.rs/regex/latest/regex/".into())
        );
        // And a typing that is no address completes as it always did.
        assert_eq!(
            completes_to(&history, &bookmarks, "docs.rs").map(|c| c.0),
            Some("docs.rs/regex/latest/regex/".into())
        );
    }

    #[test]
    fn the_completion_is_the_most_visited_prefix_match_spelt_as_typed() {
        let mut history = History::default();
        for t in 0..3 {
            history.record(&url("https://github.com/"), "GitHub", 100 + t);
        }
        for t in 0..5 {
            history.record(&url("https://gitlab.com/explore"), "Explore", 200 + t);
        }
        history.record(&url("https://www.google.com/"), "Google", 900);
        let bookmarks = Bookmarks::default();
        // More visits win, whatever the recency; the user's case stays
        // and the rest of the address follows it.
        assert_eq!(
            completes_to(&history, &bookmarks, "Gi"),
            Some((
                "Gitlab.com/explore".into(),
                "https://gitlab.com/explore".into()
            ))
        );
        assert_eq!(
            completes_to(&history, &bookmarks, "gith"),
            Some(("github.com".into(), "https://github.com/".into()))
        );
        // `www.` is skipped as it is typed, and matched when it is.
        assert_eq!(
            completes_to(&history, &bookmarks, "goo").map(|c| c.0),
            Some("google.com".into())
        );
        assert_eq!(
            completes_to(&history, &bookmarks, "www.goo").map(|c| c.0),
            Some("www.google.com".into())
        );
        // The typed slash of a front page stays.
        assert_eq!(
            completes_to(&history, &bookmarks, "github.com/").map(|c| c.0),
            Some("github.com/".into())
        );
        // The scheme completes only once its colon is typed.
        assert_eq!(completes_to(&history, &bookmarks, "h"), None);
        assert_eq!(
            completes_to(&history, &bookmarks, "https:").map(|c| c.0),
            Some("https://gitlab.com/explore".into())
        );
        // A phrase is a search, and nothing completes nothing.
        assert_eq!(completes_to(&history, &bookmarks, "git hub"), None);
        assert_eq!(completes_to(&history, &bookmarks, ""), None);
        assert_eq!(completes_to(&history, &bookmarks, "zzz"), None);
        // The address must start with the typing; a word inside it or
        // in the title is not enough.
        assert_eq!(completes_to(&history, &bookmarks, "explore"), None);
    }

    #[test]
    fn the_most_visited_site_wins_and_scattered_visits_complete_to_its_front() {
        let mut history = History::default();
        // One booking page, visited five times.
        for t in 0..5 {
            history.record(&url("https://calendly.example/someone/30min"), "Book", t);
        }
        // A calendar whose every week is a page: seven visits, no page
        // with more than three.
        for (week, visits) in [(1, 3), (2, 2), (3, 1), (4, 1)] {
            for t in 0..visits {
                history.record(
                    &url(&format!("https://www.calendar.example/week/{week}")),
                    "Week",
                    100 + t,
                );
            }
        }
        let bookmarks = Bookmarks::default();
        // Seven visits beat five, though no page of the seven has five;
        // and no week stands for the calendar, so its front does, spelt
        // as the typing asks and untitled, having never been seen.
        let found = completion(&history, &bookmarks, "ca", false).unwrap();
        assert_eq!(found.text, "calendar.example");
        assert_eq!(
            found.suggestion.url.as_str(),
            "https://www.calendar.example/"
        );
        assert_eq!(found.suggestion.title, "");
        assert_eq!(
            completes_to(&history, &bookmarks, "www.ca").map(|c| c.0),
            Some("www.calendar.example".into())
        );
        // The other site is still reached by typing on to it.
        assert_eq!(
            completes_to(&history, &bookmarks, "calendl").map(|c| c.0),
            Some("calendly.example/someone/30min".into())
        );
        // Typed past the host, the front completes nothing: the best
        // page that does.
        assert_eq!(
            completes_to(&history, &bookmarks, "calendar.example/w").map(|c| c.0),
            Some("calendar.example/week/1".into())
        );
        // A page with half its site's visits or more stands for itself.
        for t in 0..4 {
            history.record(&url("https://www.calendar.example/week/1"), "Week", 200 + t);
        }
        assert_eq!(
            completes_to(&history, &bookmarks, "ca").map(|c| c.0),
            Some("calendar.example/week/1".into())
        );
        // A front page the history knows brings its title, and is the one
        // completed also when the other pages spell the host with `www.`.
        for host in ["calendar.example", "www.calendar.example"] {
            let mut history = History::default();
            history.record(&url("https://calendar.example/"), "Calendar", 1);
            for week in 1..=4 {
                for t in 10..12 {
                    history.record(&url(&format!("https://{host}/week/{week}")), "Week", t);
                }
            }
            let found = completion(&history, &bookmarks, "ca", false).unwrap();
            assert_eq!(found.text, "calendar.example");
            assert_eq!(found.suggestion.url.as_str(), "https://calendar.example/");
            assert_eq!(found.suggestion.title, "Calendar");
        }
    }

    #[test]
    fn at_equal_visits_the_front_page_wins_and_a_bookmark_is_the_last_resort() {
        let mut history = History::default();
        history.record(&url("https://docs.rs/egui/latest"), "egui", 50);
        history.record(&url("https://docs.rs/"), "Docs.rs", 10);
        let mut bookmarks = Bookmarks::default();
        bookmarks.add(
            Bookmarks::BAR,
            vec![Bookmark {
                title: "Rust docs".to_string(),
                url: url("https://doc.rust-lang.org/std/"),
            }],
        );
        let found = completion(&history, &bookmarks, "doc", false).unwrap();
        assert_eq!(found.text, "docs.rs");
        assert_eq!(found.suggestion.display_title(), "Docs.rs");
        assert_eq!(found.suggestion.source, SuggestionSource::History);
        // The never-visited bookmark completes only what nothing in
        // the history does, and carries its star.
        let found = completion(&history, &bookmarks, "doc.r", false).unwrap();
        assert_eq!(found.text, "doc.rust-lang.org/std/");
        assert_eq!(found.suggestion.source, SuggestionSource::Bookmark);
        assert_eq!(found.suggestion.title, "Rust docs");
    }

    #[test]
    fn at_most_max_matches() {
        let mut bookmarks = Bookmarks::default();
        for i in 0..20 {
            bookmarks.add(
                "G",
                vec![Bookmark {
                    title: format!("Page {i}"),
                    url: url(&format!("https://p{i}.example/")),
                }],
            );
        }
        assert_eq!(
            suggestions(&History::default(), &bookmarks, "example").len(),
            MAX_MATCHES
        );
    }
}
