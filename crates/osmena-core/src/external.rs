//! Links for another application: a page's navigation to an address no
//! web page can show (`zoommtg:`, `mailto:`, `msteams:`), which the
//! system hands to the application registered for its scheme.
//!
//! The engine refuses such a navigation and reports it
//! (`EngineEvent::ExternalLinkRequested`); the user is asked once per
//! scheme for the page a tab is on, and the answer stands until the
//! tab's address changes (`ExternalAnswers`).

use url::Url;

/// Schemes a browser shows itself, which are never handed to another
/// application whatever an engine reports.
const WEB_SCHEMES: &[&str] = &[
    "http",
    "https",
    "file",
    "data",
    "blob",
    "about",
    "javascript",
    "ws",
    "wss",
    "view-source",
];

/// Whether `url` is an address for another application: a scheme that
/// no browser shows itself.
pub fn is_external(url: &Url) -> bool {
    !WEB_SCHEMES.contains(&url.scheme())
}

/// Where the user stands on one scheme for a tab's page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExternalAnswer {
    /// The question is up; a request meanwhile is dropped.
    Asking,
    /// Open such links from this page without asking again.
    Allowed,
    /// Drop such links from this page without asking again.
    Refused,
}

/// What the user said about each scheme a tab's page asked to open,
/// for as long as the tab stays at the same address. Never written.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ExternalAnswers(Vec<(String, ExternalAnswer)>);

impl ExternalAnswers {
    pub fn get(&self, scheme: &str) -> Option<ExternalAnswer> {
        self.0
            .iter()
            .find(|(s, _)| s == scheme)
            .map(|(_, answer)| *answer)
    }

    pub fn set(&mut self, scheme: &str, answer: ExternalAnswer) {
        match self.0.iter_mut().find(|(s, _)| s == scheme) {
            Some(entry) => entry.1 = answer,
            None => self.0.push((scheme.to_string(), answer)),
        }
    }

    pub fn clear(&mut self) {
        self.0.clear();
    }
}

/// The question put to the user, as a message and its detail: `page` is
/// the address of the tab that asks, `link` the address it wants opened,
/// and `app` the name of the application the system would open it with,
/// where the system says.
pub fn question(page: &Url, link: &Url, app: Option<&str>) -> (String, String) {
    let asker = asker(page);
    match app {
        Some(app) => (
            format!("Open {app}?"),
            format!("{asker} wants to open this link in {app}."),
        ),
        None => (
            "Open this link in another application?".to_string(),
            format!(
                "{asker} wants to open a {}: link in the application this computer uses for it.",
                link.scheme()
            ),
        ),
    }
}

/// Who asks, as the question names them: the page's host, words for a
/// file or a page with no host.
fn asker(page: &Url) -> String {
    if page.scheme() == "file" {
        return "A file on this computer".to_string();
    }
    match page.host_str() {
        Some(host) => host.strip_prefix("www.").unwrap_or(host).to_string(),
        None => "This page".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn url(s: &str) -> Url {
        Url::parse(s).unwrap()
    }

    #[test]
    fn only_schemes_no_browser_shows_are_external() {
        for external in [
            "zoommtg://zoom.us/join?confno=1",
            "mailto:someone@example.com",
            "msteams:/l/meetup-join/x",
            "tel:+15551234567",
        ] {
            assert!(is_external(&url(external)), "{external}");
        }
        for web in [
            "https://zoom.us/j/1",
            "http://example.com/",
            "file:///tmp/a.html",
            "data:text/html,hi",
            "about:blank",
            "javascript:void(0)",
            "blob:https://example.com/0",
            "view-source:https://example.com/",
        ] {
            assert!(!is_external(&url(web)), "{web}");
        }
    }

    #[test]
    fn an_answer_is_kept_per_scheme_and_cleared_at_once() {
        let mut answers = ExternalAnswers::default();
        assert_eq!(answers.get("zoommtg"), None);
        answers.set("zoommtg", ExternalAnswer::Asking);
        answers.set("mailto", ExternalAnswer::Refused);
        answers.set("zoommtg", ExternalAnswer::Allowed);
        assert_eq!(answers.get("zoommtg"), Some(ExternalAnswer::Allowed));
        assert_eq!(answers.get("mailto"), Some(ExternalAnswer::Refused));
        answers.clear();
        assert_eq!(answers, ExternalAnswers::default());
    }

    #[test]
    fn the_question_names_the_site_and_the_application() {
        let page = url("https://us06web.zoom.us/j/9758898482?pwd=secret");
        let link = url("zoommtg://us06web.zoom.us/join?confno=9758898482&pwd=secret");
        assert_eq!(
            question(&page, &link, Some("zoom.us")),
            (
                "Open zoom.us?".to_string(),
                "us06web.zoom.us wants to open this link in zoom.us.".to_string()
            )
        );
        let (message, detail) = question(&url("https://www.example.com/"), &link, None);
        assert_eq!(message, "Open this link in another application?");
        assert_eq!(
            detail,
            "example.com wants to open a zoommtg: link in the application this computer uses for it."
        );
        let (_, detail) = question(&url("file:///tmp/a.html"), &link, Some("Zoom"));
        assert_eq!(
            detail,
            "A file on this computer wants to open this link in Zoom."
        );
        let (_, detail) = question(&url("about:blank"), &link, Some("Zoom"));
        assert_eq!(detail, "This page wants to open this link in Zoom.");
    }
}
