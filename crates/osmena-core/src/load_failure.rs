//! A page that could not be loaded: what the engine said
//! (`EngineEvent::LoadFailed`), and the words the chrome shows for it in
//! the page's place. The tab keeps the address it was going to.

use url::Url;

/// Why a load failed, as far as it changes what the user is told.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoadFailureKind {
    /// No site has the address's name.
    NameNotFound,
    /// This computer has no network.
    Offline,
    /// The site turned the connection away.
    Refused,
    /// The site did not answer in time.
    TimedOut,
    /// No secure connection could be made: a bad certificate, or none
    /// both ends accept.
    Insecure,
    /// Anything else; the engine's own word for it says more.
    Other,
}

/// A load that failed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LoadFailure {
    /// The address that did not load.
    pub url: Url,
    pub kind: LoadFailureKind,
    /// The engine's name for the error (`ERR_NAME_NOT_RESOLVED`), shown
    /// in small print.
    pub detail: String,
}

impl LoadFailure {
    /// The site that did not load, when the address has one.
    pub fn host(&self) -> Option<&str> {
        self.url.host_str().filter(|host| !host.is_empty())
    }

    /// What happened, in one line.
    pub fn heading(&self) -> String {
        let Some(host) = self.host() else {
            return "This page could not be loaded".to_string();
        };
        match self.kind {
            LoadFailureKind::NameNotFound => format!("Can\u{2019}t find {host}"),
            LoadFailureKind::Offline => "You\u{2019}re offline".to_string(),
            LoadFailureKind::Refused => format!("{host} refused the connection"),
            LoadFailureKind::TimedOut => format!("{host} took too long to answer"),
            LoadFailureKind::Insecure => {
                format!("Can\u{2019}t connect securely to {host}")
            }
            LoadFailureKind::Other => "This page could not be loaded".to_string(),
        }
    }

    /// What the user may do about it; `None` when nothing useful is known.
    pub fn hint(&self) -> Option<&'static str> {
        match self.kind {
            LoadFailureKind::NameNotFound => {
                Some("Check the address for a typo. The site may also have moved or closed.")
            }
            LoadFailureKind::Offline => Some("Check your network connection, then try again."),
            LoadFailureKind::Refused => {
                Some("The site may be down, or nothing is running at this address.")
            }
            LoadFailureKind::TimedOut => {
                Some("The site may be busy or down. Try again in a moment.")
            }
            LoadFailureKind::Insecure => Some(
                "The site\u{2019}s certificate or encryption was not accepted, so the page was not loaded.",
            ),
            LoadFailureKind::Other => None,
        }
    }

    /// What to offer a search for: the name nothing answers to, which may
    /// have been meant as words. Nothing for a site that exists and failed.
    pub fn search(&self) -> Option<&str> {
        self.host()
            .filter(|_| self.kind == LoadFailureKind::NameNotFound)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn failure(url: &str, kind: LoadFailureKind) -> LoadFailure {
        LoadFailure {
            url: Url::parse(url).unwrap(),
            kind,
            detail: "ERR_X".to_string(),
        }
    }

    #[test]
    fn a_name_nobody_has_is_named_and_offered_as_a_search() {
        let f = failure("https://gjallar.on/a?b=c", LoadFailureKind::NameNotFound);
        assert_eq!(f.heading(), "Can\u{2019}t find gjallar.on");
        assert_eq!(f.search(), Some("gjallar.on"));
    }

    #[test]
    fn a_site_that_exists_is_not_offered_as_a_search() {
        for kind in [
            LoadFailureKind::Offline,
            LoadFailureKind::Refused,
            LoadFailureKind::TimedOut,
            LoadFailureKind::Insecure,
            LoadFailureKind::Other,
        ] {
            assert_eq!(failure("https://a.example/", kind).search(), None);
        }
    }

    #[test]
    fn an_address_without_a_host_still_has_a_heading() {
        let f = failure("file:///nowhere", LoadFailureKind::NameNotFound);
        assert_eq!(f.heading(), "This page could not be loaded");
        assert_eq!(f.search(), None);
    }
}
